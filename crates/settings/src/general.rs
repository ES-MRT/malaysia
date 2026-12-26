use bk::app::use_watched;
use bk::date::{CivilDate, CivilDateTime};
use bk::date_picker::{DateElements, DatePicker};
use bk::patterns::language::LanguagePicker;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::sidebar::SymbolTile;
use bk::views::feedback::SheetButtons;
use config::{MenuBar, domain_path, local_minute, local_time, offers};
use ctappearance::byte_count;
use design::{
    ABOUT_DRAWING_HEIGHT, ABOUT_DRAWING_WIDTH, SETTINGS_HERO_GLYPH, SETTINGS_HERO_TILE,
    SETTINGS_HERO_TILE_RADIUS,
};
use services::bus::{run, run_while_shown, system};
use services::computer;
use services::gpu;
use services::hostname::{computer_name, set_computer_name};
use services::locale::{self, Region};
use services::login_items::{login_items, open_at_login};
use services::timedate::{self, Clock};
use services::volumes::{Volume, volumes};

use crate::apps::{ListedApp, app_row, installed_except};
use crate::controls::{
    BLUE, GRAY, LiveSwitch, StoredSwitch, date_label, embedded, not_changed, pane_form, saved,
    time_label, trailing, unavailable,
};
use crate::displays::display_name;
use crate::localize::tr;
use crate::picker::Picker;
use crate::software_update::SoftwareUpdates;
use crate::storage::{self, volume_name};

pub const ABOUT: &str = "general-about";
pub const SOFTWARE_UPDATE: &str = "software-update";
pub const STORAGE: &str = "general-storage";
const DATE_TIME: &str = "general-date-time";
const LANGUAGE: &str = "general-language";
const LOGIN_ITEMS: &str = "general-login-items";

pub fn pane() -> Pane {
    let link = |title: &'static str, id: &'static str, glyph: Symbol| {
        Row::page(title, id).symbol(glyph, GRAY)
    };
    let form = Form::new()
        .section(Section::new().illustration(Hero))
        .section(
            Section::new()
                .row(link(tr!("about"), ABOUT, Symbol::InfoCircle))
                .row(link(
                    tr!("software-update"),
                    SOFTWARE_UPDATE,
                    Symbol::ArrowClockwise,
                ))
                .row(link(tr!("storage"), STORAGE, Symbol::InternalDrive)),
        )
        .section(
            Section::new()
                .row(link(tr!("date-time"), DATE_TIME, Symbol::Calendar))
                .row(link(tr!("language-region"), LANGUAGE, Symbol::Globe))
                .row(link(tr!("login-items"), LOGIN_ITEMS, Symbol::ListBullet)),
        );
    let page = |id: &'static str, title: &'static str, glyph: Symbol, form: Form| {
        Pane::new(id, title, glyph, GRAY, form)
    };
    Pane::new("general", tr!("general"), Symbol::Gear, GRAY, form)
        .page(
            page(ABOUT, tr!("about"), Symbol::InfoCircle, pane_form(About))
                .topic(tr!("computer-name"))
                .topic(tr!("serial-number")),
        )
        .page(
            page(
                SOFTWARE_UPDATE,
                tr!("software-update"),
                Symbol::ArrowClockwise,
                pane_form(SoftwareUpdates),
            )
            .topic(tr!("update-automatic"))
            .topic(tr!("update-go-back")),
        )
        .page(page(
            STORAGE,
            tr!("storage"),
            Symbol::InternalDrive,
            pane_form(storage::Storage),
        ))
        .page(
            page(
                DATE_TIME,
                tr!("date-time"),
                Symbol::Calendar,
                pane_form(DateTime),
            )
            .topic(tr!("time-zone"))
            .topic(tr!("time-24-hour")),
        )
        .page(
            page(
                LANGUAGE,
                tr!("language-region"),
                Symbol::Globe,
                pane_form(LanguageRegion),
            )
            .topic(tr!("preferred-language"))
            .topic(tr!("region")),
        )
        .page(page(
            LOGIN_ITEMS,
            tr!("login-items"),
            Symbol::ListBullet,
            pane_form(LoginItems),
        ))
}

#[derive(PartialEq)]
struct Hero;

