use std::cell::RefCell;
use std::sync::atomic::Ordering;

use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, DataInit, DisplayHandle, New, Resource, Weak};
use smithay::wayland::compositor::with_states;
use smithay::wayland::{Dispatch2, GlobalDispatch2};

use crate::state::{ClientState, State};
use generated::gtk_shell1::{self, Capability, GtkShell1};
use generated::gtk_surface1::{self, EdgeConstraint, GtkSurface1};

pub mod generated {
    pub mod __interfaces {
        use smithay::reexports::wayland_server::backend as wayland_backend;
        use smithay::reexports::wayland_server::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("../../protocols/gtk-shell.xml");
    }
    use self::__interfaces::*;
    use smithay::reexports::wayland_server;
    use smithay::reexports::wayland_server::protocol::*;
    wayland_scanner::generate_server_code!("../../protocols/gtk-shell.xml");
}

pub const VERSION: u32 = 4;

const FREE_EDGES: [EdgeConstraint; 4] = [
    EdgeConstraint::ResizableTop,
    EdgeConstraint::ResizableRight,
    EdgeConstraint::ResizableBottom,
    EdgeConstraint::ResizableLeft,
];

#[derive(Default)]
pub struct GtkMenus {
    pub address: RefCell<[String; 5]>,
    owner: RefCell<Option<Weak<GtkSurface1>>>,
}

pub struct GtkShell;

struct GtkSurface(WlSurface);

fn owns(surface: &WlSurface, gtk_surface: &GtkSurface1) -> bool {
    with_states(surface, |states| {
        states
            .data_map
            .get::<GtkMenus>()
            .is_some_and(|menus| *menus.owner.borrow() == Some(gtk_surface.downgrade()))
    })
}

fn set_address(state: &mut State, surface: &WlSurface, address: [String; 5]) {
    with_states(surface, |states| {
        *states
            .data_map
            .get_or_insert(GtkMenus::default)
            .address
            .borrow_mut() = address;
    });
    state.send_menu();
}

pub fn is_gtk(surface: &WlSurface) -> bool {
    surface.client().is_some_and(|client| {
        client
            .get_data::<ClientState>()
            .is_some_and(|data| data.gtk.load(Ordering::Relaxed))
    })
}

pub fn free_edges(surface: &WlSurface) {
    let gtk_surface = with_states(surface, |states| {
        states
            .data_map
            .get::<GtkMenus>()
            .and_then(|menus| menus.owner.borrow().as_ref()?.upgrade().ok())
    });
    if let Some(gtk_surface) = gtk_surface
        && gtk_surface.version() >= gtk_surface1::EVT_CONFIGURE_EDGES_SINCE
    {
        let edges = FREE_EDGES.map(|edge| (edge as u32).to_ne_bytes());
        gtk_surface.configure_edges(edges.concat());
    }
}

impl GlobalDispatch2<GtkShell1, State> for GtkShell {
    fn bind(
        &self,
        state: &mut State,
        _handle: &DisplayHandle,
        client: &Client,
        resource: New<GtkShell1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        if let Some(data) = client.get_data::<ClientState>() {
            data.gtk.store(true, Ordering::Relaxed);
        }
        let shell = data_init.init(resource, GtkShell);
        let menus = Capability::GlobalAppMenu as u32 | Capability::GlobalMenuBar as u32;
        shell.capabilities(if state.menus_followed() { menus } else { 0 });
    }
}

impl Dispatch2<GtkShell1, State> for GtkShell {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        _resource: &GtkShell1,
        request: gtk_shell1::Request,
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        if let gtk_shell1::Request::GetGtkSurface {
            gtk_surface,
            surface,
        } = request
            && surface.is_alive()
        {
            let gtk_surface = data_init.init(gtk_surface, GtkSurface(surface.clone()));
            with_states(&surface, |states| {
                let menus = states.data_map.get_or_insert(GtkMenus::default);
                menus.owner.replace(Some(gtk_surface.downgrade()));
            });
        }
    }
}

impl Dispatch2<GtkSurface1, State> for GtkSurface {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        resource: &GtkSurface1,
        request: gtk_surface1::Request,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        if !self.0.is_alive() || !owns(&self.0, resource) {
            return;
        }
        match request {
            gtk_surface1::Request::SetDbusProperties {
                app_menu_path,
                menubar_path,
                window_object_path,
                application_object_path,
                unique_bus_name,
                ..
            } => set_address(
                state,
                &self.0,
                [
                    unique_bus_name,
                    app_menu_path,
                    menubar_path,
                    window_object_path,
                    application_object_path,
                ]
                .map(Option::unwrap_or_default),
            ),
            gtk_surface1::Request::Release => set_address(state, &self.0, Default::default()),
            _ => {}
        }
    }
}
