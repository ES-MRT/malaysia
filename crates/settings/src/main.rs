mod accessibility;
mod account;
mod account_sign_in;
mod animated;
mod appearance;
mod apps;
mod arrange;
mod assistant;
mod black_hole;
mod black_hole_desk;
mod black_hole_sheet;
mod bluetooth;
mod clock_appearance;
mod collection;
mod controller_drawings;
mod controller_look;
mod controller_page;
mod controller_scope;
mod controller_tabs;
mod controls;
mod crop;
mod desktop_dock;
mod dictation;
mod displays;
mod energy;
mod enterprise;
mod firewall;
mod fluid_ink;
mod focus;
mod freedesktop;
mod game_controllers;
mod game_mode;
mod general;
mod graphics;
mod graphics_cards;
mod graphics_care;
mod graphics_driver;
mod graphics_fan;
mod graphics_figures;
mod graphics_live;
mod graphics_logs;
mod groups;
mod haibara;
mod help;
mod input_sources;
mod internet_accounts;
mod key_drawing;
mod keyboard;
mod keyboard_setup;
mod live;
mod lock_displays;
mod lock_fonts;
mod lock_preview;
mod lock_scene;
mod lock_screen;
mod lock_wallpaper;
mod menu_bar;
mod modifier_keys;
mod monitor;
mod mouse_drawings;
mod mouse_page;
mod mouse_sheets;
mod mouse_tabs;
mod network;
mod night_shift;
mod notifications;
mod passwd;
mod password;
mod personal;
mod picker;
mod pointers;
mod printers;
mod privacy;
mod rain;
mod screen_mirroring;
mod screen_time;
mod service_details;
mod shader_options;
mod shaders;
mod shortcuts;
mod software_update;
mod solar_system;
mod sound;
mod sound_enhancements;
mod spots;
mod storage;
mod text_substitutions;
mod users;
mod vpn;
mod vpn_forms;
mod wallpaper;
mod wheel_page;
mod wifi;
mod your_account;
mod localize {
    bk::localize!();
}

use std::cell::Cell;
use std::rc::Rc;

use bk::app::{CLOSE_WINDOW, CommandGroup, CommandGroupPlacement, Commands, Instance, Launch};
use bk::patterns::settings::{Pane, PaneGroup, SettingsWindow, view_items};
use bk::prelude::*;
use ctdesign::SETTINGS;
use services::accounts;
use services::bus::{Feed, use_live};
use services::gamepads::use_controllers;
use services::google_window;
use services::gpu::{opengl, power_limit};
use services::pointers::{Pointers, use_mice, use_pointers};
use services::power;
use services::software_update::{Status, update_waiting};
use simple::thumbnailing::sandbox::{RENDER, render};

use crate::controller_page::BackToList;
use crate::controls::{GRAY, pane_form};
use crate::localize::tr;

const APP_ID: &str = "org.malaysia.Settings";

fn main() -> Result<(), RunError> {
    let mut arguments = std::env::args().skip(1);
    let job = match arguments.next().as_deref() {
        Some(RENDER) => Some(render as fn(&[String]) -> i32),
        Some(opengl::ARGUMENT) => Some(opengl::print as fn(&[String]) -> i32),
        Some(google_window::ARGUMENT) => Some(google_window::open as fn(&[String]) -> i32),
        Some(power_limit::ARGUMENT) => Some(power_limit::apply as fn(&[String]) -> i32),
        _ => None,
    };
    if let Some(job) = job {
        std::process::exit(job(&arguments.collect::<Vec<_>>()));
    }
    config::follow_logs_setting();
    let instance = match bk::app::launch(APP_ID) {
        Ok(Launch::Forwarded) => return Ok(()),
        Ok(Launch::Primary(instance)) => Some(instance),
        Err(_) => None,
    };
    Application::new(APP_ID)
        .name(tr!("system-settings"))
        .commands(commands())
        .window(tr!("system-settings"), move || {
            settings_view(instance.clone())
        })
        .options(|window| {
            window
                .size((SETTINGS.window_width, SETTINGS.window_height))
                .min_size(Some((SETTINGS.window_width, SETTINGS.window_min_height)))
                .max_size(Some((SETTINGS.window_width, 0)))
                .window_style(WindowStyle::HiddenTitleBar)
        })
        .run()
}