impl Component for Hero {
    fn render(&self) -> impl IntoElement {
        VStack::new()
            .width(Size::fill())
            .padding(SPACE_4)
            .spacing(SPACE_2)
            .cross_align(Alignment::Center)
            .child(
                SymbolTile::new(Symbol::Gear, GRAY).style(|style| SymbolTileStyle {
                    size: SETTINGS_HERO_TILE,
                    symbol_size: SETTINGS_HERO_GLYPH,
                    shape: Shape::RoundedRectangle {
                        radius: SETTINGS_HERO_TILE_RADIUS,
                        style: CornerStyle::Continuous,
                    },
                    ..style
                }),
            )
            .child(Text::new(tr!("general")).font(Font {
                weight: HEADLINE.weight,
                ..TITLE
            }))
            .child(
                Text::new(tr!("general-description"))
                    .font(SUBHEADLINE)
                    .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
                    .text_align(TextAlign::Center)
                    .width(Size::fill()),
            )
    }
}

fn message(text: Option<String>) -> Section {
    match text {
        Some(text) => Section::new().footer(text),
        None => Section::new(),
    }
}

#[derive(Clone, Default, PartialEq)]
struct Facts {
    name: Option<String>,
    model: Option<String>,
    processor: Option<String>,
    memory: Option<u32>,
    serial: Option<String>,
    system: Option<(String, String)>,
    volumes: Vec<Volume>,
    graphics: String,
    kernel: Option<String>,
    started: Option<i64>,
}

impl Facts {
    fn read() -> Facts {
        Facts {
            name: system().and_then(|bus| computer_name(&bus)).ok(),
            model: computer::model(),
            processor: computer::processor(),
            memory: computer::memory_gigabytes(),
            serial: computer::serial_number(),
            system: computer::system(),
            volumes: volumes(),
            graphics: graphics_names(),
            kernel: computer::kernel(),
            started: computer::started_at(),
        }
    }
}

fn graphics_names() -> String {
    let names: Vec<String> = gpu::cards()
        .into_iter()
        .filter_map(|card| card.name)
        .collect();
    names.join(" + ")
}

fn started_label(seconds: i64) -> String {
    let local = local_time(seconds);
    let date = CivilDate {
        year: local.tm_year + 1900,
        month: local.tm_mon as u32 + 1,
        day: local.tm_mday as u32,
    };
    let time = time_label((local.tm_hour * 60 + local.tm_min) as u16);
    match date == CivilDate::today() {
        true => tr!("today-at", time = time),
        false => format!("{}, {time}", date_label(date)),
    }
}

#[derive(PartialEq)]
struct About;

