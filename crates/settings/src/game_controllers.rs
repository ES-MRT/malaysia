use bk::app::use_watched;
use bk::buttons::MenuButton;
use bk::menu::MenuItem;
use bk::patterns::settings::{PageLink, Pane};
use bk::prelude::*;
use config::{
    DEFAULT_PROFILE, GameControllers, HomeOpens, ShareAction, domain_path, store_controllers,
    unset_controllers,
};
use gamepads::Kind;
use services::gamepads::{Battery, Controller, battery};

use crate::apps::{app_row, installed_except, named};
use crate::controller_look::{kinds_board, listed_icon, no_controllers};
use crate::controller_page::{AddApp, ControllerPage, changes_summary, display_name, new_profile};
use crate::controls::{GRAY, ORANGE, choice_popup, embedded, pane_form, saved, use_synced};
use crate::localize::tr;
use crate::wheel_page::WheelPage;

pub const DOMAIN: &str = "game-controllers";
pub const PAGE: &str = "game-controllers-controller";
pub const WHEEL: &str = "game-controllers-wheel";
const KINDS: &str = "game-controllers-kinds";
const BLUETOOTH: &str = "bluetooth";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opened {
    pub controller: String,
    pub app: String,
}

pub fn pane(controllers: Vec<Controller>, opened: State<Opened>) -> Pane {
    let title = opened_title(&controllers, &opened.read());
    Pane::new(
        DOMAIN,
        tr!("game-controllers"),
        Symbol::GameController,
        GRAY,
        pane_form(Overview {
            controllers: controllers.clone(),
            opened,
        }),
    )
    .topic(tr!("pad-general"))
    .topic(tr!("pad-share"))
    .topic(tr!("pad-per-app"))
    .topic(tr!("pad-profiles"))
    .page(Pane::new(
        PAGE,
        title,
        Symbol::GameController,
        GRAY,
        pane_form(ControllerPage {
            controllers: controllers.clone(),
            opened,
        }),
    ))
    .page(Pane::new(
        WHEEL,
        tr!("pad-wheel-title"),
        Symbol::GameController,
        GRAY,
        pane_form(WheelPage {
            controllers,
            opened,
        }),
    ))
    .page(Pane::new(
        KINDS,
        tr!("pad-kinds"),
        Symbol::GameController,
        GRAY,
        pane_form(Kinds),
    ))
}

fn opened_title(controllers: &[Controller], opened: &Opened) -> String {
    controllers
        .iter()
        .find(|controller| controller.key == opened.controller)
        .map_or_else(|| tr!("pad-controller").to_owned(), display_name)
}

pub fn use_settings() -> GameControllers {
    let settings = use_watched(|| vec![domain_path(DOMAIN)], GameControllers::load);
    settings.read().clone()
}

pub fn open(mut opened: State<Opened>, controller: &Controller, app: &str) {
    opened.set(Opened {
        controller: controller.key.clone(),
        app: app.to_owned(),
    });
    if let Some(link) = PageLink::current() {
        link.open(if controller.kind.is_rig() {
            WHEEL
        } else {
            PAGE
        });
    }
}

pub fn rig_parts(controllers: &[Controller]) -> Vec<&Controller> {
    controllers
        .iter()
        .filter(|controller| controller.kind.is_rig())
        .collect()
}

pub fn listed(controllers: &[Controller]) -> Vec<&Controller> {
    let mut shown: Vec<&Controller> = controllers
        .iter()
        .filter(|controller| !controller.kind.is_rig())
        .collect();
    shown.extend(
        rig_parts(controllers)
            .into_iter()
            .min_by_key(|controller| controller.kind != Kind::Wheel),
    );
    shown
}

pub fn player(controllers: &[Controller], controller: &Controller) -> usize {
    listed(controllers)
        .iter()
        .position(|shown| shown.key == controller.key)
        .map_or(1, |index| index + 1)
}

