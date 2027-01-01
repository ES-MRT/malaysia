use std::path::PathBuf;

use bk::app::use_watched;
use bk::date::CivilDate;
use bk::patterns::settings::PageLink;
use bk::prelude::*;
use bk::sidebar::SymbolTile;
use bk::styles::{StateValue, SymbolTileStyle, TableStyle};
use bk::views::feedback::{Alert, SheetButtons};
use bk::views::table::Table;
use config::{SoftwareUpdate, domain_path, local_time};
use ctappearance::byte_count;
use ctdesign::{LIST_GROUP, SETTINGS};
use design::{
    SETTINGS_UPDATE_ICON, SETTINGS_UPDATE_ICON_LARGE, SETTINGS_UPDATE_SIZE_WIDTH,
    SETTINGS_UPDATE_VERSION_WIDTH,
};
use people::spinner;
use services::apps::themed_icon;
use services::bus::{Feed, use_live};
use services::software_update::{
    Blocked, Change, Failure, Family, GLIBC, Generation, KERNEL, MESA, NVIDIA, Order, SYSTEMD,
    Source, Status, Step, Store, Update, Updates, cancel, follow, order,
};
use torin::prelude::Position;

use crate::apps::{app_row, named};
use crate::controls::{
    GREEN, StoredSwitch, ask_shell, copied_row, done_row, done_sheet, embedded, open_address,
    trailing, use_synced,
};
use crate::general::STORAGE;
use crate::localize::tr;

const SHOWN_ROWS: f32 = 7.0;
const PLAIN_TILE: &[u8] = include_bytes!("symbols/update-tile.svg");
const TUX: Icon = (PLAIN_TILE, Some(include_bytes!("symbols/tux.svg")));
const GNU: Icon = (PLAIN_TILE, Some(include_bytes!("symbols/gnu.svg")));
const SYSTEMD_LOGO: Icon = (PLAIN_TILE, Some(include_bytes!("symbols/systemd.svg")));
const FLATPAK: Icon = (PLAIN_TILE, Some(include_bytes!("symbols/flatpak.svg")));
const SNAPCRAFT: Icon = (PLAIN_TILE, Some(include_bytes!("symbols/snapcraft.svg")));
const DRIVER: Icon = (include_bytes!("symbols/update-driver.svg"), None);
const PACKAGES: Icon = (include_bytes!("symbols/update-packages.svg"), None);
const MALAYSIA: Icon = (
    include_bytes!("../../shell/src/shared/look/malaysia.svg"),
    None,
);

const DESKTOP: &str = "malaysia-compositor";
const DRIVERS: [(&str, &str); 4] = [
    (NVIDIA, "NVIDIA"),
    (MESA, "Mesa"),
    ("intel-media-driver", "Intel"),
    ("linux-firmware", "Firmware"),
];

type Icon = (&'static [u8], Option<&'static [u8]>);

fn drawing((tile, mark): Icon, size: f32) -> Element {
    let drawn = |bytes| Image::data(bytes).frame(size, size);
    rect()
        .width(Size::px(size))
        .height(Size::px(size))
        .child(drawn(tile))
        .maybe_child(mark.map(|mark| {
            rect()
                .position(Position::new_absolute().top(0.0).left(0.0))
                .layer(1)
                .child(drawn(mark))
        }))
        .into_element()
}

