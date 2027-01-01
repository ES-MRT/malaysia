use bk::app::use_watched;
use bk::buttons::MenuButton;
use bk::compact::{Face, ToggleGroup};
use bk::menu::{MenuIcon, MenuItem};
use bk::patterns::settings::{PageLink, Pane};
use bk::prelude::*;
use bk::views::feedback::Alert;
use config::{Focus, Focuses, Notifications, Schedule, domain_path};
use ctdesign::Rgba;
use torin::prelude::Position;

use crate::controls::{
    BLUE, CYAN, GREEN, INDIGO, app_icon, done_row, done_sheet, embedded, minutes, saved, time,
    time_field, time_label, use_synced,
};
use crate::localize::tr;
use crate::notifications::SectionHeader;

fn title(kind: &str) -> &'static str {
    match kind {
        "sleep" => tr!("focus-sleep"),
        "work" => tr!("focus-work"),
        "personal" => tr!("focus-personal"),
        _ => tr!("do-not-disturb"),
    }
}

fn tile(kind: &str) -> (Symbol, Rgba) {
    match kind {
        "sleep" => (Symbol::Bed, CYAN),
        "work" => (Symbol::Briefcase, BLUE),
        "personal" => (Symbol::Person, GREEN),
        _ => (Symbol::MoonFill, INDIGO),
    }
}

fn page_id(kind: &str) -> &'static str {
    match kind {
        "sleep" => "focus-sleep",
        "work" => "focus-work",
        "personal" => "focus-personal",
        _ => "focus-do-not-disturb",
    }
}

fn change(kind: &str, change: impl FnOnce(&mut Focus)) -> std::io::Result<()> {
    let mut focus = Focuses::load().mode(kind);
    change(&mut focus);
    saved("the Focus", Focuses::store_mode(kind, &focus))
}

pub fn pane() -> Pane {
    let focuses = use_watched(|| vec![domain_path("focus")], Focuses::load);
    let focuses = focuses.read().clone();
    let added: Vec<&str> = focuses.added().collect();
    let list = added.iter().fold(Section::new(), |list, kind| {
        let (symbol, tint) = tile(kind);
        list.row(Row::page(title(kind), page_id(kind)).symbol(symbol, tint))
    });
    let missing: Vec<&'static str> = Focuses::KINDS
        .into_iter()
        .filter(|kind| !added.contains(kind))
        .collect();
    let form = Form::new().section(list);
    let form = match missing.is_empty() {
        true => form,
        false => form.section(Section::new().header(AddFocus { missing })),
    };
    Focuses::KINDS.into_iter().fold(
        Pane::new("focus", tr!("focus"), Symbol::MoonFill, INDIGO, form),
        |pane, kind| {
            let page = mode_page(kind, focuses.mode(kind));
            match added.contains(&kind) {
                true => pane.page(page),
                false => pane,
            }
        },
    )
}

#[derive(PartialEq)]
struct AddFocus {
    missing: Vec<&'static str>,
}

impl Component for AddFocus {
    fn render(&self) -> impl IntoElement {
        let items = self.missing.iter().map(|kind| {
            let (symbol, _) = tile(kind);
            MenuItem::action(*kind, title(kind)).with_icon(MenuIcon::System(symbol))
        });
        let menu = MenuButton::new(tr!("focus-add"), items.collect())
            .pulls_down(true)
            .on_activate(|kind: String| {
                let _ = change(&kind, |_| {});
            });
        HStack::new()
            .width(Size::fill())
            .child(Spacer::new())
            .child(menu)
    }
}

