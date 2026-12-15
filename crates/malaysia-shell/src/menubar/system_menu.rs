use std::path::PathBuf;
use std::process::Command;

use bk::menu::{MenuIcon, MenuItem};
use bk::symbol::Symbol;
use freya_core::prelude::{State, WritableUtils, spawn, use_hook, use_state};

use crate::about;
use crate::apps::App as DesktopApp;
use crate::haibara::{rank::History, views::recent_files};
use crate::localize::tr;
use crate::power::{self, Allowed, Power};

pub(super) const SYSTEM_SYMBOL: Symbol = Symbol::DesktopComputer;
const RECENTS_SHOWN: usize = 10;
const ABOUT: &str = "about-this-computer";
const SETTINGS: &str = "org.malaysia.Settings";
const NOW: &str = "now:";
const APP: &str = "app:";
const FILE: &str = "file:";

pub(super) fn system_items(allowed: Allowed) -> Vec<MenuItem> {
    let name = user_name();
    let ask = |power: Power, label: String, enabled: bool| {
        [
            MenuItem::action(power.arg(), label.clone()).with_enabled(enabled),
            MenuItem::action(
                format!("{NOW}{}", power.arg()),
                label.trim_end_matches('…').to_owned(),
            )
            .with_enabled(enabled)
            .with_alternate(true),
        ]
    };
    let now = |power: Power, label: &'static str, enabled: bool| {
        MenuItem::action(format!("{NOW}{}", power.arg()), label).with_enabled(enabled)
    };
    let mut items = vec![
        MenuItem::action(ABOUT, tr!("about")),
        MenuItem::Separator,
        MenuItem::action(format!("{APP}{SETTINGS}"), tr!("system-settings")),
        MenuItem::Separator,
        MenuItem::submenu(tr!("recent-items"), recent_items()),
        MenuItem::Separator,
        now(Power::Sleep, tr!("sleep"), allowed.sleep),
    ];
    items.extend(ask(
        Power::Restart,
        tr!("restart").to_owned(),
        allowed.restart,
    ));
    items.extend(ask(
        Power::ShutDown,
        tr!("shut-down").to_owned(),
        allowed.shut_down,
    ));
    items.push(MenuItem::Separator);
    items.push(now(Power::Lock, tr!("lock-screen"), allowed.session));
    items.extend(ask(
        Power::LogOut,
        tr!("log-out", name = name),
        allowed.session,
    ));
    items
}

pub(super) fn use_allowed() -> State<Allowed> {
    let mut allowed = use_state(Allowed::default);
    use_hook(move || {
        let (answer, answered) = futures_channel::oneshot::channel();
        std::thread::spawn(move || answer.send(power::allowed()));
        spawn(async move {
            if let Ok(answered) = answered.await {
                allowed.set(answered);
            }
        });
    });
    allowed
}

fn user_name() -> String {
    let login = std::env::var("USER").unwrap_or_default();
    std::fs::read_to_string("/etc/passwd")
        .unwrap_or_default()
        .lines()
        .find_map(|line| {
            let mut fields = line.split(':');
            (fields.next() == Some(login.as_str()))
                .then(|| fields.nth(3)?.split(',').next().map(str::to_owned))
                .flatten()
        })
        .filter(|full_name| !full_name.is_empty())
        .unwrap_or(login)
}

fn recent_items() -> Vec<MenuItem> {
    let history = History::load();
    let apps: Vec<MenuItem> = history
        .recent()
        .filter_map(|key| key.strip_prefix(APP))
        .filter_map(DesktopApp::find)
        .take(RECENTS_SHOWN)
        .map(|app| {
            let icon = app.icon().and_then(|path| std::fs::read(path).ok());
            MenuItem::action(format!("{APP}{}", app.id), app.name.clone())
                .with_icon(icon.map(|bytes| MenuIcon::Image(bytes.into())))
        })
        .collect();
    let files: Vec<MenuItem> = recent_files(None)
        .into_iter()
        .take(RECENTS_SHOWN)
        .map(|path| {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            MenuItem::action(format!("{FILE}{}", path.display()), name)
        })
        .collect();
    let section = |header: &'static str, rows: Vec<MenuItem>| {
        (!rows.is_empty())
            .then(|| std::iter::once(MenuItem::header(header)).chain(rows))
            .into_iter()
            .flatten()
    };
    let mut items: Vec<MenuItem> = section(tr!("applications"), apps)
        .chain(section(tr!("kind-documents"), files))
        .collect();
    if items.is_empty() {
        items.push(MenuItem::placeholder(tr!("no-recent-items")));
    }
    items
}

pub(super) fn choose_system(id: &str) {
    if id == ABOUT {
        if let Some(app) = DesktopApp::find(about::APP_ID) {
            app.open(&[]);
        }
    } else if let Some(arg) = id.strip_prefix(NOW) {
        if let Some(power) = Power::from_arg(arg) {
            power::run_in_background(power);
        }
    } else if let Some(id) = id.strip_prefix(APP) {
        if let Some(app) = DesktopApp::find(id) {
            app.open(&[]);
        }
    } else if let Some(path) = id.strip_prefix(FILE) {
        spawn(bk::portal::open_file(PathBuf::from(path), false));
    } else if let Some(power) = Power::from_arg(id) {
        ask(power);
    }
}

fn ask(power: Power) {
    let alert = std::env::current_exe()
        .and_then(|shell| Command::new(shell).args(["power", power.arg()]).spawn());
    match alert {
        Ok(mut alert) => _ = std::thread::spawn(move || alert.wait()),
        Err(error) => eprintln!("the {} alert did not open: {error}", power.arg()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(items: &[MenuItem], wanted: &str) -> (String, bool, bool) {
        items
            .iter()
            .find_map(|item| match item {
                MenuItem::Action {
                    id,
                    label,
                    enabled,
                    alternate,
                    ..
                } if id == wanted => Some((label.to_string(), *enabled, *alternate)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no {wanted} item"))
    }

    #[test]
    fn option_turns_each_ellipsis_item_into_one_that_acts_without_asking() {
        let all = Allowed {
            sleep: true,
            restart: true,
            shut_down: true,
            session: true,
        };
        let items = system_items(all);
        for power in Power::CONFIRMED {
            let (label, _, alternate) = action(&items, power.arg());
            let (now_label, _, now_alternate) = action(&items, &format!("{NOW}{}", power.arg()));
            assert!(label.ends_with('…') && !alternate);
            assert!(!now_label.ends_with('…') && now_alternate);
            assert_eq!(Power::from_arg(power.arg()), Some(power));
        }
    }

    #[test]
    fn an_action_logind_refuses_is_greyed_with_its_option_twin() {
        let items = system_items(Allowed {
            sleep: false,
            restart: true,
            shut_down: false,
            session: true,
        });
        assert!(!action(&items, "now:sleep").1);
        assert!(action(&items, "restart").1 && action(&items, "now:restart").1);
        assert!(!action(&items, "shut-down").1 && !action(&items, "now:shut-down").1);
        let nothing = system_items(Allowed::default());
        assert!(!action(&nothing, "now:lock").1 && !action(&nothing, "log-out").1);
        assert!(action(&nothing, ABOUT).1);
    }
}