fn logo(status: &Status, size: f32) -> Element {
    match status.logo.as_deref().and_then(themed_icon) {
        Some(file) => Image::contents_of_file(file)
            .frame(size, size)
            .into_element(),
        None => drawing(TUX, size),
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
        Failure::NoSpace => tr!("update-no-space").to_owned(),
        Failure::Missing(package) => tr!("update-missing", package = package.to_owned()),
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
        let choosing_tonight = use_state(|| false);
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
        let mut form =
            embedded(Form::new()).section(main_section(&status, details, choosing_tonight));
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
            let downloads =
                wanted.check && wanted.download && matches!(status.source, Source::Flake { .. });
            let state = if status.installs_itself || downloads {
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
                        .spacing(SPACE_2)
                        .cross_align(Alignment::Start)
                        .child(small(tr!("update-previous-kept")))
                        .child(
                            Button::new(tr!("update-go-back"))
                                .on_press(move |_| previous.set(true))
                                .disabled(!idle || status.tonight),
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
                    choosing_tonight,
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
            .alert(choosing_tonight, || {
                Alert::new(
                    tr!("update-tonight-question"),
                    tr!("update-tonight-message"),
                )
                .confirm(tr!("update-tonight-confirm"), |_| order(Order::Tonight))
            })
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

pub(crate) fn waiting(status: &Status) -> bool {
    !status.newer.is_empty() || status.prepared.is_some()
}

fn could_not_check(status: &Status) -> bool {
    let checking = match status.failure {
        Some(Failure::Offline | Failure::Unanswered | Failure::Missing(_)) => true,
        Some(Failure::Told(_)) => matches!(status.source, Source::Packages(_)),
        _ => false,
    };
    checking && !waiting(status) && !status.needs_restart
}

fn unchecked_detail(status: &Status) -> String {
    let why = match &status.failure {
        Some(Failure::Offline) => tr!("update-check-connection").to_owned(),
        failure => failure.as_ref().map(told).unwrap_or_default(),
    };
    match status.checked {
        Some(checked) => format!(
            "{why} {}",
            tr!("update-last-check", date = date_of(checked))
        ),
        None => why,
    }
}

fn main_section(status: &Status, details: State<bool>, tonight: State<bool>) -> Section {
    let current = system(&status.name, &status.version);
    let icon = || logo(status, SETTINGS_UPDATE_ICON);
    let check = || ask(tr!("update-check"), Order::Check).disabled(status.step != Step::Idle);
    let section = Section::new();
    let row = |title: String| Row::new(title).icon(icon());
    let link = PageLink::current();
    let no_space = status.failure == Some(Failure::NoSpace);
    let unchecked = could_not_check(status);
    let again = match (&status.source, &status.prepared) {
        (Source::Flake { .. }, None) => Order::Prepare,
        _ => Order::Install,
    };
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
                .child(rect().width(Size::fill()).child(bar))
        }
        (Step::Installing, _) => section
            .row(row(current).detail(tr!("update-installing")))
            .child(
                rect()
                    .width(Size::fill())
                    .child(ProgressView::indeterminate(tr!("update-installing"))),
            ),
        (_, Source::Unknown) => section.row(
            row(current)
                .detail(tr!("update-no-configuration"))
                .control(check()),
        ),
        _ if no_space => section.row(
            row(tr!("update-no-space").to_owned())
                .detail(tr!("update-no-space-detail"))
                .control(trailing(vec![
                    Button::new(tr!("update-storage"))
                        .on_press(move |_| {
                            if let Some(link) = link {
                                link.open(STORAGE);
                            }
                        })
                        .into_element(),
                    ask(tr!("update-retry"), again).into_element(),
                ])),
        ),
        _ if unchecked => section.row(
            row(tr!("update-unchecked").to_owned())
                .detail(unchecked_detail(status))
                .control(ask(tr!("update-retry"), Order::Check)),
        ),
        _ if waiting(status) => available(section, status, details, tonight),
        _ if status.needs_restart => {
            let mut controls = vec![
                Button::new(tr!("update-restart"))
                    .on_press(|_| ask_shell(&["power", "restart"]))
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
    let scheduled = match status.tonight {
        true => Some(tr!("update-tonight-set")),
        false => status
            .outdated_night
            .then(|| tr!("update-tonight-outdated")),
    };
    let section = match scheduled {
        Some(detail) => section.row(Row::new(tr!("update-tonight")).detail(detail).control(
            ask(tr!("update-cancel"), Order::NotTonight).disabled(status.step != Step::Idle),
        )),
        None => section,
    };
    let failures = [
        status
            .failed_night
            .as_ref()
            .map(|why| format!("{}\n{why}", tr!("update-tonight-failed"))),
        status
            .failure
            .as_ref()
            .filter(|_| !no_space && !unchecked)
            .map(told),
    ];
    let section = failures
        .into_iter()
        .flatten()
        .fold(section, |section, failure| {
            section.child(
                Text::new(failure)
                    .font(SUBHEADLINE)
                    .foreground_style(ShapeStyle::System(SystemColor::Red))
                    .text_selection(true)
                    .width(Size::fill()),
            )
        });
    match status.unknown.is_empty() {
        true => section,
        false => section.footer(tr!(
            "update-unknown",
            names = input_names(&status.unknown, status)
        )),
    }
}

fn drivers(status: &Status) -> Vec<(&'static str, &Change)> {
    DRIVERS
        .iter()
        .filter_map(|(name, label)| Some((*label, change(status, name)?)))
        .collect()
}

fn change<'a>(status: &'a Status, name: &str) -> Option<&'a Change> {
    status.changes.iter().find(|change| change.name == name)
}

fn restart_asked(status: &Status) -> Option<&'static str> {
    match status.source {
        Source::Packages(Family::Fedora) => Some(tr!("update-installs-restarting")),
        Source::Packages(family) if !family.asks_restart(&status.changes) => None,
        _ => Some(tr!("update-asks-restart")),
    }
}

fn brings(status: &Status) -> String {
    let newer = |change: &Change| {
        let after = change.after.clone();
        after.filter(|version| !version.is_empty())
    };
    let kernel = change(status, KERNEL).and_then(newer);
    let no_drivers = drivers(status)
        .iter()
        .all(|(_, driver)| newer(driver).is_none());
    let brings = match (kernel, no_drivers) {
        (Some(kernel), false) => Some(tr!("update-brings-both", version = first(&kernel))),
        (Some(kernel), true) => Some(tr!("update-brings-kernel", version = first(&kernel))),
        (None, false) => Some(tr!("update-brings-drivers").to_owned()),
        (None, true) => None,
    };
    let told: Vec<String> = brings
        .into_iter()
        .chain(restart_asked(status).map(str::to_owned))
        .collect();
    told.join(" ")
}

fn available(
    section: Section,
    status: &Status,
    details: State<bool>,
    mut choosing_tonight: State<bool>,
) -> Section {
    let packages = matches!(status.source, Source::Packages(_));
    let known = packages || status.prepared.is_some();
    let idle = status.step == Step::Idle;
    let title = match &status.prepared {
        Some(version) => system(&status.name, version),
        None if packages => system(&status.name, &status.version),
        None => tr!("update-newer", names = input_names(&status.newer, status)),
    };
    let bytes = status.changes.iter().map(|change| change.bytes).sum();
    let count = packages.then(|| tr!("update-packages", count = status.changes.len()));
    let detail: Vec<String> = published(status)
        .into_iter()
        .chain(count)
        .chain(size(bytes).filter(|_| known))
        .collect();
    let mut controls = Vec::new();
    let flake = matches!(status.source, Source::Flake { .. });
    if !known && flake {
        controls.push(
            ask(tr!("update-download"), Order::Prepare)
                .disabled(!idle)
                .into_element(),
        );
    }
    if !status.tonight {
        controls.push(
            ask(tr!("update-now"), Order::Install)
                .disabled(!idle)
                .into_element(),
        );
    }
    if known {
        controls.push(info(tr!("update-more"), details));
    }
    let section = section.row(
        Row::new(title)
            .icon(logo(status, SETTINGS_UPDATE_ICON))
            .detail(detail.join(" — "))
            .control(trailing(controls)),
    );
    let brings = brings(status);
    let section = match known && !brings.is_empty() {
        true => section.child(small(brings)),
        false => section,
    };
    match flake && known && !status.tonight && !status.outdated_night {
        true => section.row(
            Row::new(tr!("update-tonight"))
                .detail(tr!("update-tonight-detail"))
                .control(
                    Button::new(tr!("update-tonight-choose"))
                        .on_press(move |_| choosing_tonight.set(true))
                        .disabled(!idle),
                ),
        ),
        false => section,
    }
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
                    .with_value(tr!(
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
    choosing_tonight: State<bool>,
}

impl Component for Details {
    fn render(&self) -> impl IntoElement {
        let (status, open) = (&self.status, self.open);
        let mut listing = use_state(|| false);
        let drivers = drivers(status);
        let parts = [KERNEL, SYSTEMD, GLIBC, DESKTOP];
        let others: Vec<&Change> = status
            .changes
            .iter()
            .filter(|change| {
                let driver = drivers.iter().any(|(_, driver)| driver.name == change.name);
                !driver && !parts.contains(&change.name.as_str())
            })
            .collect();
        let row = |name| change(status, name).map(change_row);
        let known: Vec<Row> = [
            row(KERNEL),
            drivers_row(&drivers),
            row(SYSTEMD),
            row(GLIBC),
            row(DESKTOP),
        ]
        .into_iter()
        .flatten()
        .collect();
        let count = known.len() + usize::from(!others.is_empty());
        let rows = known.into_iter().fold(Section::new(), Section::row);
        let rows = match others.is_empty() {
            true => rows,
            false => rows.row(
                Row::new(tr!("update-others", count = others.len()))
                    .detail(tr!("update-others-detail"))
                    .icon(drawing(PACKAGES, SETTINGS_UPDATE_ICON))
                    .control(Button::new(tr!("update-list")).on_press(move |_| listing.set(true))),
            ),
        };
        if *listing.read() {
            return Packages {
                status: status.clone(),
                packages: others.into_iter().cloned().collect(),
                listing,
                open,
                choosing_tonight: self.choosing_tonight,
            }
            .into_element();
        }
        let version = status.prepared.as_deref().unwrap_or(&status.version);
        let system = system(&status.name, version);
        let summary = match restart_asked(status) {
            Some(restart) => format!("{system} — {}", restart.trim_end_matches('.')),
            None => system,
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
        let news = status.home.clone().map(|home| {
            let title = match status.source {
                Source::Packages(Family::Arch) => tr!("update-news-arch").to_owned(),
                _ => tr!("update-news", name = status.name.clone()),
            };
            Button::new(title)
                .style(ButtonStyle::link)
                .on_press(move |_| open_address(home.clone()))
        });
        VStack::new()
            .spacing(SPACE_3)
            .cross_align(Alignment::Start)
            .child(header)
            .child(scrolling(count + 2, embedded(Form::new()).section(rows)))
            .child(small(whole(&status.source)))
            .maybe_child(news)
            .child(match installable(status) {
                true => install_buttons(open, open).into_element(),
                false => done_row(open).into_element(),
            })
            .into_element()
    }
}

fn installable(status: &Status) -> bool {
    waiting(status) && !status.tonight && status.step == Step::Idle
}

fn install_buttons(mut shown: State<bool>, mut open: State<bool>) -> SheetButtons {
    SheetButtons::new(
        tr!("cancel"),
        move |_| shown.set(false),
        tr!("update-now"),
        move |_| {
            open.set(false);
            order(Order::Install);
        },
    )
}

#[derive(PartialEq)]
struct Packages {
    status: Status,
    packages: Vec<Change>,
    listing: State<bool>,
    open: State<bool>,
    choosing_tonight: State<bool>,
}

impl Component for Packages {
    fn render(&self) -> impl IntoElement {
        let (listing, mut open, mut choosing_tonight) =
            (self.listing, self.open, self.choosing_tonight);
        let selection = use_state(|| vec![0]);
        let chosen = selection.read().first().copied().unwrap_or_default();
        let rows = self
            .packages
            .iter()
            .map(|package| {
                let sign = if package.bytes < 0 { "−" } else { "+" };
                let size = byte_count(package.bytes.unsigned_abs());
                vec![
                    package.name.clone(),
                    package
                        .after
                        .as_deref()
                        .map_or(tr!("update-removed"), first)
                        .to_owned(),
                    match package.bytes {
                        0 => String::new(),
                        _ => format!("{sign}{size}"),
                    },
                ]
            })
            .collect();
        let table = Table::new(tr!("update-list"), ["", "", ""])
            .rows(rows)
            .column_width(1, SETTINGS_UPDATE_VERSION_WIDTH)
            .column_width(2, SETTINGS_UPDATE_SIZE_WIDTH)
            .selection(selection)
            .prefers_default_focus(true)
            .style(|style| TableStyle {
                header_height: 0.0,
                row_inset: 0.0,
                background: StateValue::new(ShapeStyle::Clear),
                ..style
            });
        let detail = self.packages.get(chosen).map(|package| {
            let detail: Vec<String> = versions(package)
                .into_iter()
                .chain(size(package.bytes))
                .collect();
            embedded(Form::new()).section(
                Section::new().row(Row::new(package.name.clone()).detail(detail.join(" — "))),
            )
        });
        VStack::new()
            .spacing(SPACE_3)
            .cross_align(Alignment::Start)
            .child(Text::new(tr!("update-others", count = self.packages.len())).font(HEADLINE))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(LIST_GROUP.row_min_height * SHOWN_ROWS))
                    .child(table),
            )
            .maybe_child(detail)
            .child(Divider::new())
            .child(match installable(&self.status) {
                true => {
                    let buttons = install_buttons(listing, open);
                    match self.status.source {
                        Source::Flake { .. } if !self.status.outdated_night => buttons
                            .leading(Button::new(tr!("update-tonight")).on_press(move |_| {
                                open.set(false);
                                choosing_tonight.set(true);
                            }))
                            .into_element(),
                        _ => buttons.into_element(),
                    }
                }
                false => done_row(listing).into_element(),
            })
    }
}

fn whole(source: &Source) -> &'static str {
    match source {
        Source::Packages(Family::Fedora) => tr!("update-whole-fedora"),
        Source::Packages(Family::Debian) => tr!("update-whole-debian"),
        Source::Packages(Family::Arch) => tr!("update-whole-arch"),
        _ => tr!("update-whole"),
    }
}

fn drivers_row(drivers: &[(&str, &Change)]) -> Option<Row> {
    let detail: Vec<String> = drivers
        .iter()
        .map(|(label, change)| match versions(change) {
            Some(versions) => format!("{label} {versions}"),
            None => (*label).to_owned(),
        })
        .collect();
    let row = Row::new(tr!("update-drivers"))
        .icon(drawing(DRIVER, SETTINGS_UPDATE_ICON))
        .detail(detail.join(", "));
    let bytes = drivers.iter().map(|(_, change)| change.bytes).sum();
    (!drivers.is_empty()).then(|| match size(bytes) {
        Some(size) => row.control(Text::new(size)),
        None => row,
    })
}

fn change_row(change: &Change) -> Row {
    let (title, drawn) = match change.name.as_str() {
        KERNEL => (tr!("update-kernel"), TUX),
        SYSTEMD => (tr!("update-systemd"), SYSTEMD_LOGO),
        GLIBC => (tr!("update-glibc"), GNU),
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
        let mut revealing = use_state(|| false);
        let status = &self.status;
        let by_themselves = status.snaps_update_themselves;
        let snaps = use_synced(by_themselves == Some(true), |wanted| {
            order(Order::SnapsUpdateThemselves(wanted));
            Ok(())
        });
        let switch = |key: &'static str, label: &'static str, on: bool| StoredSwitch {
            domain: SoftwareUpdate::DOMAIN,
            key,
            label,
            on,
        };
        let mut form = Form::new();
        let mut apps = Vec::new();
        if status.flatpaks.is_some() {
            apps.push(
                Row::new(tr!("update-auto-flatpak"))
                    .detail(tr!("update-auto-flatpak-detail"))
                    .control(switch(
                        "flatpaks",
                        tr!("update-auto-flatpak"),
                        wanted.flatpaks,
                    )),
            );
        }
        if let Some(by_themselves) = by_themselves {
            let detail = match by_themselves {
                true => tr!("update-auto-snap-on"),
                false => tr!("update-auto-snap-held"),
            };
            apps.push(
                Row::new(tr!("update-auto-snap"))
                    .detail(detail)
                    .control(Switch::new(tr!("update-auto-snap"), snaps).size(ControlSize::Mini)),
            );
        }
        if status.source != Source::Unknown {
            let mut own = Section::titled(tr!("update-automatically")).row(
                Row::new(tr!("update-auto-check")).control(switch(
                    "check",
                    tr!("update-auto-check"),
                    wanted.check,
                )),
            );
            if matches!(status.source, Source::Flake { .. }) {
                own = own.row(Row::new(tr!("update-auto-download")).control(switch(
                    "download",
                    tr!("update-auto-download"),
                    wanted.download,
                )));
            }
            form = form.section(own);
        }
        if !apps.is_empty() {
            let titled = Section::titled(tr!("update-auto-apps"));
            form = form.section(apps.into_iter().fold(titled, Section::row));
        }
        let state = |on: bool| match on {
            true => tr!("on"),
            false => tr!("off"),
        };
        let mut outside = Vec::new();
        if !matches!(status.source, Source::Packages(_)) {
            let line = automatic_line(&status.source).filter(|_| !status.installs_itself);
            let revealed = *revealing.read();
            let mut controls = vec![
                Text::new(state(status.installs_itself))
                    .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
                    .into_element(),
            ];
            if line.is_some() && !revealed {
                controls.push(
                    Button::new(tr!("update-auto-how"))
                        .on_press(move |_| revealing.set(true))
                        .into_element(),
                );
            }
            outside.push(
                Row::new(tr!("update-auto-install"))
                    .detail(tr!("update-auto-install-detail"))
                    .control(trailing(controls)),
            );
            outside.extend(line.filter(|_| revealed).map(copied_row));
        }
        if !outside.is_empty() {
            let titled = Section::titled(tr!("update-outside"));
            form = form.section(outside.into_iter().fold(titled, Section::row));
        }
        done_sheet(form, self.open)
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