impl Component for About {
    fn render(&self) -> impl IntoElement {
        let mut facts = use_state(Facts::default);
        let mut name = use_state(String::new);
        let mut failure = use_state(|| None::<String>);
        use_hook(move || {
            run_while_shown(Facts::read, move |read| {
                name.set(read.name.clone().unwrap_or_default());
                facts.set(read);
            })
        });
        let facts = facts.read().clone();
        let rename = move |wanted: String| {
            let wanted = wanted.trim().to_owned();
            if wanted.is_empty() {
                return;
            }
            run(
                move |bus| {
                    let set = set_computer_name(bus, &wanted);
                    Ok((set, computer_name(bus)?))
                },
                move |changed| match changed {
                    _ if name.try_peek().is_none() => {}
                    Ok((set, current)) => {
                        name.set(current);
                        failure.set(set.err().map(|error| not_changed(&error)));
                    }
                    Err(error) => failure.set(Some(not_changed(&error))),
                },
            );
        };
        let unknown = || tr!("unknown").to_owned();
        let picture = VStack::new()
            .width(Size::fill())
            .padding(SPACE_4)
            .spacing(SPACE_2)
            .cross_align(Alignment::Center)
            .child(
                Image::data(computer::drawing()).frame(ABOUT_DRAWING_WIDTH, ABOUT_DRAWING_HEIGHT),
            )
            .maybe_child(facts.model.clone().map(|model| {
                Text::new(model).font(Font {
                    weight: HEADLINE.weight,
                    ..TITLE_3
                })
            }));
        let mut hardware = message(failure.read().clone()).illustration(picture);
        if facts.name.is_some() {
            hardware = hardware.row(
                Row::new(tr!("computer-name"))
                    .control(TextField::new(name, tr!("computer-name")).on_submit(rename)),
            );
        }
        hardware = hardware.row(Row::value(
            tr!("chip"),
            facts.processor.clone().unwrap_or_else(unknown),
        ));
        if !facts.graphics.is_empty() {
            hardware = hardware.row(Row::value(tr!("graphics-card"), facts.graphics.clone()));
        }
        hardware = hardware.row(Row::value(
            tr!("memory"),
            facts
                .memory
                .map_or_else(unknown, |size| tr!("gigabytes", size = size)),
        ));
        if let Some(serial) = &facts.serial {
            hardware = hardware.row(Row::value(tr!("serial-number"), serial.clone()));
        }
        let mut software = Section::titled(tr!("operating-system"));
        if let Some((name, version)) = &facts.system {
            software = software.row(Row::value(name.clone(), version.clone()));
        }
        if let Some(kernel) = &facts.kernel {
            software = software.row(Row::value(tr!("linux-kernel"), kernel.clone()));
        }
        software = software.row(Row::value(tr!("malaysia"), env!("CARGO_PKG_VERSION")));
        if let Some(started) = facts.started {
            software = software.row(Row::value(tr!("last-startup"), started_label(started)));
        }
        let displays = offers();
        let mut form = Form::new().section(hardware).section(software);
        if !displays.is_empty() {
            form = form.section(displays.iter().fold(
                Section::titled(tr!("displays")),
                |section, (connector, offer)| {
                    section.row(
                        Row::page(display_name(&displays, connector), "displays")
                            .detail(format!("{} × {}", offer.width, offer.height))
                            .symbol(Symbol::Display, BLUE),
                    )
                },
            ));
        }
        if !facts.volumes.is_empty() {
            form = form.section(facts.volumes.iter().fold(
                Section::titled(tr!("storage")),
                |section, volume| {
                    section.row(
                        Row::page(volume_name(volume), STORAGE)
                            .detail(tr!(
                                "storage-available",
                                available = byte_count(volume.available),
                                size = byte_count(volume.size)
                            ))
                            .symbol(Symbol::InternalDrive, GRAY),
                    )
                },
            ));
        }
        embedded(form)
    }
}

#[derive(PartialEq)]
struct DateTime;

