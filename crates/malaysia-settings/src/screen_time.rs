use std::collections::BTreeMap;

use bk::app::use_watched;
use bk::charts::{Chart, MarkKind, Series};
use bk::date::CivilDate;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::Alert;
use malaysia_config::{Day, ScreenTime, delete_usage, domain_path, week_of_usage};
use malaysia_design::SETTINGS_USAGE_CHART_HEIGHT;

use crate::apps::{ListedApp, app_row, named};
use crate::controls::{
    BLUE, GREEN, INDIGO, ORANGE, StoredSwitch, embedded, keep, pane_form, saved, trailing,
    use_synced,
};
use crate::general::AppPicker;
use crate::localize::tr;
use crate::night_shift::{HALF_HOUR, times};

const DOMAIN: &str = "screen-time";
const USAGE: &str = "screen-time-usage";
const LIMITS: &str = "screen-time-limits";
const DOWNTIME: &str = "screen-time-downtime";
const ALWAYS_ALLOWED: &str = "screen-time-always-allowed";
const LIMIT_MINUTES: [u16; 11] = [15, 30, 45, 60, 90, 120, 180, 240, 300, 360, 480];
const FIRST_LIMIT: u16 = 60;
const WEEK: u64 = 7;
const MINUTE: u64 = 60;
const HOUR: u64 = 3600;

pub fn pane() -> Pane {
    let page = |id: &'static str, title: &'static str, glyph: Symbol, tint: Rgba, form: Form| {
        Pane::new(id, title, glyph, tint, form)
    };
    Pane::new(
        "screen-time",
        tr!("screen-time"),
        Symbol::Hourglass,
        INDIGO,
        pane_form(Overview),
    )
    .topic(tr!("app-activity"))
    .page(page(
        USAGE,
        tr!("app-activity"),
        Symbol::SquareGrid,
        BLUE,
        pane_form(Usage),
    ))
    .page(page(
        DOWNTIME,
        tr!("downtime"),
        Symbol::Clock,
        INDIGO,
        pane_form(Downtime),
    ))
    .page(page(
        LIMITS,
        tr!("app-limits"),
        Symbol::Timer,
        ORANGE,
        pane_form(Limits),
    ))
    .page(page(
        ALWAYS_ALLOWED,
        tr!("always-allowed"),
        Symbol::CheckmarkCircle,
        GREEN,
        pane_form(AlwaysAllowed),
    ))
}

fn use_screen_time() -> ScreenTime {
    use_watched(|| vec![domain_path(DOMAIN)], ScreenTime::load)
        .read()
        .clone()
}

fn use_week() -> Vec<Day> {
    use_watched(|| vec![domain_path(DOMAIN)], week_of_usage)
        .read()
        .clone()
}

fn duration(seconds: u64) -> String {
    let (hours, minutes) = (seconds / HOUR, seconds / MINUTE % 60);
    match (hours, minutes) {
        (0, _) => tr!("duration-minutes", minutes = minutes),
        (_, 0) => tr!("duration-hours", hours = hours),
        _ => tr!("duration", hours = hours, minutes = minutes),
    }
}

fn totals(days: &[Day]) -> Vec<(String, u64)> {
    let mut apps: BTreeMap<&String, u64> = BTreeMap::new();
    for (app, seconds) in days.iter().flatten() {
        *apps.entry(app).or_default() += seconds;
    }
    let mut apps: Vec<(String, u64)> = apps
        .into_iter()
        .filter(|(_, seconds)| *seconds >= MINUTE)
        .map(|(app, seconds)| (app.clone(), seconds))
        .collect();
    apps.sort_by_key(|(_, seconds)| std::cmp::Reverse(*seconds));
    apps
}

fn day_initials() -> Vec<String> {
    let initials: Vec<char> = tr!("weekday-initials").chars().collect();
    (0..WEEK as i64)
        .rev()
        .map(|ago| {
            let weekday = CivilDate::today().add_days(-ago).weekday_from_monday();
            initials
                .get(weekday as usize)
                .map(char::to_string)
                .unwrap_or_default()
        })
        .collect()
}

fn count(apps: usize) -> String {
    match apps {
        0 => tr!("none").to_owned(),
        apps => tr!("app-count", count = apps),
    }
}

#[derive(PartialEq)]
struct Overview;

