mod accessibility;
mod account;
mod appearance;
mod apps;
mod arrange;
mod assistant;
mod bluetooth;
mod camera;
mod collection;
mod controls;
mod crop;
mod desktop_dock;
mod displays;
mod energy;
mod focus;
mod freedesktop;
mod game_controllers;
mod game_mode;
mod general;
mod groups;
mod haibara;
mod input_sources;
mod internet_accounts;
mod keyboard;
mod lock_screen;
mod menu_bar;
mod network;
mod night_shift;
mod notifications;
mod passwd;
mod password;
mod picker;
mod picture;
mod pointers;
mod printers;
mod privacy;
mod screen_time;
mod shaders;
mod shortcuts;
mod sound;
mod sound_enhancements;
mod storage;
mod users;
mod wallpaper;
mod wifi;
mod localize {
    bk::localize!();
}

use bk::app::{CLOSE_WINDOW, CommandGroup, CommandGroupPlacement, Commands, Instance, Launch};
use bk::patterns::settings::{PaneGroup, SettingsWindow, view_items};
use bk::prelude::*;
use ctdesign::SETTINGS;
use cursetools::accounts;
use cursetools::bus::use_live;
use cursetools::gamepads::use_gamepads;
use cursetools::pointers::use_pointers;
use cursetools::power;
use simple::thumbnailing::sandbox::{RENDER, render};

use crate::localize::tr;

const APP_ID: &str = "org.malaysia.Settings";

fn main() -> Result<(), RunError> {
    let mut arguments = std::env::args().skip(1);
    if arguments.next().as_deref() == Some(RENDER) {
        std::process::exit(render(&arguments.collect::<Vec<_>>()));
    }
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
        .pane(network::network_pane(nm))
        .pane(network::vpn_pane(nm))
        .pane(energy::pane(power, battery));
    let system = PaneGroup::new(None)
        .pane(general::pane())
        .pane(accessibility::pane())
        .pane(appearance::pane())
        .pane(menu_bar::pane(battery))
        .pane(desktop_dock::pane())
        .pane(wallpaper::pane())
        .pane(displays::pane())
        .pane(assistant::pane())
        .pane(haibara::pane());
    let attention = PaneGroup::new(None)
        .pane(notifications::pane())
        .pane(sound::pane(use_live()))
        .pane(focus::pane())
        .pane(screen_time::pane());
    let reader = use_state(|| None);
    use_hook(move || password::find_reader(reader));
    let users = use_live();
    use_hook(move || users.start(accounts::watch));
    let picture = account::own(users).and_then(|user| user.picture);
    let security = PaneGroup::new(None)
        .pane(lock_screen::pane(battery))
        .pane(privacy::pane())
        .pane(password::pane(users, reader))
        .pane(users::pane(users));
    let accounts = PaneGroup::new(None)
        .pane(internet_accounts::pane(use_live()))
        .pane(game_mode::pane(power.profiles));
    let pointers = *use_pointers().read();
    let gamepads = use_gamepads();
    let mut input = PaneGroup::new(None).pane(keyboard::pane());
    if pointers.mouse {
        input = input.pane(pointers::mouse_pane());
    }
    if pointers.trackpad {
        input = input.pane(pointers::trackpad_pane());
    }
    let gamepads = gamepads.read().clone();
    if !gamepads.is_empty() {
        input = input.pane(game_controllers::pane(gamepads));
    }
    let input = input.pane(printers::pane());
    SettingsWindow::new()
        .restoration(APP_ID)
        .account(account.initials, account.name, tr!("local-account"))
        .account_picture(picture)
        .sidebar_toggle(false)
        .sidebar_resizable(false)
        .suggestions(&["displays", "bluetooth", "menubar"])
        .group(connections)
        .group(system)
        .group(attention)
        .group(security)
        .group(accounts)
        .group(input)
}