pub fn connection(controller: &Controller) -> &'static str {
    match (controller.main.id.bus, controller.main.id.product) {
        (5, _) => tr!("pad-bluetooth"),
        (_, 0x0719 | 0x1142 | 0x1304 | 0x1305) => tr!("pad-receiver"),
        _ => tr!("pad-usb"),
    }
}

pub fn store(path: &[&str], value: impl Into<config::StoredValue>) -> std::io::Result<()> {
    saved(
        path.last().copied().unwrap_or(DOMAIN),
        store_controllers(path, value),
    )
}

pub fn key_of<T: serde::Serialize>(choice: T) -> String {
    config::StoredValue::try_from(choice)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

pub fn profile_keys(settings: &GameControllers) -> Vec<String> {
    let mut keys: Vec<String> = settings.profiles.keys().cloned().collect();
    if !keys.iter().any(|key| key == DEFAULT_PROFILE) {
        keys.insert(0, DEFAULT_PROFILE.to_owned());
    }
    keys
}

pub fn profile_label(settings: &GameControllers, key: &str) -> String {
    let named = settings
        .profiles
        .get(key)
        .is_some_and(|profile| !profile.name.is_empty());
    match key == DEFAULT_PROFILE && !named {
        true => tr!("pad-profile-default").to_owned(),
        false => settings.profile_name(key).to_owned(),
    }
}

#[derive(PartialEq)]
struct Overview {
    controllers: Vec<Controller>,
    opened: State<Opened>,
}

impl Component for Overview {
    fn render(&self) -> impl IntoElement {
        let settings = use_settings();
        let shown = listed(&self.controllers);
        let first = match shown.is_empty() {
            true => Section::new().child(no_controllers()),
            false => shown
                .iter()
                .fold(
                    Section::titled(tr!("pad-controllers")),
                    |section, controller| {
                        section.row(controller_row(&self.controllers, controller, self.opened))
                    },
                )
                .footer(tr!("pad-controllers-note")),
        };
        let link = PageLink::current();
        let bottom = HStack::new()
            .width(Size::fill())
            .spacing(SPACE_2)
            .child(Button::new(tr!("pad-kinds")).on_press(move |_| {
                if let Some(link) = link {
                    link.open(KINDS);
                }
            }))
            .child(Spacer::new())
            .child(Button::new(tr!("pad-pair")).on_press(move |_| {
                if let Some(link) = link {
                    link.open(BLUETOOTH);
                }
            }));
        Form::new()
            .section(first)
            .section(general(&settings))
            .section(share(&settings))
            .section(per_app(&settings, &self.controllers, self.opened))
            .section(profiles(&settings, &self.controllers))
            .section(Section::new().child(bottom))
    }
}

fn controller_row(
    controllers: &[Controller],
    controller: &Controller,
    opened: State<Opened>,
) -> Row {
    let detail = match controller.kind.is_rig() {
        true => format!("{} · {}", connection(controller), tr!("pad-rig-parts")),
        false => tr!(
            "pad-row-detail",
            connection = connection(controller),
            player = player(controllers, controller)
        ),
    };
    let chosen = controller.clone();
    Row::navigation(display_name(controller), move |_| open(opened, &chosen, ""))
        .icon(listed_icon(controller.kind, controller.main.id))
        .detail(detail)
        .with_value(battery_value(controller))
}

fn battery_value(controller: &Controller) -> String {
    match battery(controller) {
        Some(Battery { charging: true, .. }) => tr!("pad-charging").to_owned(),
        Some(Battery { percentage, .. }) => tr!("percent", value = percentage.to_string()),
        None => tr!("pad-connected").to_owned(),
    }
}

fn general(settings: &GameControllers) -> Section {
    let switch = |key: &'static str, label: &'static str, on: bool| StoredBool {
        path: vec![key],
        label,
        on,
    };
    let general = Section::titled(tr!("pad-general"))
        .footer(tr!("pad-general-note"))
        .row(Row::new(tr!("pad-vibration")).control(switch(
            "vibration",
            tr!("pad-vibration"),
            settings.vibration,
        )))
        .row(Row::new(tr!("pad-home-opens")).control(HomeChoice(settings.home_opens)));
    let general = match settings.home_opens == HomeOpens::App {
        true => {
            general.row(Row::new(tr!("pad-home-app")).control(HomeApp(settings.home_app.clone())))
        }
        false => general,
    };
    general
        .row(
            Row::new(tr!("pad-navigate-system"))
                .detail(tr!("pad-navigate-system-detail"))
                .control(switch(
                    "navigate-system",
                    tr!("pad-navigate-system"),
                    settings.navigate_system,
                )),
        )
        .row(Row::new(tr!("pad-turn-off")).control(TurnOff(settings.turn_off_minutes)))
        .row(Row::new(tr!("pad-battery-in-menu-bar")).control(switch(
            "battery-in-menu-bar",
            tr!("pad-battery-in-menu-bar"),
            settings.battery_in_menu_bar,
        )))
}

#[derive(PartialEq)]
pub struct StoredBool {
    pub path: Vec<&'static str>,
    pub label: &'static str,
    pub on: bool,
}

impl Component for StoredBool {
    fn render(&self) -> impl IntoElement {
        let path = self.path.clone();
        let shown = use_synced(self.on, move |on| store(&path, on));
        Switch::new(self.label, shown).size(ControlSize::Mini)
    }
}

#[derive(PartialEq)]
struct HomeChoice(HomeOpens);

impl Component for HomeChoice {
    fn render(&self) -> impl IntoElement {
        choice_popup(
            tr!("pad-home-opens"),
            [
                (HomeOpens::GameMode, tr!("game-mode")),
                (HomeOpens::Haibara, tr!("haibara")),
                (HomeOpens::App, tr!("pad-other-app")),
                (HomeOpens::Nothing, tr!("pad-nothing")),
            ],
            self.0,
            |choice| store(&["home-opens"], key_of(choice)),
        )
    }
}

#[derive(PartialEq)]
struct HomeApp(String);

impl Component for HomeApp {
    fn render(&self) -> impl IntoElement {
        let apps = use_hook(|| installed_except(&[]));
        let items = apps
            .iter()
            .map(|entry| {
                MenuItem::action(
                    services::apps::app_id(&entry.id).to_owned(),
                    entry.name.clone(),
                )
            })
            .collect();
        let shown = match self.0.is_empty() {
            true => tr!("mouse-do-app").to_owned(),
            false => named(&self.0).name,
        };
        MenuButton::new(shown, items).on_activate(|id: String| {
            let _ = store(&["home-app"], id);
        })
    }
}

#[derive(PartialEq)]
struct TurnOff(u32);

impl Component for TurnOff {
    fn render(&self) -> impl IntoElement {
        let names = [
            tr!("pad-never"),
            tr!("pad-after-5"),
            tr!("pad-after-15"),
            tr!("pad-after-30"),
            tr!("pad-after-60"),
        ];
        choice_popup(
            tr!("pad-turn-off"),
            GameControllers::TURN_OFF_MINUTES
                .into_iter()
                .zip(names)
                .collect::<Vec<_>>(),
            self.0,
            |minutes| store(&["turn-off-minutes"], i64::from(minutes)),
        )
    }
}

fn share(settings: &GameControllers) -> Section {
    let row = |key: &'static str, label: &'static str, current: ShareAction| {
        Row::new(label).control(ShareChoice {
            key,
            label,
            current,
        })
    };
    Section::titled(tr!("pad-share"))
        .footer(tr!("pad-share-note"))
        .row(row(
            "share-press",
            tr!("pad-share-press"),
            settings.share_press,
        ))
        .row(row(
            "share-hold",
            tr!("pad-share-hold"),
            settings.share_hold,
        ))
        .row(row(
            "share-double",
            tr!("pad-share-double"),
            settings.share_double,
        ))
}

#[derive(PartialEq)]
struct ShareChoice {
    key: &'static str,
    label: &'static str,
    current: ShareAction,
}

impl Component for ShareChoice {
    fn render(&self) -> impl IntoElement {
        let key = self.key;
        choice_popup(
            self.label,
            [
                (ShareAction::Nothing, tr!("pad-nothing")),
                (ShareAction::Screenshot, tr!("pad-do-screenshot")),
                (ShareAction::Recording, tr!("pad-do-recording")),
                (ShareAction::SaveReplay, tr!("pad-do-save-replay")),
            ],
            self.current,
            move |choice| store(&[key], key_of(choice)),
        )
    }
}

pub fn section_header(title: &'static str, action: impl IntoElement + 'static) -> HStack {
    HStack::new()
        .width(Size::fill())
        .cross_align(Alignment::Center)
        .child(Text::new(title).font(FormStyle::tengen().header_font))
        .child(Spacer::new())
        .child(action)
}

fn per_app(
    settings: &GameControllers,
    controllers: &[Controller],
    opened: State<Opened>,
) -> Section {
    let first = listed(controllers)
        .first()
        .map(|controller| (*controller).clone());
    let header = section_header(
        tr!("pad-per-app"),
        AddApp {
            known: settings.apps.keys().cloned().collect(),
        },
    );
    let all = Row::new(tr!("pad-all-apps"))
        .symbol(Symbol::SquareGrid, GRAY)
        .detail(tr!(
            "pad-profile-of",
            profile = profile_label(settings, DEFAULT_PROFILE)
        ))
        .with_value(tr!("pad-general-value"));
    let section = Section::new()
        .header(header)
        .footer(tr!("pad-per-app-note"))
        .row(all);
    settings.apps.iter().fold(section, |section, (id, own)| {
        let profile = match own.profile.is_empty() {
            true => profile_label(settings, DEFAULT_PROFILE),
            false => profile_label(settings, &own.profile),
        };
        let summary = changes_summary(&own.changes);
        let profile = tr!("pad-profile-of", profile = profile);
        let detail = match summary.is_empty() {
            true => profile,
            false => format!("{profile} · {summary}"),
        };
        let (first, shown, removed) = (first.clone(), id.clone(), id.clone());
        let row = app_row(&named(id))
            .detail(detail)
            .with_value(tr!("pad-own-value"))
            .control(
                IconButton::new(Symbol::Minus, tr!("pad-remove-app")).on_press(move |_| {
                    let _ = saved("apps", unset_controllers(&["apps", &removed]));
                }),
            )
            .hover_control(Button::new(tr!("pad-open")).on_press(move |_| {
                if let Some(controller) = &first {
                    open(opened, controller, &shown);
                }
            }));
        section.row(row)
    })
}

fn profiles(settings: &GameControllers, controllers: &[Controller]) -> Section {
    let add = IconButton::new(Symbol::Plus, tr!("pad-new-profile")).on_press(|_| {
        let _ = new_profile(None);
    });
    let section = Section::new()
        .header(section_header(tr!("pad-profiles"), add))
        .footer(tr!("pad-profiles-note"));
    profile_keys(settings).iter().fold(section, |section, key| {
        let users = listed(controllers)
            .iter()
            .filter(|controller| settings.profile_key(&controller.key, "") == key)
            .count();
        let apps = settings
            .apps
            .values()
            .filter(|own| own.profile == *key)
            .count();
        let row = Row::new(profile_label(settings, key))
            .symbol(
                Symbol::GameController,
                if key == DEFAULT_PROFILE { GRAY } else { ORANGE },
            )
            .detail(tr!("pad-profile-uses", controllers = users, apps = apps));
        let removed = key.clone();
        section.row(match key == DEFAULT_PROFILE {
            true => row,
            false => row.control(
                IconButton::new(Symbol::Minus, tr!("pad-remove-profile")).on_press(move |_| {
                    let _ = saved("profiles", unset_controllers(&["profiles", &removed]));
                }),
            ),
        })
    })
}

#[derive(PartialEq)]
struct Kinds;

impl Component for Kinds {
    fn render(&self) -> impl IntoElement {
        embedded(Form::new().section(Section::new().child(kinds_board())))
    }
}