fn commands() -> Commands {
    use CommandGroupPlacement::*;
    Commands::new()
        .group(CommandGroup::replacing(NewItem, Vec::new()))
        .group(CommandGroup::replacing(SaveItem, Vec::new()))
        .group(CommandGroup::replacing(Toolbar, view_items()))
        .group(CommandGroup::before(
            WindowSize,
            vec![CLOSE_WINDOW.item(true)],
        ))
}

fn settings_view(instance: Option<Instance>) -> impl IntoElement {
    use_hook(|| instance.as_ref().map(Instance::listen));
    let account = use_hook(account::Account::read);
    let battery = use_hook(power::has_battery);
    let nm = use_live();
    let power = energy::Power {
        supply: use_live(),
        profiles: use_live(),
    };
    let connections = PaneGroup::new(None)
        .pane(wifi::pane(nm))
        .pane(bluetooth::pane(use_live()))
        .pane(network::pane(nm))
        .pane(vpn::pane(nm))
        .pane(energy::pane(power, battery));
    let offers = displays::use_offers();
    let offered = offers.read().clone();
    let chosen = spots::use_chosen();
    let gallery = wallpaper::use_gallery(chosen);
    let screens = displays::screens(&offered, &gallery.glasses);
    let selected = use_state(|| None::<String>);
    let reader = use_state(|| None);
    use_hook(move || password::find_reader(reader));
    let users = use_live();
    use_hook(move || users.start(accounts::watch));
    let own = accounts::own(users);
    let account = own.as_ref().map_or(account, account::Account::of);
    let picture = own.and_then(|user| user.picture);
    let system = PaneGroup::new(None)
        .pane(general::pane())
        .pane(accessibility::pane())
        .pane(appearance::pane())
        .pane(menu_bar::pane(battery))
        .pane(desktop_dock::pane(&offered))
        .pane(wallpaper::pane(&gallery, screens.clone(), chosen, selected))
        .pane(lock_screen::pane(
            battery,
            &screens,
            account.name.clone(),
            picture.clone(),
        ))
        .pane(assistant::pane())
        .pane(haibara::pane());
    let screen = PaneGroup::new(None)
        .pane(graphics::pane())
        .pane(displays::pane(&offered, screens, selected))
        .pane(screen_mirroring::pane(use_live()))
        .pane(game_mode::pane(power.profiles, offers));
    let attention = PaneGroup::new(None)
        .pane(notifications::pane())
        .pane(sound::pane(use_live()))
        .pane(focus::pane())
        .pane(screen_time::pane());
    let security = PaneGroup::new(None)
        .pane(privacy::pane())
        .pane(password::pane(users, reader))
        .pane(users::pane(users));
    let pointers = *use_pointers().read();
    let seen = use_hook(|| Rc::new(Cell::new(Pointers::default())));
    seen.set(Pointers {
        mouse: seen.get().mouse || pointers.mouse,
        trackpad: seen.get().trackpad || pointers.trackpad,
    });
    let mouse_left = seen.get().mouse && !pointers.mouse;
    let trackpad_left = seen.get().trackpad && !pointers.trackpad;
    let keyboard = [
        (pointers::MOUSE, tr!("mouse"), mouse_left),
        (pointers::MOUSE_PAGE, tr!("mouse"), mouse_left),
        (pointers::TRACKPAD, tr!("trackpad"), trackpad_left),
    ]
    .into_iter()
    .filter(|(.., left)| *left)
    .fold(keyboard::pane(), |keyboard, (id, title, _)| {
        let form = pane_form(BackToList(keyboard::DOMAIN));
        keyboard.page(Pane::new(id, title, Symbol::Keyboard, GRAY, form))
    });
    let controllers = use_controllers();
    let opened = use_state(game_controllers::Opened::default);
    let mice = use_mice();
    let opened_mouse = use_state(mouse_page::Opened::default);
    let mut input = PaneGroup::new(None).pane(keyboard);
    if pointers.mouse {
        input = input.pane(pointers::mouse_pane(mice.read().clone(), opened_mouse));
    }
    if pointers.trackpad {
        input = input.pane(pointers::trackpad_pane());
    }
    let input = input
        .pane(game_controllers::pane(controllers.read().clone(), opened))
        .pane(printers::pane());
    let updates = use_live::<Status>();
    let kept_update = use_hook(update_waiting);
    let update_waits = use_memo(move || match &*updates.feed.read() {
        Feed::Ready(status) => software_update::waiting(status),
        _ => kept_update,
    });
    let window = SettingsWindow::new();
    let window = match *update_waits.read() {
        true => window.notice(tr!("account-update-waiting"), "1", general::SOFTWARE_UPDATE),
        false => window,
    };
    window
        .restoration(APP_ID)
        .account(account.initials, account.name, tr!("local-account"))
        .account_picture(picture)
        .account_pane(your_account::pane(users, reader, use_live()))
        .sidebar_toggle(false)
        .sidebar_resizable(false)
        .suggestions(&["displays", "bluetooth", "menubar"])
        .help(help::open)
        .group(connections)
        .group(system)
        .group(screen)
        .group(attention)
        .group(security)
        .group(input)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    const PANE_DECLARATIONS: [&str; 3] = ["Pane::new(", "page(", "page: "];

    fn between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
        let (_, rest) = source.split_once(start).unwrap();
        rest.split_once(end).unwrap().0
    }

    fn quoted(source: &str) -> BTreeSet<String> {
        source
            .split('"')
            .skip(1)
            .step_by(2)
            .map(Into::into)
            .collect()
    }

    fn declared_in(source: &str) -> BTreeSet<String> {
        PANE_DECLARATIONS
            .iter()
            .flat_map(|declaration| source.split(declaration).skip(1))
            .filter_map(|rest| {
                let id = rest.trim_start().split([',', ')']).next()?;
                let is_constant = !id.is_empty()
                    && id
                        .chars()
                        .all(|letter| letter.is_ascii_uppercase() || letter == '_');
                match id.strip_prefix('"') {
                    Some(id) => Some(id.trim_end_matches('"').to_owned()),
                    None if is_constant => {
                        let start = format!("const {id}: &str = \"");
                        Some(between(source, &start, "\"").to_owned())
                    }
                    None => None,
                }
            })
            .collect()
    }

    #[test]
    fn haibara_the_tools_and_the_help_list_every_pane_of_settings() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let read = |file: &str| std::fs::read_to_string(crates.join(file)).unwrap();
        let panes: BTreeSet<String> = std::fs::read_dir(crates.join("settings/src"))
            .unwrap()
            .filter_map(|file| std::fs::read_to_string(file.unwrap().path()).ok())
            .filter(|source| !source.contains("PANE_DECLARATIONS"))
            .flat_map(|source| declared_in(&source))
            .collect();
        for pane in &panes {
            assert!(crate::help::topic(pane).is_some(), "no help for {pane}");
        }
        let tools = read("settings/src/bin/malaysia-prefsd/tools.rs");
        assert_eq!(quoted(between(&tools, "\"enum\": [", "]")), panes);
        let haibara = read("shell/src/haibara/actions.rs");
        let listed: BTreeSet<String> = between(&haibara, "const PANES: ", "\n];")
            .split("(\"")
            .skip(1)
            .filter_map(|rest| Some(rest.split_once("\",")?.0.to_owned()))
            .collect();
        assert_eq!(listed, panes);
    }
}