impl Component for DateTime {
    fn render(&self) -> impl IntoElement {
        let mut clock = use_state(|| None::<Result<Clock, ()>>);
        let mut zones = use_state(Vec::<String>::new);
        let mut failure = use_state(|| None::<String>);
        let mut attempts = use_state(|| 0u32);
        let mut choosing_zone = use_state(|| false);
        let mut setting = use_state(|| false);
        let menu_bar = use_watched(|| vec![domain_path("menubar")], MenuBar::load);
        use_hook(move || {
            run_while_shown(
                || system().and_then(|bus| timedate::clock(&bus)),
                move |read| clock.set(Some(read.map_err(drop))),
            );
            run_while_shown(|| timedate::zones().0, move |read| zones.set(read));
        });
        let apply = move |change: fn(&mut Clock, &str, bool), zone: String, on: bool| {
            move |result: zbus::Result<()>| {
                if attempts.try_peek().is_none() {
                    return;
                }
                *attempts.write() += 1;
                match result {
                    Ok(()) => {
                        failure.set(None);
                        if let Some(Ok(clock)) = &mut *clock.write() {
                            change(clock, &zone, on);
                        }
                    }
                    Err(error) => failure.set(Some(not_changed(&error))),
                }
            }
        };
        let mut zone_wanted = use_state(|| None::<String>);
        use_side_effect(move || {
            let Some(zone) = zone_wanted.read().clone() else {
                return;
            };
            let done = apply(
                |clock, zone, _| clock.zone = zone.to_owned(),
                zone.clone(),
                false,
            );
            run(move |bus| timedate::set_zone(bus, &zone), done);
        });
        let mut time_wanted = use_state(|| None::<[i32; 5]>);
        use_side_effect(move || {
            let Some(time) = *time_wanted.read() else {
                return;
            };
            run(
                move |bus| timedate::set_local_time(bus, time),
                apply(|_, _, _| {}, String::new(), false),
            );
        });
        let hours = Section::new().row(Row::new(tr!("time-24-hour")).control(StoredSwitch {
            domain: "menubar",
            key: "clock-24-hour",
            label: tr!("time-24-hour"),
            on: menu_bar.read().clock_24_hour,
        }));
        let current = match clock.read().clone() {
            None => return rect().into_element(),
            Some(Err(())) => {
                return VStack::new()
                    .width(Size::fill())
                    .child(unavailable(tr!("date-time-unavailable")))
                    .child(embedded(Form::new().section(hours)))
                    .into_element();
            }
            Some(Ok(clock)) => clock,
        };
        let mut time = message(failure.read().clone());
        if current.can_be_automatic {
            time = time.row(Row::new(tr!("set-time-automatically")).control(
                rect().key(*attempts.read()).child(LiveSwitch {
                    label: tr!("set-time-automatically").into(),
                    size: ControlSize::Mini,
                    on: current.automatic,
                    toggle: Callback::new(move |(on, _): (bool, State<bool>)| {
                        run(
                            move |bus| timedate::set_automatic(bus, on),
                            apply(|clock, _, on| clock.automatic = on, String::new(), on),
                        )
                    }),
                }),
            ));
        }
        if !current.automatic {
            time =
                time.row(Row::new(tr!("date-and-time")).control(
                    Button::new(tr!("set-date-time")).on_press(move |_| setting.set(true)),
                ));
        }
        let zone = Section::new().row(Row::new(tr!("time-zone")).control(trailing(vec![
            Text::new(current.zone.replace('_', " "))
                .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
                .into_element(),
            Button::new(tr!("change"))
                .disabled(zones.read().is_empty())
                .on_press(move |_| choosing_zone.set(true))
                .into_element(),
        ])));
        let chosen_zone = current.zone.clone();
        rect()
            .width(Size::fill())
            .child(embedded(
                Form::new().section(time).section(hours).section(zone),
            ))
            .sheet(choosing_zone, move || {
                let zones = zones.read().clone();
                Picker {
                    title: tr!("time-zone"),
                    choices: zones.iter().map(|zone| zone.replace('_', " ")).collect(),
                    chosen: zones.iter().position(|zone| *zone == chosen_zone),
                    open: choosing_zone,
                    on_pick: Callback::new(move |index: usize| {
                        zone_wanted.set(Some(zones[index].clone()))
                    }),
                }
                .into_element()
            })
            .sheet(setting, move || {
                TimeSheet {
                    open: setting,
                    on_set: Callback::new(move |time: [i32; 5]| time_wanted.set(Some(time))),
                }
                .into_element()
            })
            .into_element()
    }
}

#[derive(PartialEq)]
struct TimeSheet {
    open: State<bool>,
    on_set: Callback<[i32; 5], ()>,
}

impl Component for TimeSheet {
    fn render(&self) -> impl IntoElement {
        let time = use_state(|| {
            let minute = u32::from(local_minute().0);
            CivilDateTime::new(CivilDate::today(), minute / 60, minute % 60)
        });
        let mut open = self.open;
        let on_set = self.on_set.clone();
        VStack::new()
            .spacing(SPACE_3)
            .cross_align(Alignment::Start)
            .child(Text::new(tr!("date-and-time")).font(HEADLINE))
            .child(
                DatePicker::new(tr!("date-and-time"), time)
                    .elements(DateElements::DateAndTime)
                    .twelve_hour(!MenuBar::load().clock_24_hour),
            )
            .child(SheetButtons::new(
                tr!("cancel"),
                move |_| open.set(false),
                tr!("set"),
                move |_| {
                    let CivilDateTime { date, hour, minute } = *time.peek();
                    on_set.call([
                        date.year,
                        date.month as i32,
                        date.day as i32,
                        hour as i32,
                        minute as i32,
                    ]);
                    open.set(false);
                },
            ))
    }
}

#[derive(PartialEq)]
struct LanguageRegion;

