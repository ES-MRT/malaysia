use bk::symbol::Symbol;
use ctappearance::desktop_entry::DesktopAction;
use services::bus::detach;
use services::pointers::pointers;
use services::power::has_battery;
use services::{bluez, nm};

use super::hits::{Hit, Target};
use crate::localize::tr;
use crate::shared::base::apps::{App as DesktopApp, SETTINGS, open_shell, settings_pane};
use crate::shared::base::power::{self, Power};

type Label = fn() -> &'static str;

const PANES: [(&str, Label); 72] = [
    ("wifi", || tr!("pane-wifi")),
    ("bluetooth", || tr!("pane-bluetooth")),
    ("network", || tr!("pane-network")),
    ("vpn", || tr!("pane-vpn")),
    ("energy", energy),
    ("general", || tr!("pane-general")),
    ("general-about", || tr!("pane-about")),
    ("general-storage", || tr!("pane-storage")),
    ("general-date-time", || tr!("pane-date-time")),
    ("general-language", || tr!("pane-language-region")),
    ("general-login-items", || tr!("pane-login-items")),
    ("software-update", || tr!("pane-software-update")),
    ("accessibility", || tr!("pane-accessibility")),
    ("accessibility-zoom", || tr!("pane-zoom")),
    ("accessibility-display", || tr!("pane-display")),
    ("accessibility-text-size", || tr!("pane-text-size")),
    ("accessibility-motion", || tr!("pane-motion")),
    ("accessibility-keyboard", || tr!("pane-keyboard")),
    ("accessibility-pointer", || tr!("pane-pointer-control")),
    ("accessibility-shortcut", || {
        tr!("pane-accessibility-shortcut")
    }),
    ("accessibility-freedesktop", || tr!("pane-freedesktop")),
    ("appearance", || tr!("pane-appearance")),
    ("menubar", || tr!("pane-menubar")),
    ("desktop-dock", || tr!("pane-desktop-dock")),
    ("desktop-dock-tiling", || tr!("pane-tiling")),
    ("desktop-dock-tiling-rules", || tr!("pane-tiling-rules")),
    ("wallpaper", || tr!("pane-wallpaper")),
    ("graphics", || tr!("graphics")),
    ("graphics-card", || tr!("pane-graphics-card")),
    ("graphics-driver", || tr!("pane-graphics-driver")),
    ("displays", || tr!("pane-displays")),
    ("screen-mirroring", || tr!("cc-screen-mirroring")),
    ("assistant", || tr!("pane-assistant")),
    ("assistant-apps", || tr!("pane-agent-apps")),
    ("assistant-ai-apps", || tr!("pane-ai-apps")),
    ("haibara", || tr!("pane-haibara")),
    ("notifications", || tr!("pane-notifications")),
    ("sound", || tr!("pane-sound")),
    ("sound-enhancements", || tr!("sound-enhancements")),
    ("focus", || tr!("focus")),
    ("screen-time", || tr!("screen-time")),
    ("screen-time-usage", || tr!("pane-app-activity")),
    ("screen-time-downtime", || tr!("screen-time-downtime")),
    ("screen-time-limits", || tr!("pane-app-limits")),
    ("screen-time-always-allowed", || tr!("pane-always-allowed")),
    ("lock-screen", || tr!("pane-lock-screen")),
    ("privacy", || tr!("pane-privacy")),
    ("privacy-location", || tr!("pane-location")),
    ("privacy-camera", || tr!("pane-camera")),
    ("privacy-screen-recording", || tr!("pane-screen-recording")),
    ("privacy-screenshots", || tr!("pane-screenshots")),
    ("privacy-remote-control", || tr!("pane-remote-control")),
    ("privacy-background", || tr!("pane-run-in-background")),
    ("privacy-notifications", || tr!("pane-notifications")),
    ("privacy-wallpaper", || tr!("pane-change-wallpaper")),
    ("password", || tr!("pane-password")),
    ("users", || tr!("pane-users")),
    ("account", || tr!("pane-account")),
    ("account-personal", || tr!("pane-personal-information")),
    ("account-security", || tr!("pane-sign-in-and-security")),
    ("internet-accounts", || tr!("pane-internet-accounts")),
    ("internet-accounts-add", || {
        tr!("pane-internet-accounts-add")
    }),
    ("game-mode", || tr!("game-mode")),
    ("keyboard", || tr!("pane-keyboard")),
    ("mouse", || tr!("pane-mouse")),
    ("mouse-device", || tr!("pane-mouse-device")),
    ("trackpad", || tr!("pane-trackpad")),
    ("game-controllers", || tr!("pane-game-controllers")),
    ("game-controllers-controller", || {
        tr!("pane-game-controller")
    }),
    ("game-controllers-wheel", || tr!("pane-racing-wheel")),
    ("game-controllers-kinds", || tr!("pane-controller-kinds")),
    ("printers", || tr!("pane-printers")),
];

fn energy() -> &'static str {
    match has_battery() {
        true => tr!("battery"),
        false => tr!("pane-energy"),
    }
}

fn parent(page: &str) -> Option<Label> {
    PANES
        .iter()
        .find(|(pane, _)| {
            page.strip_prefix(pane)
                .is_some_and(|rest| rest.starts_with('-'))
        })
        .map(|(_, label)| *label)
}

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
        let pointers = pointers();
        found.extend(
            PANES
                .iter()
                .filter(|(pane, _)| match *pane {
                    "mouse" | "mouse-device" => pointers.mouse,
                    "trackpad" => pointers.trackpad,
                    _ => true,
                })
                .map(|(pane, label)| {
                    let place = match parent(pane) {
                        Some(parent) => format!("{} › {}", settings.name, parent()),
                        None => settings.name.clone(),
                    };
                    hit(Action::Pane(pane), label(), &place)
                }),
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
            if let Err(error) = config::store_scheme(false, !dark) {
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

pub fn find(wanted: &str) -> Option<Action> {
    all(&DesktopApp::installed())
        .into_iter()
        .find_map(|hit| match hit.target {
            Target::Action(action) if id(&action) == wanted => Some(action),
            _ => None,
        })
}
