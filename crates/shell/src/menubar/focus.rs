use bk::extension::Runtime;
use freya_core::prelude::WritableUtils;
use limitless::client::focus::limitless_focus_v1::limitless_focus_surface_v1::{
    Event, LimitlessFocusSurfaceV1,
};
use wayland_client::{Connection, Dispatch, QueueHandle};

use crate::apps::FUSHI;
use crate::layer::{Followed, Shell, bar_over};

const FUSHI_MENU: &str = "/MenuBar/app";

#[derive(Clone, Default, PartialEq)]
pub struct MenuAddress {
    pub service: String,
    pub path: String,
}

#[derive(Clone, Default, PartialEq)]
pub struct GtkAddress {
    pub bus_name: String,
    pub app_menu: String,
    pub menubar: String,
    pub window: String,
    pub application: String,
}

impl MenuAddress {
    pub fn or_fushi(&self) -> MenuAddress {
        if self.service.is_empty() {
            MenuAddress {
                service: FUSHI.to_owned(),
                path: FUSHI_MENU.to_owned(),
            }
        } else {
            self.clone()
        }
    }
}

impl Dispatch<LimitlessFocusSurfaceV1, Shell> for Runtime {
    fn event(
        rt: &mut Self,
        focus: &LimitlessFocusSurfaceV1,
        event: Event,
        _: &Shell,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let Event::Bar { revealed } = event {
            if let Some((mut full_screen, mut windows)) = bar_over(rt, focus) {
                full_screen.set_if_modified(revealed == 1);
                windows.set_if_modified(revealed == 2);
                rt.ping.ping();
            }
            return;
        }
        let Some(followed) = rt.extension_mut::<Followed>() else {
            return;
        };
        match event {
            Event::GtkMenus {
                bus_name,
                app_menu_path,
                menubar_path,
                window_path,
                application_path,
            } => followed.gtk.set_if_modified(GtkAddress {
                bus_name,
                app_menu: app_menu_path,
                menubar: menubar_path,
                window: window_path,
                application: application_path,
            }),
            Event::Pid { pid } => followed.pid.set_if_modified(pid),
            Event::Menu { service, path } => followed.menu.set(MenuAddress { service, path }),
            _ => return,
        }
        rt.ping.ping();
    }
}
