use std::cell::{Cell, RefCell};
use std::iter::successors;
use std::sync::atomic::{AtomicBool, Ordering};

use ctappearance::menu::dark_ink_over;
use limitless::server::focus::limitless_focus_v1::limitless_focus_manager_v1::{
    self, LimitlessFocusManagerV1,
};
use limitless::server::focus::limitless_focus_v1::limitless_focus_surface_v1::{
    self, LimitlessFocusSurfaceV1, Part,
};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, DataInit, DisplayHandle, New, Resource, Weak};
use smithay::wayland::compositor::{Cacheable, SurfaceData, with_states};
use smithay::wayland::shell::xdg::XdgToplevelSurfaceData;
use smithay::wayland::{Dispatch2, GlobalDispatch2};

use crate::protocols::appmenu::MenuAddress;
use crate::protocols::gtk_shell::GtkMenus;
use crate::protocols::sibling;
use crate::state::State;

pub const VERSION: u32 = 11;

#[derive(Default)]
struct Followers {
    resources: RefCell<Vec<LimitlessFocusSurfaceV1>>,
    wallpaper: Cell<Option<u32>>,
    glass: Cell<Option<f32>>,
}

pub fn send_wallpaper(surface: &WlSurface, rgb: u32) {
    with_states(surface, |states| {
        let followers = states.data_map.get_or_insert(Followers::default);
        if followers.wallpaper.replace(Some(rgb)) != Some(rgb) {
            let mut resources = followers.resources.borrow_mut();
            resources.retain(Resource::is_alive);
            for resource in resources.iter() {
                resource.wallpaper(rgb);
            }
        }
    });
}

pub fn send_glass(states: &SurfaceData, luma: f32) {
    let Some(followers) = states.data_map.get::<Followers>() else {
        return;
    };
    let ink_flips = followers
        .glass
        .get()
        .is_none_or(|sent| dark_ink_over(sent) != dark_ink_over(luma));
    if !ink_flips {
        return;
    }
    followers.glass.set(Some(luma));
    let thousandths = (luma * ctdesign::THOUSANDTHS).round() as u32;
    let mut resources = followers.resources.borrow_mut();
    resources.retain(Resource::is_alive);
    for resource in resources.iter() {
        if resource.version() >= limitless_focus_surface_v1::EVT_GLASS_SINCE {
            resource.glass(thousandths);
        }
    }
}

pub fn sent_wallpaper(surface: &WlSurface) -> Option<u32> {
    with_states(surface, |states| {
        states.data_map.get::<Followers>()?.wallpaper.get()
    })
}

fn overlays(resource: &LimitlessFocusSurfaceV1) -> bool {
    resource
        .data::<FocusSurface>()
        .is_some_and(|focus| focus.overlay.load(Ordering::Relaxed))
}

pub fn follows_focus(surface: &WlSurface) -> bool {
    with_states(surface, |states| {
        states
            .data_map
            .get::<Followers>()
            .is_some_and(|followers| followers.resources.borrow().iter().any(Resource::is_alive))
    })
}

pub fn places_own_bar(surface: &WlSurface) -> bool {
    with_states(surface, |states| {
        states
            .data_map
            .get::<Followers>()
            .is_some_and(|followers| followers.resources.borrow().iter().any(overlays))
    })
}

fn moves_focus(resource: &LimitlessFocusSurfaceV1) -> bool {
    resource.is_alive() && resource.version() >= limitless_focus_surface_v1::EVT_MOVE_FOCUS_SINCE
}

pub fn can_move_focus(surface: &WlSurface) -> bool {
    with_states(surface, |states| {
        states
            .data_map
            .get::<Followers>()
            .is_some_and(|followers| followers.resources.borrow().iter().any(moves_focus))
    })
}

pub fn move_focus(surface: &WlSurface, part: Part) {
    with_states(surface, |states| {
        if let Some(followers) = states.data_map.get::<Followers>() {
            let resources = followers.resources.borrow();
            for resource in resources.iter().filter(|resource| moves_focus(resource)) {
                resource.move_focus(part);
            }
        }
    });
}

#[derive(Clone, Copy, Default)]
struct OwnBarTop(Option<i32>);

impl Cacheable for OwnBarTop {
    fn commit(&mut self, _dh: &DisplayHandle) -> Self {
        *self
    }

    fn merge_into(self, into: &mut Self, _dh: &DisplayHandle) {
        *into = self;
    }
}

pub fn own_bar_top(surface: &WlSurface) -> Option<i32> {
    with_states(surface, |states| {
        states.cached_state.get::<OwnBarTop>().current().0
    })
}

pub fn send_bar(surface: &WlSurface, revealed: bool, height: u32) {
    with_states(surface, |states| {
        let Some(followers) = states.data_map.get::<Followers>() else {
            return;
        };
        let mut resources = followers.resources.borrow_mut();
        resources.retain(Resource::is_alive);
        for resource in resources.iter() {
            if revealed && overlays(resource) {
                resource.bar_height(height);
            }
            resource.bar(u32::from(revealed));
        }
    });
}

#[derive(Clone, Default, PartialEq)]
struct Sent {
    menu: (String, String),
    gtk: [String; 5],
    pid: u32,
}

impl Sent {
    fn send(&self, follower: &LimitlessFocusSurfaceV1) {
        if follower.version() >= limitless_focus_surface_v1::EVT_PID_SINCE {
            let [bus_name, app_menu, menubar, window, application] = self.gtk.clone();
            follower.gtk_menus(bus_name, app_menu, menubar, window, application);
            follower.pid(self.pid);
        }
        follower.menu(self.menu.0.clone(), self.menu.1.clone());
    }
}

