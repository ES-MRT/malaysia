mod accessibility;
mod account;
mod appearance;
mod arrange;
mod assistant;
mod bluetooth;
mod collection;
mod controls;
mod crop;
mod desktop_dock;
mod displays;
mod energy;
mod freedesktop;
mod menu_bar;
mod network;
mod night_shift;
mod notifications;
mod wallpaper;
mod wifi;
mod localize {
    bk::localize!();
}

use bk::app::{CLOSE_WINDOW, CommandGroup, CommandGroupPlacement, Commands, Instance, Launch};
use bk::patterns::settings::{PaneGroup, SEARCH, SettingsWindow};
use bk::prelude::*;
use bk::views::navigation::{GO_BACK, GO_FORWARD};
use ctdesign::SETTINGS;
use cursetools::bus::use_live;
use cursetools::power;

use crate::localize::tr;

const APP_ID: &str = "org.malaysia.Settings";

fn main() -> Result<(), RunError> {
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
        .group(CommandGroup::replacing(
            Toolbar,
            vec![GO_BACK.item(true), GO_FORWARD.item(true), SEARCH.item(true)],
        ))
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
        .pane(accessibility::pane())
        .pane(appearance::pane())
        .pane(menu_bar::pane(battery))
        .pane(desktop_dock::pane())
        .pane(wallpaper::pane())
        .pane(displays::pane())
        .pane(assistant::pane());
    let attention = PaneGroup::new(None).pane(notifications::pane());
    SettingsWindow::new()
        .restoration(APP_ID)
        .account(account.initials, account.name, tr!("local-account"))
        .sidebar_toggle(false)
        .sidebar_resizable(false)
        .suggestions(&["displays", "bluetooth", "menubar"])
        .group(connections)
        .group(system)
        .group(attention)
}