fn mode_page(kind: &'static str, focus: Focus) -> Pane {
    let mut choosing = use_state(|| false);
    let mut timing = use_state(|| false);
    let mut chosen = use_state(|| 0usize);
    let mut removing = use_state(|| false);
    let (symbol, tint) = tile(kind);
    let allowed = Section::new()
        .header(
            HStack::new()
                .width(Size::fill())
                .child(SectionHeader {
                    title: tr!("allow-notifications"),
                    description: tr!("focus-allow-description").into(),
                })
                .sheet(choosing, move || {
                    AllowedApps {
                        kind,
                        open: choosing,
                    }
                    .into_element()
                }),
        )
        .row(
            Row::navigation(tr!("focus-apps"), move |()| choosing.set(true))
                .detail(apps_summary(&focus)),
        );
    let schedules = Section::new().header(
        HStack::new()
            .width(Size::fill())
            .child(SectionHeader {
                title: tr!("focus-schedule"),
                description: tr!("focus-schedule-description").into(),
            })
            .sheet(timing, move || {
                ScheduleSheet {
                    kind,
                    index: *chosen.peek(),
                    open: timing,
                }
                .into_element()
            })
            .maybe_child(removing.read().then_some(RemoveFocus {
                kind,
                open: removing,
            })),
    );
    let schedules = focus
        .schedules
        .iter()
        .enumerate()
        .fold(schedules, |section, (index, schedule)| {
            let hours = format!("{}–{}", time_label(schedule.from), time_label(schedule.to));
            section.row(
                Row::navigation(hours, move |()| {
                    chosen.set(index);
                    timing.set(true);
                })
                .symbol(Symbol::Clock, tint)
                .detail(format!(
                    "{} - {}",
                    match schedule.on {
                        true => tr!("focus-schedule-on"),
                        false => tr!("focus-schedule-off"),
                    },
                    days_summary(&schedule.days)
                )),
            )
        })
        .row(
            Row::new("").control(Button::new(tr!("focus-add-schedule")).on_press(move |_| {
                let added = change(kind, |focus| focus.schedules.push(Schedule::default()));
                if added.is_ok() {
                    chosen.set(Focuses::load().mode(kind).schedules.len() - 1);
                    timing.set(true);
                }
            })),
        );
    let form = Form::new()
        .section(Section::new().row(Row::new(title(kind)).symbol(symbol, tint)))
        .section(allowed)
        .section(schedules);
    let form = match kind == Focuses::DO_NOT_DISTURB {
        true => form,
        false => form.section(
            Section::new().row(Row::destructive(tr!("focus-remove"), move |()| {
                removing.set(true)
            })),
        ),
    };
    Pane::new(page_id(kind), title(kind), symbol, tint, form)
}

#[derive(PartialEq)]
struct RemoveFocus {
    kind: &'static str,
    open: State<bool>,
}

impl Component for RemoveFocus {
    fn render(&self) -> impl IntoElement {
        let kind = self.kind;
        let link = PageLink::current();
        rect()
            .position(Position::new_absolute())
            .alert(self.open, move || {
                Alert::new(tr!("focus-remove-question"), "")
                    .confirm(tr!("focus-remove-confirm"), move |_| {
                        if saved("the Focus", Focuses::remove_mode(kind)).is_ok()
                            && let Some(link) = link
                        {
                            link.replace("focus");
                        }
                    })
                    .destructive()
            })
    }
}

fn apps_summary(focus: &Focus) -> String {
    let count = focus.apps.len();
    match (focus.silences, count) {
        (false, 0) => tr!("focus-none-allowed").to_owned(),
        (true, 0) => tr!("focus-none-silenced").to_owned(),
        (false, _) => tr!("focus-allowed-count", count = count),
        (true, _) => tr!("focus-silenced-count", count = count),
    }
}

fn day_names() -> [&'static str; 7] {
    [
        tr!("day-sunday"),
        tr!("day-monday"),
        tr!("day-tuesday"),
        tr!("day-wednesday"),
        tr!("day-thursday"),
        tr!("day-friday"),
        tr!("day-saturday"),
    ]
}

fn days_summary(days: &[bool; 7]) -> String {
    match days {
        [true, true, true, true, true, true, true] => tr!("days-every").to_owned(),
        [false, true, true, true, true, true, false] => tr!("days-weekdays").to_owned(),
        [true, false, false, false, false, false, true] => tr!("days-weekends").to_owned(),
        _ => day_names()
            .iter()
            .zip(days)
            .filter(|(_, on)| **on)
            .map(|(name, _)| name.chars().take(3).collect::<String>())
            .collect::<Vec<String>>()
            .join(", "),
    }
}

#[derive(PartialEq)]
struct AllowedApps {
    kind: &'static str,
    open: State<bool>,
}

