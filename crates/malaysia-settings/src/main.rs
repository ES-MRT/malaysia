mod account;
mod bluetooth;
mod controls;
mod energy;
mod network;
mod wifi;
mod localize {
    bk::localize!();
}

use bk::app::{CLOSE_WINDOW, CommandGroup, CommandGroupPlacement, Commands, Launch};
use bk::patterns::settings::{PaneGroup, SEARCH, SettingsWindow};
use bk::prelude::*;
use bk::views::navigation::{GO_BACK, GO_FORWARD};
use ctdesign::SETTINGS;
use cursetools::bus::use_live;
use cursetools::power;

use crate::localize::tr;

const APP_ID: &str = "org.malaysia.Settings";

fn main() -> Result<(), RunError> {
    if let Ok(Launch::Forwarded) = bk::app::launch(APP_ID) {
        return Ok(());
    }
    Application::new(APP_ID)
        .name(tr!("system-settings"))
        .commands(commands())
        .window(tr!("system-settings"), settings_view)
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

fn settings_view() -> impl IntoElement {
    let account = use_hook(account::Account::read);
    let battery = use_hook(power::has_battery);
    let nm = use_live();
    let power = energy::Power {
        supply: use_live(),
        profiles: use_live(),
    };
    let group = PaneGroup::new(None)
        .pane(wifi::pane(nm))
        .pane(bluetooth::pane(use_live()))
        .pane(network::network_pane(nm))
        .pane(network::vpn_pane(nm))
        .pane(energy::pane(power, battery));
    SettingsWindow::new()
        .restoration(APP_ID)
        .account(account.initials, account.name, tr!("local-account"))
        .sidebar_toggle(false)
        .sidebar_resizable(false)
        .group(group)
}
