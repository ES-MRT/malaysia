use std::sync::Mutex;

use bk::extension::Runtime;
use freya_core::prelude::State;
use limitless::client::expansion::limitless_expansion_v1::limitless_expansion_v1::LimitlessExpansionV1;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::{
    self, ZwlrForeignToplevelHandleV1,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::{
    self, ZwlrForeignToplevelManagerV1,
};

use crate::shared::base::apps::FUSHI;
use crate::shared::base::layer::{Followed, Shell};

const FUSHI_MENU: &str = "/MenuBar/app";

pub struct Title(Mutex<String>);

#[derive(Clone, PartialEq)]
pub struct Toplevel {
    handle: ZwlrForeignToplevelHandleV1,
    pub app_id: String,
    pub active: bool,
    pub minimized: bool,
    pub full_screen: bool,
    pub last_active: u32,
}

impl Toplevel {
    pub fn key(&self) -> String {
        format!("window {}", self.handle.id().protocol_id())
    }

    pub fn title(&self) -> String {
        self.handle
            .data::<Title>()
            .map(|title| title.0.lock().unwrap().clone())
            .unwrap_or_default()
    }

    pub fn activate(&self, seat: &WlSeat) {
        self.handle.activate(seat);
    }

    pub fn minimize(&self) {
        self.handle.set_minimized();
    }

    pub fn close(&self) {
        self.handle.close();
    }

    pub fn set_slot(&self, surface: &WlSurface, [x, y, width, height]: [i32; 4]) {
        self.handle.set_rectangle(surface, x, y, width, height);
    }
}

pub fn app_windows<'a>(
    toplevels: &'a [Toplevel],
    id: &'a str,
) -> impl Iterator<Item = &'a Toplevel> {
    toplevels
        .iter()
        .filter(move |toplevel| toplevel.app_id == id)
}

pub fn hide_app(toplevels: &[Toplevel], expansion: Option<&LimitlessExpansionV1>, id: &str) {
    match expansion {
        Some(expansion) => expansion.hide_app(id.to_owned()),
        None => app_windows(toplevels, id).for_each(Toplevel::minimize),
    }
}

pub fn hide_others(toplevels: &[Toplevel], expansion: Option<&LimitlessExpansionV1>, id: &str) {
    let mut others: Vec<&str> = toplevels
        .iter()
        .map(|toplevel| toplevel.app_id.as_str())
        .filter(|other| *other != id)
        .collect();
    others.sort_unstable();
    others.dedup();
    for other in others {
        hide_app(toplevels, expansion, other);
    }
}

fn update(rt: &mut Runtime, change: impl FnOnce(&mut Vec<Toplevel>)) {
    if let Some(followed) = rt.extension_mut::<Followed>() {
        let mut toplevels: State<Vec<Toplevel>> = followed.toplevels;
        change(&mut toplevels.write());
        rt.ping.ping();
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, Shell> for Runtime {
    fn event(
        rt: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        _: &Shell,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
            update(rt, |toplevels| {
                toplevels.push(Toplevel {
                    handle: toplevel,
                    app_id: String::new(),
                    active: false,
                    minimized: false,
                    full_screen: false,
                    last_active: 0,
                })
            });
        }
    }

    event_created_child!(Runtime, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, Title(Mutex::new(String::new()))),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, Title> for Runtime {
    fn event(
        rt: &mut Self,
        handle: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        title: &Title,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_foreign_toplevel_handle_v1::{Event, State as Flag};
        if let Event::Title { title: new } = event {
            *title.0.lock().unwrap() = new;
            let shown = rt.extension::<Followed>().is_some_and(|followed| {
                followed
                    .toplevels
                    .peek()
                    .iter()
                    .any(|known| known.handle == *handle && known.minimized)
            });
            if shown {
                update(rt, |_| {});
            }
            return;
        }
        if !matches!(
            event,
            Event::AppId { .. } | Event::State { .. } | Event::Closed
        ) {
            return;
        }
        update(rt, |toplevels| {
            let Some(index) = toplevels.iter().position(|known| known.handle == *handle) else {
                return;
            };
            match event {
                Event::AppId { app_id } => toplevels[index].app_id = app_id,
                Event::State { state } => {
                    let flags = state.as_chunks::<4>().0;
                    let active = flags.contains(&(Flag::Activated as u32).to_ne_bytes());
                    toplevels[index].minimized =
                        flags.contains(&(Flag::Minimized as u32).to_ne_bytes());
                    toplevels[index].full_screen =
                        flags.contains(&(Flag::Fullscreen as u32).to_ne_bytes());
                    toplevels[index].active = active;
                    if active {
                        let latest = toplevels.iter().map(|known| known.last_active).max();
                        toplevels[index].last_active = latest.unwrap_or(0) + 1;
                    }
                }
                Event::Closed => {
                    toplevels.remove(index);
                    handle.destroy();
                }
                _ => {}
            }
        });
    }
}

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
