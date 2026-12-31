use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;

use bk::menu::{MenuIcon, MenuItem};
use bk::symbol::Symbol;
use config::Action;
use freya_core::current_context::CurrentContext;
use freya_core::prelude::*;
use services::sound::Volume;

use super::app_menu::{HIDE_APP, HIDE_OTHERS, QUIT_APP, choose_by_key};
use super::recents::{self, APP, CLEAR, FILE, SERVER};
use super::with_keys;
use crate::about;
use crate::accessibility_shortcuts;
use crate::apps::{App as DesktopApp, SETTINGS};
use crate::dictation_alert;
use crate::localize::tr;
use crate::power::{self, Allowed, Power};
use crate::toplevels::Toplevel;

pub(super) const SYSTEM_SYMBOL: Symbol = Symbol::DesktopComputer;
const ABOUT: &str = "about-this-computer";
pub(super) const FORCE_QUIT: &str = "force-quit";
pub(super) const ACCESSIBILITY_SHORTCUTS: &str = "accessibility-shortcuts";
const NOW: &str = "now:";

pub(super) fn system_items(allowed: Allowed) -> Vec<MenuItem> {
    let name = super::fast_user::own().name;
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
        MenuItem::action(ABOUT, tr!("about")).with_icon(MenuIcon::System(SYSTEM_SYMBOL)),
        MenuItem::Separator,
        MenuItem::action(format!("{APP}{SETTINGS}"), tr!("system-settings"))
            .with_icon(MenuIcon::System(Symbol::GearShape)),
        MenuItem::Separator,
        MenuItem::submenu(tr!("recent-items"), recents::items()),
        MenuItem::Separator,
        with_keys(
            MenuItem::action(FORCE_QUIT, tr!("force-quit-menu")),
            Action::ForceQuit,
        ),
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
    items.push(with_keys(
        now(Power::Lock, tr!("lock-screen"), allowed.session),
        Action::LockScreen,
    ));
    let [log_out, log_out_now] = ask(Power::LogOut, tr!("log-out", name = name), allowed.session);
    items.push(with_keys(log_out, Action::LogOut));
    items.push(with_keys(log_out_now, Action::LogOutNow));
    items
}

pub(super) fn use_recent_apps(toplevels: State<Vec<Toplevel>>) {
    let running = use_hook(|| Rc::new(RefCell::new(HashSet::<String>::new())));
    use_side_effect(move || {
        let toplevels = toplevels.read();
        let mut running = running.borrow_mut();
        let opened: Vec<&str> = toplevels
            .iter()
            .map(|toplevel| toplevel.app_id.as_str())
            .filter(|id| !id.is_empty() && !running.contains(*id))
            .filter(|id| DesktopApp::find(id).is_some_and(|app| !app.entry.no_display))
            .collect();
        if !opened.is_empty() {
            recents::remember_opened(opened.into_iter().rev());
        }
        *running = toplevels
            .iter()
            .map(|toplevel| toplevel.app_id.clone())
            .collect();
    });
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
    } else if let Some(uri) = id.strip_prefix(SERVER) {
        let uri = uri.to_owned();
        spawn(async move { bk::portal::open_uri(&uri, false).await });
    } else if id == CLEAR {
        recents::clear();
    } else if id == FORCE_QUIT {
        open_shell(&[FORCE_QUIT]);
    } else if id == ACCESSIBILITY_SHORTCUTS {
        accessibility_shortcuts::choose(|app| app.open(&[]));
    } else if let Some(power) = Power::from_arg(id) {
        open_shell(&["power", power.arg()]);
    }
}

pub(crate) const SYSTEM_MENU: &str = "org.malaysia.SystemMenu";
pub(crate) const SYSTEM_MENU_PATH: &str = "/org/malaysia/SystemMenu";

struct Shortcuts;

#[zbus::interface(name = "org.malaysia.SystemMenu")]
impl Shortcuts {
    fn force_quit(&self) {
        choose_system(FORCE_QUIT);
    }

    fn accessibility_shortcuts(&self) {
        accessibility_shortcuts::choose(|app| _ = app.open_without_token(&[]));
    }

    fn lock_screen(&self) {
        choose_system(&format!("{NOW}{}", Power::Lock.arg()));
    }

    fn log_out(&self) {
        choose_system(Power::LogOut.arg());
    }

    fn log_out_now(&self) {
        choose_system(&format!("{NOW}{}", Power::LogOut.arg()));
    }

    fn offer_dictation(&self) {
        open_shell(&[dictation_alert::COMMAND, dictation_alert::OFFER]);
    }

    fn ask_for_microphone(&self) {
        open_shell(&[dictation_alert::COMMAND, dictation_alert::MICROPHONE]);
    }

    fn edit_controls(&self) {
        super::control_center::request(true);
    }

    fn open_controls(&self) {
        super::control_center::request(false);
    }

    fn close_panels(&self) {
        super::status::request_close();
    }

    fn search_help(&self) {
        super::help::request_help();
    }

    fn volume_key_pressed(&self, level: f64, muted: bool, playing: bool) {
        super::sound::volume_key_pressed(Volume {
            level: level as f32,
            muted,
            playing,
        });
    }

    fn play_shutter(&self) {
        services::sound::play_interface_sound("screen-capture");
    }

    fn hide_app(&self) {
        choose_by_key(HIDE_APP);
    }

    fn hide_others(&self) {
        choose_by_key(HIDE_OTHERS);
    }

    fn quit_app(&self) {
        choose_by_key(QUIT_APP);
    }
}

async fn serve_shortcuts() -> zbus::Result<()> {
    let connection = bk::extension::connection().await?;
    connection
        .object_server()
        .at(SYSTEM_MENU_PATH, Shortcuts)
        .await?;
    connection.request_name(SYSTEM_MENU).await?;
    std::future::pending().await
}

pub(super) fn take_shortcuts() {
    static TAKEN: std::sync::Once = std::sync::Once::new();
    TAKEN.call_once(|| {
        _ = std::thread::spawn(|| {
            if let Err(error) = async_io::block_on(serve_shortcuts()) {
                eprintln!("⌥⌘⎋, ⌃⌘Q and ⇧⌘Q do not reach the system menu: {error}");
            }
        })
    });
}

pub(crate) fn open_shell(args: &[&str]) {
    let args: Vec<String> = args.iter().map(ToString::to_string).collect();
    let token = CurrentContext::try_with(|_| ()).map(|()| bk::portal::activation_token(""));
    std::thread::spawn(move || {
        let token = token
            .and_then(async_io::block_on)
            .map(|token| ("XDG_ACTIVATION_TOKEN", token));
        let opened = std::env::current_exe()
            .and_then(|shell| Command::new(shell).args(&args).envs(token).status());
        if let Err(error) = opened {
            eprintln!("malaysia-shell {} did not open: {error}", args.join(" "));
        }
    });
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
