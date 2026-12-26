use std::path::PathBuf;
use std::process::Command;

use bk::app::use_watched;
use bk::date::CivilDate;
use bk::prelude::*;
use bk::sidebar::SymbolTile;
use bk::styles::SymbolTileStyle;
use bk::views::feedback::{Alert, SheetButtons};
use config::{SoftwareUpdate, domain_path, local_time};
use ctappearance::byte_count;
use ctdesign::{LIST_GROUP, MONO, SETTINGS};
use design::{SETTINGS_UPDATE_ICON, SETTINGS_UPDATE_ICON_LARGE};
use services::apps::themed_icon;
use services::bus::{Feed, use_live};
use services::software_update::{
    Blocked, Change, Failure, Generation, Order, Source, Status, Step, Store, Update, Updates,
    cancel, follow, order,
};
use torin::prelude::Position;

use crate::apps::{app_row, named};
use crate::controls::{
    GREEN, StoredSwitch, copied_row, done_row, done_sheet, embedded, spinner, trailing,
};
use crate::localize::tr;

const SHOWN_ROWS: f32 = 7.0;
const PLAIN_TILE: [&[u8]; 2] = [
    include_bytes!("symbols/update-tile.svg"),
    include_bytes!("symbols/update-tile-dark.svg"),
];
const TUX: Icon = Icon {
    tile: [
        include_bytes!("symbols/update-tile-kernel.svg"),
        include_bytes!("symbols/update-tile-kernel-dark.svg"),
    ],
    mark: Mark::Drawn([include_bytes!("symbols/tux.svg"); 2]),
};
const GNU: Icon = Icon {
    tile: PLAIN_TILE,
    mark: Mark::Ink(include_bytes!("symbols/gnu.svg")),
};
const SYSTEMD: Icon = Icon {
    tile: PLAIN_TILE,
    mark: Mark::Drawn([
        include_bytes!("symbols/systemd.svg"),
        include_bytes!("symbols/systemd-dark.svg"),
    ]),
};
const FLATPAK: Icon = Icon {
    tile: PLAIN_TILE,
    mark: Mark::Drawn([include_bytes!("symbols/flatpak.svg"); 2]),
};
const SNAPCRAFT: Icon = Icon {
    tile: PLAIN_TILE,
    mark: Mark::Drawn([include_bytes!("symbols/snapcraft.svg"); 2]),
};
const SYSTEM: Icon = Icon {
    tile: [include_bytes!("symbols/update-system.svg"); 2],
    mark: Mark::None,
};
const DRIVER: Icon = Icon {
    tile: [
        include_bytes!("symbols/update-driver.svg"),
        include_bytes!("symbols/update-driver-dark.svg"),
    ],
    mark: Mark::None,
};
const PACKAGES: Icon = Icon {
    tile: [
        include_bytes!("symbols/update-packages.svg"),
        include_bytes!("symbols/update-packages-dark.svg"),
    ],
    mark: Mark::None,
};
const MALAYSIA: Icon = Icon {
    tile: [include_bytes!("../../shell/src/greetings/malaysia.svg"); 2],
    mark: Mark::None,
};

const DESKTOP: &str = "malaysia-compositor";
const KERNEL: &str = "linux";
const NVIDIA: &str = "nvidia-x11";
const MESA: &str = "mesa";
const HIGHLIGHTS: [&str; 6] = [KERNEL, NVIDIA, MESA, "systemd", "glibc", DESKTOP];