impl Component for Overview {
    fn render(&self) -> impl IntoElement {
        let settings = use_screen_time();
        let week = use_week();
        let mut stopping = use_state(|| false);
        let intro = Section::new().row(
            Row::new(tr!("screen-time"))
                .detail(tr!("screen-time-description"))
                .symbol(Symbol::Hourglass, INDIGO),
        );
        let form = Form::new().section(intro);
        let form = match settings.app_activity {
            false => form.section(
                Section::new()
                    .row(Row::button(tr!("app-activity-turn-on"), |_| {
                        let _ = keep(DOMAIN, "app-activity", true);
                    }))
                    .footer(tr!("app-activity-footer")),
            ),
            true => {
                let downtime = match settings.downtime {
                    true => tr!("on"),
                    false => tr!("off"),
                };
                form.section(Section::new().child(Week { week }))
                    .section(
                        Section::new().row(
                            Row::page(tr!("app-activity"), USAGE)
                                .detail(tr!("app-activity-detail"))
                                .symbol(Symbol::SquareGrid, BLUE),
                        ),
                    )
                    .section(
                        Section::new()
                            .row(
                                Row::page(tr!("downtime"), DOWNTIME)
                                    .detail(downtime)
                                    .symbol(Symbol::Clock, INDIGO),
                            )
                            .row(
                                Row::page(tr!("app-limits"), LIMITS)
                                    .detail(count(settings.limits.len()))
                                    .symbol(Symbol::Timer, ORANGE),
                            )
                            .row(
                                Row::page(tr!("always-allowed"), ALWAYS_ALLOWED)
                                    .detail(count(settings.always_allowed.len()))
                                    .symbol(Symbol::CheckmarkCircle, GREEN),
                            ),
                    )
                    .section(
                        Section::new()
                            .row(Row::button(tr!("app-activity-turn-off"), move |_| {
                                stopping.set(true)
                            }))
                            .footer(tr!("app-activity-footer")),
                    )
            }
        };
        rect()
            .width(Size::fill())
            .child(embedded(form))
            .alert(stopping, move || {
                Alert::new(
                    tr!("app-activity-turn-off-question"),
                    tr!("app-activity-turn-off-detail"),
                )
                .confirm(tr!("turn-off"), move |_| {
                    if keep(DOMAIN, "app-activity", false).is_ok() {
                        let _ = saved("the deletion of the screen time", delete_usage());
                    }
                    stopping.set(false);
                })
                .destructive()
            })
    }
}

#[derive(PartialEq)]
struct Week {
    week: Vec<Day>,
}

impl Component for Week {
    fn render(&self) -> impl IntoElement {
        let days: Vec<u64> = self.week.iter().map(|day| day.values().sum()).collect();
        let average = days.iter().sum::<u64>() / WEEK;
        let (unit, seconds) = match days.iter().max() {
            Some(longest) if *longest >= HOUR => (tr!("hours-unit"), HOUR),
            _ => (tr!("minutes-unit"), MINUTE),
        };
        let scaled = |value: u64| value as f64 / seconds as f64;
        VStack::new()
            .width(Size::fill())
            .cross_align(Alignment::Start)
            .spacing(SPACE_1)
            .child(Text::new(tr!("daily-average")))
            .child(Text::new(duration(average)).font(TITLE))
            .child(
                Chart::new(tr!("daily-average"), MarkKind::Bar)
                    .series(Series::new(
                        tr!("screen-time"),
                        days.iter().map(|day| scaled(*day)).collect(),
                    ))
                    .x_labels(day_initials())
                    .unit(unit)
                    .rule(scaled(average), tr!("average-short"))
                    .height(SETTINGS_USAGE_CHART_HEIGHT),
            )
    }
}

#[derive(PartialEq)]
struct Usage;

impl Component for Usage {
    fn render(&self) -> impl IntoElement {
        let week = use_week();
        let shown = use_state(|| 0usize);
        let days = match *shown.read() {
            0 => &week[week.len().saturating_sub(1)..],
            _ => &week[..],
        };
        let apps = totals(days);
        let total: u64 = apps.iter().map(|(_, seconds)| seconds).sum();
        let summary = Section::new()
            .row(
                Row::new(tr!("show-usage")).control(
                    PopUpButton::new(tr!("show-usage"), shown)
                        .item(tr!("today"))
                        .item(tr!("last-seven-days")),
                ),
            )
            .row(Row::value(tr!("total-time"), duration(total)));
        let list = match apps.is_empty() {
            true => Section::new().row(Row::new(tr!("no-usage"))),
            false => apps.iter().fold(Section::new(), |section, (app, seconds)| {
                section.row(
                    app_row(&named(app)).control(
                        Text::new(duration(*seconds))
                            .foreground_style(ShapeStyle::Role(Role::SecondaryLabel)),
                    ),
                )
            }),
        };
        embedded(Form::new().section(summary).section(list))
    }
}

#[derive(PartialEq)]
struct Downtime;

impl Component for Downtime {
    fn render(&self) -> impl IntoElement {
        let settings = use_screen_time();
        let store = |key: &'static str| {
            move |half: usize| keep(DOMAIN, key, half as i64 * i64::from(HALF_HOUR))
        };
        let from = use_synced(
            usize::from(settings.downtime_from / HALF_HOUR),
            store("downtime-from"),
        );
        let to = use_synced(
            usize::from(settings.downtime_to / HALF_HOUR),
            store("downtime-to"),
        );
        let section = Section::new().row(Row::new(tr!("downtime")).control(StoredSwitch {
            domain: DOMAIN,
            key: "downtime",
            label: tr!("downtime"),
            on: settings.downtime,
        }));
        let section = match settings.downtime {
            true => section
                .row(Row::new(tr!("downtime-from")).control(times(tr!("downtime-from"), from)))
                .row(Row::new(tr!("downtime-to")).control(times(tr!("downtime-to"), to))),
            false => section,
        };
        embedded(Form::new().section(section.footer(tr!("downtime-footer"))))
    }
}

