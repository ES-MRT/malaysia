use bk::symbol::Symbol;
use ctappearance::desktop_entry::DesktopAction;
use cursetools::bus::detach;
use cursetools::{bluez, nm};

use super::hits::{Hit, Target};
use crate::apps::App as DesktopApp;
use crate::localize::tr;
use crate::menubar::settings_pane;
use crate::menubar::system_menu::open_shell;
use crate::power::{self, Power};

pub const SETTINGS: &str = "org.malaysia.Settings";

type Label = fn() -> &'static str;

const PANES: [(&str, Label); 12] = [
    ("wifi", || tr!("pane-wifi")),
    ("bluetooth", || tr!("pane-bluetooth")),
    ("network", || tr!("pane-network")),
    ("vpn", || tr!("pane-vpn")),
    ("energy", || tr!("pane-energy")),
    ("accessibility", || tr!("pane-accessibility")),
    ("appearance", || tr!("pane-appearance")),
    ("desktop-dock", || tr!("pane-desktop-dock")),
    ("wallpaper", || tr!("pane-wallpaper")),
    ("displays", || tr!("pane-displays")),
    ("menubar", || tr!("pane-menubar")),
    ("notifications", || tr!("pane-notifications")),
];

const POWER: [(Power, Label, Symbol); 5] = [
    (Power::Lock, || tr!("lock-screen"), Symbol::Lock),
    (Power::Sleep, || tr!("sleep"), Symbol::Moon),
    (Power::Restart, || tr!("restart"), Symbol::ArrowClockwise),
    (
        Power::ShutDown,
        || tr!("shut-down"),
        Symbol::DesktopComputer,
    ),
    (Power::LogOut, || tr!("action-log-out"), Symbol::Person),
];

#[derive(Clone, PartialEq)]
pub enum Action {
    DarkMode,
    Wifi,
    Bluetooth,
    Power(Power),
    Pane(&'static str),
    Desktop(Box<DesktopApp>, DesktopAction),
}

pub fn symbol(action: &Action) -> Option<Symbol> {
    match action {
        Action::DarkMode => Some(Symbol::CircleHalf),
        Action::Wifi => Some(Symbol::Wifi),
        Action::Bluetooth => Some(Symbol::Bluetooth),
        Action::Power(power) => POWER
            .iter()
            .find(|(each, _, _)| each == power)
            .map(|(_, _, symbol)| *symbol),
        _ => None,
    }
}

pub fn all(apps: &[DesktopApp]) -> Vec<Hit> {
    let shortcuts = tr!("shortcuts");
    let toggles = [
        (Action::DarkMode, tr!("action-dark-mode")),
        (Action::Wifi, tr!("action-wifi")),
        (Action::Bluetooth, tr!("action-bluetooth")),
    ];
    let powers = POWER
        .iter()
        .map(|(power, label, _)| (Action::Power(*power), label()));
    let mut found: Vec<Hit> = toggles
        .into_iter()
        .chain(powers)
        .map(|(action, title)| hit(action, title.trim_end_matches('…'), shortcuts))
        .collect();
    if let Some(settings) = DesktopApp::find(SETTINGS) {
        found.extend(
            PANES
                .iter()
                .map(|(pane, label)| hit(Action::Pane(pane), label(), &settings.name)),
        );
    }
    found.extend(apps.iter().flat_map(|app| {
        app.entry.actions.iter().map(|action| {
            let desktop = Action::Desktop(Box::new(app.clone()), action.clone());
            hit(desktop, &action.name, &app.name)
        })
    }));
    found.sort_by_key(|hit| hit.subtitle.to_lowercase());
    found
}

fn hit(action: Action, title: &str, app: &str) -> Hit {
    Hit {
        title: title.to_owned(),
        subtitle: app.to_owned(),
        target: Target::Action(action),
    }
}

pub fn perform(action: &Action) {
    match action {
        Action::DarkMode => {
            let dark = bk::theme::resolved().scheme.is_dark();
            if let Err(error) = malaysia_config::store_scheme(false, !dark) {
                eprintln!("the appearance was not saved: {error}");
            }
        }
        Action::Wifi => detach(nm::toggle_wifi),
        Action::Bluetooth => detach(bluez::toggle_power),
        Action::Power(power) if Power::CONFIRMED.contains(power) => {
            open_shell(&["power", power.arg()])
        }
        Action::Power(power) => power::run_in_background(*power),
        Action::Pane(pane) => settings_pane(pane),
        Action::Desktop(app, action) => app.open_action(action),
    }
}

pub fn id(action: &Action) -> String {
    match action {
        Action::DarkMode => "dark-mode".to_owned(),
        Action::Wifi => "wifi".to_owned(),
        Action::Bluetooth => "bluetooth".to_owned(),
        Action::Power(power) => power.arg().to_owned(),
        Action::Pane(pane) => format!("{SETTINGS}/{pane}"),
        Action::Desktop(app, action) => format!("{}/{}", app.id, action.id),
    }
}

fn listed() -> impl Iterator<Item = (Action, String, String)> {
    all(&DesktopApp::installed())
        .into_iter()
        .filter_map(|hit| match hit.target {
            Target::Action(action) => Some((action, hit.title, hit.subtitle)),
            _ => None,
        })
}

pub fn catalog() -> Vec<(String, String, String)> {
    listed()
        .map(|(action, title, group)| (id(&action), title, group))
        .collect()
}

pub fn find(wanted: &str) -> Option<Action> {
    listed()
        .map(|(action, _, _)| action)
        .find(|action| id(action) == wanted)
}