struct Icon {
    tile: [&'static [u8]; 2],
    mark: Mark,
}

enum Mark {
    None,
    Drawn([&'static [u8]; 2]),
    Ink(&'static [u8]),
}

fn drawing(icon: Icon, size: f32) -> Element {
    let resolved = bk::theme::resolved();
    let version = usize::from(resolved.scheme.is_dark() || resolved.icon_dark);
    let drawn = |bytes| Image::data(bytes).frame(size, size);
    let mark = match icon.mark {
        Mark::None => None,
        Mark::Drawn(versions) => Some(drawn(versions[version])),
        Mark::Ink(bytes) => Some(
            drawn(bytes)
                .rendering_mode(TemplateRenderingMode::Template)
                .color(Palette::current().label),
        ),
    };
    rect()
        .width(Size::px(size))
        .height(Size::px(size))
        .child(drawn(icon.tile[version]))
        .maybe_child(mark.map(|mark| {
            rect()
                .position(Position::new_absolute().top(0.0).left(0.0))
                .layer(1)
                .child(mark)
        }))
        .into_element()
}

fn logo(status: &Status, size: f32) -> Element {
    match status.logo.as_deref().and_then(themed_icon) {
        Some(file) => Image::contents_of_file(file)
            .frame(size, size)
            .into_element(),
        None => drawing(SYSTEM, size),
    }
}

fn system(name: &str, version: &str) -> String {
    match version.is_empty() {
        true => name.to_owned(),
        false => tr!("update-system", name = name, version = version),
    }
}

fn date(year: i32, month: u32, day: u32) -> String {
    let date = tr!("update-date", month = month, day = day);
    match year == CivilDate::today().year {
        true => date,
        false => tr!("update-date-year", date = date, year = year.to_string()),
    }
}

fn date_of(seconds: i64) -> String {
    let local = local_time(seconds);
    date(
        local.tm_year + 1900,
        local.tm_mon as u32 + 1,
        local.tm_mday as u32,
    )
}

fn published(status: &Status) -> Option<String> {
    let mut parts = status.date.as_deref()?.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    Some(date(year, month, parts.next()?.parse().ok()?))
}

fn size(bytes: i64) -> Option<String> {
    let size = byte_count(bytes.unsigned_abs());
    match bytes.signum() {
        1 => Some(tr!("update-size-more", size = size)),
        -1 => Some(tr!("update-size-less", size = size)),
        _ => None,
    }
}

fn first(version: &str) -> &str {
    version.split(", ").next().unwrap_or(version)
}

fn versions(change: &Change) -> Option<String> {
    match (&change.before, &change.after) {
        (None, Some(after)) if after.is_empty() => Some(tr!("update-added").to_owned()),
        (None, Some(after)) => Some(format!("{}, {}", first(after), tr!("update-added"))),
        (_, None) => Some(tr!("update-removed").to_owned()),
        (Some(before), Some(after)) if before.is_empty() || after.is_empty() => None,
        (Some(before), Some(after)) => Some(format!("{} → {}", first(before), first(after))),
    }
}

fn told(failure: &Failure) -> String {
    match failure {
        Failure::Offline => tr!("update-offline").to_owned(),
        Failure::Unanswered => tr!("update-unanswered").to_owned(),
        Failure::NotAuthorized => tr!("update-refused").to_owned(),
        Failure::SeveralConfigurations => tr!("update-several").to_owned(),
        Failure::Cancelled => String::new(),
        Failure::Told(text) => {
            let text = text.trim();
            match text.is_empty() {
                true => tr!("update-failed").to_owned(),
                false => format!("{}\n{text}", tr!("update-failed")),
            }
        }
    }
}

fn input_name(input: &str, status: &Status) -> String {
    match input {
        "nixpkgs" => status.name.clone(),
        "malaysia" => "Malaysia".to_owned(),
        other => other.to_owned(),
    }
}

fn input_names(inputs: &[String], status: &Status) -> String {
    let names: Vec<String> = inputs
        .iter()
        .map(|input| input_name(input, status))
        .collect();
    names.join(", ")
}

fn info(label: &'static str, mut open: State<bool>) -> Element {
    IconButton::new(Symbol::InfoCircle, label)
        .style(|style| IconButtonStyle {
            size: (SETTINGS.form_more, SETTINGS.form_more),
            icon_size: SETTINGS.form_more,
            ..style
        })
        .on_press(move |_| open.set(true))
        .into_element()
}

fn ask(label: &'static str, wanted: Order) -> Button {
    Button::new(label).on_press(move |_| order(wanted))
}

fn small(text: impl Into<std::borrow::Cow<'static, str>>) -> Text {
    Text::new(text)
        .font(SUBHEADLINE)
        .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
        .width(Size::fill())
}

fn restart() {
    match Command::new("malaysia-shell")
        .args(["power", "restart"])
        .spawn()
    {
        Ok(mut asked) => _ = std::thread::spawn(move || asked.wait()),
        Err(error) => eprintln!("the restart was not asked for: {error}"),
    }
}

#[derive(PartialEq)]
pub struct SoftwareUpdates;

impl Component for SoftwareUpdates {
    fn render(&self) -> impl IntoElement {
        let live = use_live::<Status>();
        use_hook(move || {
            live.start(follow);
            order(Order::Open);
        });
        let details = use_state(|| false);
        let automatic = use_state(|| false);
        let mut previous = use_state(|| false);
        let confirming = use_state(|| false);
        let chosen = use_state(|| None::<Generation>);
        let (flatpaks_shown, snaps_shown) = (use_state(|| false), use_state(|| false));
        let settings = use_watched(
            || vec![domain_path(SoftwareUpdate::DOMAIN)],
            SoftwareUpdate::load,
        );
        let status = match &*live.feed.read() {
            Feed::Ready(status) => status.clone(),
            _ => return spinner(tr!("update-checking")).into_element(),
        };
        let idle = status.step == Step::Idle;
        let nixos = status.source != Source::Elsewhere;
        let mut form = embedded(Form::new()).section(main_section(&status, details));
        let mut also = Section::titled(tr!("update-also"));
        let mut any = false;
        for (store, updates, shown) in [
            (Store::Flatpak, &status.flatpaks, flatpaks_shown),
            (Store::Snap, &status.snaps, snaps_shown),
        ] {
            if let Some(row) = store_row(store, updates, status.step, shown) {
                any = true;
                also = also.row(row);
            }
        }
        if any {
            form = form.section(also);
        }
        if nixos {
            let wanted = settings.read().clone();
            let state = if status.installs_itself || wanted.download {
                tr!("on")
            } else if wanted.check {
                tr!("update-automatic-check")
            } else {
                tr!("off")
            };
            let mut options = Section::new();
            if waiting(&status)
                && let Some(installed) = status.installed
            {
                options = options.row(Row::value(
                    tr!("update-installed"),
                    tr!(
                        "update-installed-on",
                        system = system(&status.name, &status.version),
                        date = date_of(installed)
                    ),
                ));
            }
            options = options.row(Row::new(tr!("update-automatic")).control(trailing(vec![
                    Text::new(state)
                        .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
                        .into_element(),
                    info(tr!("update-automatic"), automatic),
                ])));
            if let Some(branch) = &status.branch {
                options = options.row(
                    Row::value(
                        tr!("update-channel", name = status.name.clone()),
                        branch.clone(),
                    )
                    .detail(tr!("update-channel-detail")),
                );
            }
            form = form.section(options);
        }
        if status.generations.len() > 1 {
            form = form.section(
                Section::new().child(
                    VStack::new()
                        .width(Size::fill())
                        .padding(SPACE_3)
                        .spacing(SPACE_2)
                        .cross_align(Alignment::Start)
                        .child(small(tr!("update-previous-kept")))
                        .child(
                            Button::new(tr!("update-go-back"))
                                .on_press(move |_| previous.set(true))
                                .disabled(!idle),
                        ),
                ),
            );
        }
        let (shown, options, kept) = (status.clone(), status.clone(), status.generations.clone());
        let (flatpaks, snaps) = (status.flatpaks.clone(), status.snaps.clone());
        rect()
            .width(Size::fill())
            .child(form)
            .sheet(details, move || {
                Details {
                    status: shown.clone(),
                    open: details,
                }
                .into_element()
            })
            .sheet(automatic, move || {
                Automatic {
                    status: options.clone(),
                    open: automatic,
                }
                .into_element()
            })
            .sheet(previous, move || {
                previous_versions(&kept, previous, chosen, confirming)
            })
            .sheet(flatpaks_shown, move || app_list(&flatpaks, flatpaks_shown))
            .sheet(snaps_shown, move || app_list(&snaps, snaps_shown))
            .alert(confirming, move || {
                let chosen = chosen.read().clone();
                let (number, installed) = chosen.map_or((0, 0), |generation| {
                    (generation.number, generation.installed)
                });
                Alert::new(
                    tr!("update-go-back-question", number = number.to_string()),
                    tr!("update-go-back-message", date = date_of(installed)),
                )
                .confirm(tr!("update-go-back-confirm"), move |_| {
                    order(Order::GoBack(number));
                })
                .destructive()
            })
            .into_element()
    }
}

fn waiting(status: &Status) -> bool {
    !status.newer.is_empty() || status.prepared.is_some()
}

fn main_section(status: &Status, details: State<bool>) -> Section {
    let current = system(&status.name, &status.version);
    let icon = || logo(status, SETTINGS_UPDATE_ICON);
    let check = || ask(tr!("update-check"), Order::Check).disabled(status.step != Step::Idle);
    let section = Section::new();
    let row = |title: String| Row::new(title).icon(icon());
    let section = match (status.step, &status.source) {
        (Step::Checking, _) => section.row(
            row(current)
                .detail(tr!("update-checking"))
                .control(spinner(tr!("update-checking"))),
        ),
        (_, Source::Elsewhere) => section.row(
            row(current)
                .detail(tr!("update-elsewhere", name = status.name.clone()))
                .control(check()),
        ),
        (Step::Preparing { done, expected }, _) => {
            let label = tr!("update-preparing");
            let (bar, detail) = match expected {
                0 => (ProgressView::indeterminate(label), None),
                expected => (
                    ProgressView::determinate(label, done as f32 / expected as f32),
                    Some(tr!(
                        "update-prepared-count",
                        done = done.to_string(),
                        expected = expected.to_string()
                    )),
                ),
            };
            let mut preparing = row(label.to_owned())
                .control(Button::new(tr!("update-cancel")).on_press(|_| cancel()));
            if let Some(detail) = detail {
                preparing = preparing.detail(detail);
            }
            section
                .row(preparing)
                .child(rect().width(Size::fill()).padding(SPACE_3).child(bar))
        }
        (Step::Installing, _) => section
            .row(row(current).detail(tr!("update-installing")))
            .child(
                rect()
                    .width(Size::fill())
                    .padding(SPACE_3)
                    .child(ProgressView::indeterminate(tr!("update-installing"))),
            ),
        (_, Source::Unknown) => section.row(
            row(current)
                .detail(tr!("update-no-configuration"))
                .control(check()),
        ),
        _ if waiting(status) => available(section, status, details),
        _ if status.needs_restart => {
            let mut controls = vec![
                Button::new(tr!("update-restart"))
                    .on_press(|_| restart())
                    .into_element(),
            ];
            if !status.changes.is_empty() {
                controls.push(info(tr!("update-more"), details));
            }
            section.row(
                row(tr!("update-restart-needed").to_owned())
                    .detail(current)
                    .control(trailing(controls)),
            )
        }
        _ => {
            let installed = match published(status) {
                Some(date) => tr!("update-installed-on", system = current.clone(), date = date),
                None => current.clone(),
            };
            section.row(match status.checked {
                Some(_) => Row::new(tr!("update-current"))
                    .icon(
                        SymbolTile::new(Symbol::CheckmarkCircleFill, GREEN).style(|style| {
                            SymbolTileStyle {
                                size: SETTINGS_UPDATE_ICON,
                                ..style
                            }
                        }),
                    )
                    .detail(installed)
                    .control(check()),
                None => row(current)
                    .detail(tr!("update-not-checked"))
                    .control(check()),
            })
        }
    };
    let section = match &status.failure {
        Some(failure) => section.child(
            Text::new(told(failure))
                .font(SUBHEADLINE)
                .foreground_style(ShapeStyle::System(SystemColor::Red))
                .text_selection(true)
                .width(Size::fill())
                .padding(SPACE_3),
        ),
        None => section,
    };
    match status.unknown.is_empty() {
        true => section,
        false => section.footer(tr!(
            "update-unknown",
            names = input_names(&status.unknown, status)
        )),
    }
}

fn available(section: Section, status: &Status, details: State<bool>) -> Section {
    let known = status.prepared.is_some();
    let idle = status.step == Step::Idle;
    let title = match &status.prepared {
        Some(version) => system(&status.name, version),
        None => tr!("update-newer", names = input_names(&status.newer, status)),
    };
    let bytes = status.changes.iter().map(|change| change.bytes).sum();
    let detail: Vec<String> = published(status)
        .into_iter()
        .chain(size(bytes).filter(|_| known))
        .collect();
    let mut controls = Vec::new();
    if !known && matches!(status.source, Source::Flake { .. }) {
        controls.push(
            ask(tr!("update-download"), Order::Prepare)
                .disabled(!idle)
                .into_element(),
        );
    }
    controls.push(
        ask(tr!("update-now"), Order::Install)
            .disabled(!idle)
            .into_element(),
    );
    if known {
        controls.push(info(tr!("update-more"), details));
    }
    let after = |names: &[&str]| {
        status
            .changes
            .iter()
            .find(|change| known && names.contains(&change.name.as_str()))
            .and_then(|change| change.after.as_deref())
            .filter(|version| !version.is_empty())
    };
    let brings = match (after(&[KERNEL]), after(&[NVIDIA, MESA])) {
        (Some(kernel), Some(_)) => Some(tr!("update-brings-both", version = first(kernel))),
        (Some(kernel), None) => Some(tr!("update-brings-kernel", version = first(kernel))),
        (None, Some(_)) => Some(tr!("update-brings-graphics").to_owned()),
        (None, None) => None,
    };
    let news = status.home.clone().map(|home| {
        let uri = home.clone();
        VStack::new()
            .cross_align(Alignment::Start)
            .child(small(tr!("update-news", name = status.name.clone())))
            .child(
                Button::new(home)
                    .style(ButtonStyle::link)
                    .on_press(move |_| {
                        let uri = uri.clone();
                        spawn(async move { bk::portal::open_uri(&uri, false).await });
                    }),
            )
    });
    section
        .row(
            Row::new(title)
                .icon(logo(status, SETTINGS_UPDATE_ICON))
                .detail(detail.join(" — "))
                .control(trailing(controls)),
        )
        .child(
            VStack::new()
                .width(Size::fill())
                .padding(SPACE_3)
                .spacing(SPACE_2)
                .cross_align(Alignment::Start)
                .maybe_child(brings.map(small))
                .maybe_child(news)
                .child(small(tr!("update-then-restart"))),
        )
}

fn store_row(store: Store, updates: &Updates, step: Step, shown: State<bool>) -> Option<Row> {
    let (title, drawn) = match store {
        Store::Flatpak => (tr!("update-flatpak"), FLATPAK),
        Store::Snap => (tr!("update-snap"), SNAPCRAFT),
    };
    let row = Row::new(title).icon(drawing(drawn, SETTINGS_UPDATE_ICON));
    if step == Step::UpdatingApps(store) {
        return Some(
            row.detail(tr!("update-apps-working"))
                .control(spinner(tr!("update-apps-working"))),
        );
    }
    let updates = match updates.as_ref()? {
        Ok(updates) if updates.is_empty() => return None,
        Ok(updates) => updates,
        Err(failure) => return Some(row.detail(told(failure)).status(SystemColor::Red)),
    };
    let count = tr!("update-count", count = updates.len());
    let bytes: u64 = updates.iter().map(|update| update.bytes).sum();
    let mut detail = match bytes {
        0 => count,
        bytes => tr!("update-count-size", count = count, size = byte_count(bytes)),
    };
    if updates.iter().any(|update| update.blocked.is_some()) {
        detail = format!("{detail}\n{}", tr!("update-some-held"));
    }
    Some(row.detail(detail).control(trailing(vec![
            ask(tr!("update-now"), Order::UpdateApps(store))
                .disabled(step != Step::Idle)
                .into_element(),
            info(tr!("update-more"), shown),
        ])))
}

fn scrolling(rows: usize, form: Form) -> Element {
    match rows as f32 > SHOWN_ROWS {
        true => ScrollView::new()
            .width(Size::fill())
            .height(Size::px(LIST_GROUP.row_min_height * SHOWN_ROWS))
            .child(form)
            .into_element(),
        false => form.into_element(),
    }
}

fn app_list(updates: &Updates, open: State<bool>) -> Element {
    let updates: &[Update] = match updates {
        Some(Ok(updates)) => updates,
        _ => &[],
    };
    let rows = updates.iter().fold(Section::new(), |section, update| {
        let mut app = named(&update.id);
        app.name = update.name.clone();
        let detail = match update.blocked {
            Some(Blocked::Held) => tr!("update-held").to_owned(),
            Some(Blocked::Running) => tr!("update-running").to_owned(),
            None if update.version.is_empty() => String::new(),
            None => tr!("update-version", version = update.version.clone()),
        };
        let row = app_row(&app);
        let row = match detail.is_empty() {
            true => row,
            false => row.detail(detail),
        };
        section.row(match update.bytes {
            0 => row,
            bytes => row.control(Text::new(byte_count(bytes))),
        })
    });
    VStack::new()
        .child(scrolling(
            updates.len(),
            embedded(Form::new()).section(rows),
        ))
        .child(done_row(open))
        .into_element()
}

fn previous_versions(
    generations: &[Generation],
    mut open: State<bool>,
    mut chosen: State<Option<Generation>>,
    mut confirming: State<bool>,
) -> Element {
    let rows = generations
        .iter()
        .filter(|generation| !generation.current)
        .fold(Section::new(), |section, generation| {
            let picked = generation.clone();
            section.row(
                Row::new(generation.version.clone())
                    .detail(tr!(
                        "update-generation-detail",
                        date = date_of(generation.installed),
                        kernel = generation.kernel.clone()
                    ))
                    .badge(tr!(
                        "update-generation",
                        number = generation.number.to_string()
                    ))
                    .control(Button::new(tr!("update-go-back-to")).on_press(move |_| {
                        chosen.set(Some(picked.clone()));
                        open.set(false);
                        confirming.set(true);
                    })),
            )
        });
    VStack::new()
        .child(scrolling(
            generations.len() - 1,
            embedded(Form::new()).section(rows),
        ))
        .child(done_row(open))
        .into_element()
}

#[derive(PartialEq)]
struct Details {
    status: Status,
    open: State<bool>,
}

impl Component for Details {
    fn render(&self) -> impl IntoElement {
        let (status, mut open) = (&self.status, self.open);
        let mut all = use_state(|| false);
        let shown = *all.read();
        let (known, others): (Vec<&Change>, Vec<&Change>) = status
            .changes
            .iter()
            .partition(|change| HIGHLIGHTS.contains(&change.name.as_str()));
        let highlight = |name: &str| known.iter().find(|change| change.name == name);
        let rows = HIGHLIGHTS
            .iter()
            .filter_map(|name| highlight(name))
            .fold(Section::new(), |section, change| {
                section.row(change_row(change))
            });
        let rows = match others.is_empty() {
            true => rows,
            false => rows.row(
                Row::new(tr!("update-others", count = others.len()))
                    .detail(tr!("update-others-detail"))
                    .icon(drawing(PACKAGES, SETTINGS_UPDATE_ICON))
                    .control(
                        Button::new(match shown {
                            true => tr!("update-list-back"),
                            false => tr!("update-list"),
                        })
                        .on_press(move |_| all.set(!shown)),
                    ),
            ),
        };
        let list: Vec<String> = others
            .iter()
            .map(|change| {
                [
                    Some(change.name.clone()),
                    versions(change),
                    size(change.bytes),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("  ")
            })
            .collect();
        let version = status.prepared.as_deref().unwrap_or(&status.version);
        let summary = tr!(
            "update-details-summary",
            system = system(&status.name, version),
            count = status.changes.len()
        );
        let bytes = status.changes.iter().map(|change| change.bytes).sum();
        let summary = match size(bytes) {
            Some(size) => format!("{summary}, {size}"),
            None => summary,
        };
        let header = HStack::new()
            .width(Size::fill())
            .spacing(SPACE_3)
            .cross_align(Alignment::Center)
            .child(logo(status, SETTINGS_UPDATE_ICON_LARGE))
            .child(
                VStack::new()
                    .cross_align(Alignment::Start)
                    .child(Text::new(tr!("update-details")).font(HEADLINE))
                    .child(small(summary)),
            );
        let installable = status.prepared.is_some() && status.step == Step::Idle;
        VStack::new()
            .spacing(SPACE_3)
            .child(header)
            .child(scrolling(
                known.len() + usize::from(!others.is_empty()) + 2,
                embedded(Form::new()).section(rows),
            ))
            .maybe_child(shown.then(|| {
                ScrollView::new()
                    .width(Size::fill())
                    .height(Size::px(LIST_GROUP.row_min_height * SHOWN_ROWS))
                    .child(
                        Text::new(list.join("\n"))
                            .font(MONO)
                            .text_selection(true)
                            .width(Size::fill()),
                    )
            }))
            .child(small(tr!("update-whole")))
            .child(match installable {
                true => SheetButtons::new(
                    tr!("cancel"),
                    move |_| open.set(false),
                    tr!("update-now"),
                    move |_| {
                        open.set(false);
                        order(Order::Install);
                    },
                )
                .into_element(),
                false => done_row(open).into_element(),
            })
    }
}

fn change_row(change: &Change) -> Row {
    let (title, drawn) = match change.name.as_str() {
        KERNEL => (tr!("update-kernel"), TUX),
        NVIDIA => (tr!("update-nvidia"), DRIVER),
        MESA => (tr!("update-mesa"), DRIVER),
        "systemd" => (tr!("update-systemd"), SYSTEMD),
        "glibc" => (tr!("update-glibc"), GNU),
        _ => ("Malaysia", MALAYSIA),
    };
    let detail = match (change.name.as_str(), versions(change)) {
        (KERNEL, Some(versions)) => Some(tr!("update-kernel-restart", versions = versions)),
        (DESKTOP, None) => Some(tr!("update-malaysia-changed").to_owned()),
        (_, versions) => versions,
    };
    let row = Row::new(title).icon(drawing(drawn, SETTINGS_UPDATE_ICON));
    let row = match detail {
        Some(detail) => row.detail(detail),
        None => row,
    };
    match size(change.bytes) {
        Some(size) => row.control(Text::new(size)),
        None => row,
    }
}

#[derive(PartialEq)]
struct Automatic {
    status: Status,
    open: State<bool>,
}

impl Component for Automatic {
    fn render(&self) -> impl IntoElement {
        let settings = use_watched(
            || vec![domain_path(SoftwareUpdate::DOMAIN)],
            SoftwareUpdate::load,
        );
        let wanted = settings.read().clone();
        let status = &self.status;
        let switch = |key: &'static str, label: &'static str, on: bool| StoredSwitch {
            domain: SoftwareUpdate::DOMAIN,
            key,
            label,
            on,
        };
        let mut section = Section::titled(tr!("update-automatically"));
        if status.source != Source::Unknown {
            section = section.row(Row::new(tr!("update-auto-check")).control(switch(
                "check",
                tr!("update-auto-check"),
                wanted.check,
            )));
        }
        if matches!(status.source, Source::Flake { .. }) {
            section = section.row(
                Row::new(tr!("update-auto-download"))
                    .detail(tr!("update-auto-download-detail"))
                    .control(switch(
                        "download",
                        tr!("update-auto-download"),
                        wanted.download,
                    )),
            );
        }
        let line = automatic_line(&status.source);
        let state = match status.installs_itself {
            true => tr!("on"),
            false => tr!("off"),
        };
        let explained = match (status.installs_itself, line.is_some()) {
            (true, _) => tr!("update-auto-on"),
            (false, true) => tr!("update-auto-off"),
            (false, false) => tr!("update-auto-unavailable"),
        };
        section = section.row(Row::value(tr!("update-auto-install"), state).detail(explained));
        if let Some(line) = line.filter(|_| !status.installs_itself) {
            section = section.row(copied_row(line));
        }
        if let Some(by_itself) = status.snaps_update_themselves {
            let (state, detail) = match by_itself {
                true => (tr!("on"), tr!("update-auto-snap-on")),
                false => (tr!("off"), tr!("update-auto-snap-held")),
            };
            section = section.row(
                Row::value(tr!("update-auto-snap"), state)
                    .detail(detail)
                    .icon(drawing(SNAPCRAFT, SETTINGS.form_row_icon)),
            );
        }
        done_sheet(Form::new().section(section), self.open)
    }
}

fn automatic_line(source: &Source) -> Option<String> {
    match source {
        Source::Flake {
            folder,
            configuration: Some(name),
            belongs_to_root: true,
        } => {
            let folder: &PathBuf = folder;
            Some(format!(
                "system.autoUpgrade = {{ enable = true; operation = \"boot\"; flake = \"{}#{name}\"; flags = [ \"--recreate-lock-file\" ]; }};",
                folder.display()
            ))
        }
        Source::Channel => {
            Some("system.autoUpgrade = { enable = true; operation = \"boot\"; };".to_owned())
        }
        _ => None,
    }
}