#[derive(Default)]
pub struct GlobalMenu {
    pub toplevel: Option<WlSurface>,
    sent: Sent,
    followers: Vec<LimitlessFocusSurfaceV1>,
}

fn parent(surface: &WlSurface) -> Option<WlSurface> {
    with_states(surface, |states| {
        let role = states.data_map.get::<XdgToplevelSurfaceData>()?;
        role.lock().unwrap().parent.clone()
    })
}

fn menu_address(surface: &WlSurface) -> Option<(String, String)> {
    with_states(surface, |states| {
        let menu = states.data_map.get::<MenuAddress>()?;
        Some(menu.address.borrow().clone()).filter(|(service, _)| !service.is_empty())
    })
}

fn gtk_menus(surface: &WlSurface) -> Option<[String; 5]> {
    with_states(surface, |states| {
        let menus = states.data_map.get::<GtkMenus>()?;
        Some(menus.address.borrow().clone()).filter(|[bus_name, ..]| !bus_name.is_empty())
    })
}

impl State {
    pub fn menus_followed(&mut self) -> bool {
        self.global_menu.followers.retain(Resource::is_alive);
        !self.global_menu.followers.is_empty()
    }

    pub fn send_shell_bar(&mut self) {
        self.global_menu.followers.retain(Resource::is_alive);
        for follower in &self.global_menu.followers {
            let surface = follower
                .data::<FocusSurface>()
                .and_then(|focus| focus.surface.upgrade().ok());
            let output = surface.and_then(|surface| self.layer_output(&surface));
            follower.bar(self.bar_over(output.as_ref()) as u32);
        }
    }

    pub fn send_menu(&mut self) {
        self.toplevels_changed = true;
        let toplevel = self.global_menu.toplevel.clone();
        let lineage = || successors(toplevel.clone(), parent).take_while(Resource::is_alive);
        let menu = lineage()
            .find_map(|surface| menu_address(&surface))
            .unwrap_or_default();
        let gtk = lineage()
            .find_map(|surface| gtk_menus(&surface))
            .unwrap_or_default();
        let pid = toplevel
            .and_then(|surface| surface.client())
            .and_then(|client| client.get_credentials(&self.display_handle).ok())
            .map_or(0, |credentials| credentials.pid as u32);
        let next = Sent { menu, gtk, pid };
        let GlobalMenu {
            sent, followers, ..
        } = &mut self.global_menu;
        if *sent != next {
            *sent = next;
            followers.retain(Resource::is_alive);
            for follower in followers.iter() {
                sent.send(follower);
            }
        }
    }
}

pub struct FocusManager;

struct FocusSurface {
    surface: Weak<WlSurface>,
    overlay: AtomicBool,
}

impl GlobalDispatch2<LimitlessFocusManagerV1, State> for FocusManager {
    fn bind(
        &self,
        _state: &mut State,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<LimitlessFocusManagerV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        data_init.init(resource, FocusManager);
    }
}

impl Dispatch2<LimitlessFocusManagerV1, State> for FocusManager {
    fn request(
        &self,
        state: &mut State,
        client: &Client,
        _resource: &LimitlessFocusManagerV1,
        request: limitless_focus_manager_v1::Request,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        if let limitless_focus_manager_v1::Request::GetFocusSurface { id, surface } = request {
            let resource = data_init.init(
                id,
                FocusSurface {
                    surface: surface.downgrade(),
                    overlay: AtomicBool::new(false),
                },
            );
            if resource.version() >= limitless_focus_surface_v1::EVT_MENU_SINCE
                && sibling::runs_sibling(client, dhandle, "malaysia-shell")
            {
                state.global_menu.sent.send(&resource);
                resource.bar(state.bar_over(state.layer_output(&surface).as_ref()) as u32);
                state.global_menu.followers.push(resource.clone());
            }
            if resource.version() >= limitless_focus_surface_v1::EVT_WALLPAPER_SINCE {
                with_states(&surface, |states| {
                    let followers = states.data_map.get_or_insert(Followers::default);
                    let mut resources = followers.resources.borrow_mut();
                    resources.retain(Resource::is_alive);
                    resources.push(resource);
                    followers.wallpaper.set(None);
                });
                state.retint_windows();
            }
        }
    }
}

impl Dispatch2<LimitlessFocusSurfaceV1, State> for FocusSurface {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        _resource: &LimitlessFocusSurfaceV1,
        request: limitless_focus_surface_v1::Request,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        match request {
            limitless_focus_surface_v1::Request::SetOverlay => {
                self.overlay.store(true, Ordering::Relaxed);
            }
            limitless_focus_surface_v1::Request::SetBarTop { top } => {
                if let Ok(surface) = self.surface.upgrade() {
                    with_states(&surface, |states| {
                        states.cached_state.get::<OwnBarTop>().pending().0 = Some(top);
                    });
                }
            }
            limitless_focus_surface_v1::Request::CloseWindow => {
                let surface = self.surface.upgrade().ok();
                let window =
                    surface.and_then(|surface| state.window_for_surface(&surface).cloned());
                if let Some(window) = window {
                    state.close_window(&window);
                }
            }
            limitless_focus_surface_v1::Request::ClickWallpaper => {
                let surface = self.surface.upgrade();
                if surface.is_ok_and(|surface| state.is_desktop_layer(&surface)) {
                    state.toggle_reveal();
                }
            }
            _ => {}
        }
    }
}