fn app_list(
    apps: Vec<(ListedApp, Element)>,
    empty: &'static str,
    footer: &'static str,
    mut adding: State<bool>,
) -> Form {
    let section = match apps.is_empty() {
        true => Section::new().row(Row::new(empty)),
        false => apps
            .into_iter()
            .fold(Section::new(), |section, (app, control)| {
                section.row(app_row(&app).control(control))
            }),
    };
    embedded(
        Form::new()
            .section(section.footer(footer))
            .section(Section::new().row(Row::button(tr!("add-app"), move |_| adding.set(true)))),
    )
}

#[derive(PartialEq)]
struct Limits;

impl Component for Limits {
    fn render(&self) -> impl IntoElement {
        let limits = use_screen_time().limits;
        let adding = use_state(|| false);
        let left_out: Vec<String> = limits.keys().cloned().collect();
        let apps = limits
            .into_iter()
            .map(|(app_id, minutes)| {
                let removed = app_id.clone();
                let control = trailing(vec![
                    Limit {
                        app_id: app_id.clone(),
                        minutes,
                    }
                    .into_element(),
                    Button::new(tr!("remove"))
                        .on_press(move |_| store_limit(&removed, None))
                        .into_element(),
                ]);
                (named(&app_id), control.into_element())
            })
            .collect();
        rect()
            .width(Size::fill())
            .child(app_list(
                apps,
                tr!("no-app-limits"),
                tr!("app-limits-footer"),
                adding,
            ))
            .sheet(adding, move || {
                AppPicker {
                    left_out: left_out.clone(),
                    open: adding,
                    on_pick: Callback::new(|app: ListedApp| {
                        store_limit(&app.id, Some(FIRST_LIMIT))
                    }),
                }
                .into_element()
            })
    }
}

fn store_limit(app_id: &str, minutes: Option<u16>) {
    let _ = saved("the app limit", ScreenTime::store_limit(app_id, minutes));
}

#[derive(PartialEq)]
struct Limit {
    app_id: String,
    minutes: u16,
}

fn offered_limits(current: u16) -> Vec<u16> {
    let mut offered = LIMIT_MINUTES.to_vec();
    if let Err(place) = offered.binary_search(&current) {
        offered.insert(place, current);
    }
    offered
}

impl Component for Limit {
    fn render(&self) -> impl IntoElement {
        let offered = offered_limits(self.minutes);
        let chosen = offered
            .iter()
            .position(|minutes| *minutes == self.minutes)
            .unwrap_or_default();
        let (app_id, choices) = (self.app_id.clone(), offered.clone());
        let selection = use_synced(chosen, move |index: usize| {
            saved(
                "the app limit",
                ScreenTime::store_limit(&app_id, Some(choices[index])),
            )
        });
        offered.iter().fold(
            PopUpButton::new(tr!("time-limit"), selection),
            |popup, minutes| popup.item(duration(u64::from(*minutes) * MINUTE)),
        )
    }
}

#[derive(PartialEq)]
struct AlwaysAllowed;

impl Component for AlwaysAllowed {
    fn render(&self) -> impl IntoElement {
        let allowed = use_screen_time().always_allowed;
        let adding = use_state(|| false);
        let store = |apps: Vec<String>| {
            let _ = keep(DOMAIN, "always-allowed", apps);
        };
        let apps = allowed
            .iter()
            .map(|app_id| {
                let mut kept = allowed.clone();
                kept.retain(|kept| kept != app_id);
                let control = Button::new(tr!("remove")).on_press(move |_| store(kept.clone()));
                (named(app_id), control.into_element())
            })
            .collect();
        rect()
            .width(Size::fill())
            .child(app_list(
                apps,
                tr!("no-always-allowed"),
                tr!("always-allowed-footer"),
                adding,
            ))
            .sheet(adding, move || {
                let allowed = allowed.clone();
                AppPicker {
                    left_out: allowed.clone(),
                    open: adding,
                    on_pick: Callback::new(move |app: ListedApp| {
                        let mut apps = allowed.clone();
                        apps.push(app.id);
                        store(apps);
                    }),
                }
                .into_element()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_week_adds_each_app_up_longest_first_and_hides_less_than_a_minute() {
        let day = |apps: &[(&str, u64)]| -> Day {
            apps.iter()
                .map(|(app, seconds)| ((*app).to_owned(), *seconds))
                .collect()
        };
        let week = [
            day(&[("mail", 50), ("notes", 90)]),
            day(&[("mail", 80), ("clock", 59)]),
        ];
        assert_eq!(
            totals(&week),
            [("mail".to_owned(), 130), ("notes".to_owned(), 90)]
        );
    }

    #[test]
    fn a_limit_set_by_hand_is_offered_among_the_usual_ones() {
        assert_eq!(offered_limits(60).len(), LIMIT_MINUTES.len());
        assert_eq!(offered_limits(50)[3], 50);
    }
}