impl Component for LanguageRegion {
    fn render(&self) -> impl IntoElement {
        let mut regions = use_state(Vec::<Region>::new);
        let mut current = use_state(|| None::<usize>);
        let mut failure = use_state(|| None::<String>);
        let mut choosing = use_state(|| false);
        use_hook(move || {
            run_while_shown(
                || -> zbus::Result<_> {
                    let regions = locale::regions();
                    let current = locale::current_region(&system()?, &regions)?;
                    Ok((regions, current))
                },
                move |read| {
                    if let Ok((read, chosen)) = read {
                        regions.set(read);
                        current.set(chosen);
                    }
                },
            )
        });
        let mut wanted = use_state(|| None::<usize>);
        use_side_effect(move || {
            let Some(index) = *wanted.read() else {
                return;
            };
            let locale = regions.peek()[index].locale.clone();
            run_while_shown(
                move || system().and_then(|bus| locale::set_region(&bus, &locale)),
                move |result| match result {
                    Ok(()) => {
                        failure.set(None);
                        current.set(Some(index));
                    }
                    Err(error) => failure.set(Some(not_changed(&error))),
                },
            );
        });
        let language = Section::new()
            .row(Row::new(tr!("preferred-language")).control(LanguagePicker::system()));
        let mut form = Form::new().section(language);
        if !regions.read().is_empty() {
            let name = current
                .read()
                .and_then(|index| Some(regions.read().get(index)?.name.clone()))
                .unwrap_or_else(|| tr!("none").to_owned());
            let footer = failure
                .read()
                .clone()
                .unwrap_or_else(|| tr!("region-footer").to_owned());
            form = form.section(
                Section::new()
                    .row(Row::new(tr!("region")).control(trailing(vec![
                        Text::new(name)
                            .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
                            .into_element(),
                        Button::new(tr!("change"))
                            .on_press(move |_| choosing.set(true))
                            .into_element(),
                    ])))
                    .footer(footer),
            );
        }
        rect()
            .width(Size::fill())
            .child(embedded(form))
            .sheet(choosing, move || {
                Picker {
                    title: tr!("region"),
                    choices: regions
                        .read()
                        .iter()
                        .map(|region| region.name.clone())
                        .collect(),
                    chosen: *current.read(),
                    open: choosing,
                    on_pick: Callback::new(move |index: usize| wanted.set(Some(index))),
                }
                .into_element()
            })
    }
}

fn opened_at_login() -> Vec<ListedApp> {
    login_items()
        .inspect_err(|error| eprintln!("the login items were not read: {error}"))
        .unwrap_or_default()
        .into_iter()
        .map(ListedApp::from)
        .collect()
}

#[derive(PartialEq)]
struct LoginItems;

impl Component for LoginItems {
    fn render(&self) -> impl IntoElement {
        let mut items = use_state(opened_at_login);
        let mut adding = use_state(|| false);
        let mut change = move |app: &ListedApp, open: bool| {
            let _ = saved("login items", open_at_login(&app.id, &app.file, open));
            items.set(opened_at_login());
        };
        let listed = items.read().clone();
        let section = match listed.is_empty() {
            true => Section::titled(tr!("open-at-login")).row(Row::new(tr!("no-login-items"))),
            false => listed
                .iter()
                .fold(Section::titled(tr!("open-at-login")), |section, app| {
                    let removed = app.clone();
                    section.row(app_row(app).control(
                        Button::new(tr!("remove")).on_press(move |_| change(&removed, false)),
                    ))
                }),
        };
        rect()
            .width(Size::fill())
            .child(embedded(
                Form::new()
                    .section(section.footer(tr!("login-items-footer")))
                    .section(
                        Section::new().row(Row::button(tr!("add-app"), move |_| adding.set(true))),
                    ),
            ))
            .sheet(adding, move || {
                let left_out: Vec<String> = items.read().iter().map(|app| app.id.clone()).collect();
                AppPicker {
                    left_out,
                    open: adding,
                    on_pick: Callback::new(move |app: ListedApp| change(&app, true)),
                }
                .into_element()
            })
    }
}

#[derive(PartialEq)]
pub struct AppPicker {
    pub left_out: Vec<String>,
    pub open: State<bool>,
    pub on_pick: Callback<ListedApp, ()>,
}

impl Component for AppPicker {
    fn render(&self) -> impl IntoElement {
        let apps = use_hook(|| installed_except(&self.left_out));
        let on_pick = self.on_pick.clone();
        Picker {
            title: tr!("choose-app"),
            choices: apps.iter().map(|app| app.name.clone()).collect(),
            chosen: None,
            open: self.open,
            on_pick: Callback::new(move |index: usize| {
                on_pick.call(ListedApp::from(apps[index].clone()))
            }),
        }
    }
}