impl Component for AllowedApps {
    fn render(&self) -> impl IntoElement {
        let kind = self.kind;
        let focus = Focuses::load().mode(kind);
        let silences = use_synced(usize::from(focus.silences), move |chosen| {
            change(kind, |focus| focus.silences = chosen == 1)
        });
        let urgent = use_synced(focus.urgent, move |on| {
            change(kind, |focus| focus.urgent = on)
        });
        let description = match *silences.read() == 1 {
            true => tr!("focus-silence-some-description"),
            false => tr!("focus-allow-some-description"),
        };
        let apps = Section::new().row(
            Row::new(tr!("notifications")).detail(description).control(
                PopUpButton::new(tr!("notifications"), silences)
                    .item(tr!("focus-allow-some"))
                    .item(tr!("focus-silence-some")),
            ),
        );
        let known = Notifications::load().apps;
        let apps = match known.is_empty() {
            true => apps.row(Row::new(tr!("no-notifying-apps"))),
            false => known.into_iter().fold(apps, |section, (app_id, app)| {
                let row = Row::new(app.name.clone()).control(AppSwitch {
                    kind,
                    on: focus.apps.contains(&app_id),
                    app_id,
                    name: app.name,
                });
                section.row(match &app.icon {
                    Some(icon) => row.icon(app_icon(icon)),
                    None => row,
                })
            }),
        };
        let form = Form::new().section(apps).section(
            Section::new().row(
                Row::new(tr!("notifications-urgent"))
                    .detail(tr!("focus-urgent-description"))
                    .control(
                        Switch::new(tr!("notifications-urgent"), urgent).size(ControlSize::Mini),
                    ),
            ),
        );
        done_sheet(form, self.open)
    }
}

#[derive(PartialEq)]
struct AppSwitch {
    kind: &'static str,
    app_id: String,
    name: String,
    on: bool,
}

impl Component for AppSwitch {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.app_id)
    }

    fn render(&self) -> impl IntoElement {
        let (kind, app_id) = (self.kind, self.app_id.clone());
        let shown = use_synced(self.on, move |on| {
            change(kind, |focus| {
                focus.apps.retain(|app| *app != app_id);
                if on {
                    focus.apps.push(app_id.clone());
                }
            })
        });
        Switch::new(self.name.clone(), shown).size(ControlSize::Mini)
    }
}

#[derive(PartialEq)]
struct ScheduleSheet {
    kind: &'static str,
    index: usize,
    open: State<bool>,
}

impl ScheduleSheet {
    fn storing<T: 'static>(
        &self,
        set: impl Fn(&mut Schedule, T) + 'static,
    ) -> impl Fn(T) -> std::io::Result<()> + 'static {
        let (kind, index) = (self.kind, self.index);
        move |value| {
            change(kind, |focus| {
                if let Some(schedule) = focus.schedules.get_mut(index) {
                    set(schedule, value);
                }
            })
        }
    }
}

impl Component for ScheduleSheet {
    fn render(&self) -> impl IntoElement {
        let (kind, index) = (self.kind, self.index);
        let schedule = Focuses::load()
            .mode(kind)
            .schedules
            .get(index)
            .cloned()
            .unwrap_or_default();
        let on = use_synced(schedule.on, self.storing(|schedule, on| schedule.on = on));
        let from = use_synced(
            time(schedule.from),
            self.storing(|schedule, from| schedule.from = minutes(from)),
        );
        let to = use_synced(
            time(schedule.to),
            self.storing(|schedule, to| schedule.to = minutes(to)),
        );
        let days: [State<bool>; 7] = std::array::from_fn(|day| {
            use_synced(
                schedule.days[day],
                self.storing(move |schedule, on| schedule.days[day] = on),
            )
        });
        let repeat = day_names().into_iter().zip(days).fold(
            ToggleGroup::new(tr!("focus-repeat")),
            |group, (name, on)| {
                let initial: String = name.chars().take(1).collect();
                group.item(initial.to_uppercase(), Face::Bold, name, on)
            },
        );
        let form = Form::new()
            .section(
                Section::new().row(
                    Row::new(tr!("schedule"))
                        .detail(days_summary(&days.map(|day| *day.read())))
                        .control(Switch::new(tr!("schedule"), on)),
                ),
            )
            .section(
                Section::new()
                    .row(Row::new(tr!("focus-from")).control(time_field(tr!("focus-from"), from)))
                    .row(Row::new(tr!("focus-to")).control(time_field(tr!("focus-to"), to)))
                    .row(Row::new(tr!("focus-repeat")).control(repeat)),
            );
        let mut open = self.open;
        let mut removing = use_state(|| false);
        let form = form.section(
            Section::new().row(Row::destructive(tr!("focus-remove-schedule"), move |()| {
                removing.set(true)
            })),
        );
        let closing = done_row(open).alert(removing, move || {
            Alert::new(tr!("focus-remove-schedule-question"), "")
                .confirm(tr!("focus-remove-schedule-confirm"), move |_| {
                    let _ = change(kind, |focus| {
                        if index < focus.schedules.len() {
                            focus.schedules.remove(index);
                        }
                    });
                    open.set(false);
                })
                .destructive()
        });
        embedded(form.section(Section::new().header(closing))).into_element()
    }
}
