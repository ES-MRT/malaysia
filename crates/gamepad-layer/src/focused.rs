use std::sync::{Arc, Mutex};
use std::thread;

use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::{
    self, ZwlrForeignToplevelHandleV1,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::{
    self, ZwlrForeignToplevelManagerV1,
};

#[derive(Default)]
struct Windows {
    app_ids: Vec<(ZwlrForeignToplevelHandleV1, String)>,
    focused: Arc<Mutex<String>>,
}

pub fn follow() -> Arc<Mutex<String>> {
    let focused = Arc::new(Mutex::new(String::new()));
    let shared = focused.clone();
    thread::spawn(move || {
        let Ok(connection) = Connection::connect_to_env() else {
            return;
        };
        let mut queue = connection.new_event_queue();
        let handle = queue.handle();
        connection.display().get_registry(&handle, ());
        let mut windows = Windows {
            focused: shared,
            ..Windows::default()
        };
        while queue.blocking_dispatch(&mut windows).is_ok() {}
    });
    focused
}

impl Dispatch<WlRegistry, ()> for Windows {
    fn event(
        _: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = event
            && interface == ZwlrForeignToplevelManagerV1::interface().name
        {
            registry.bind::<ZwlrForeignToplevelManagerV1, _, _>(name, 3, handle, ());
        }
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for Windows {
    fn event(
        windows: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
            windows.app_ids.push((toplevel, String::new()));
        }
    }

    event_created_child!(Windows, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for Windows {
    fn event(
        windows: &mut Self,
        handle: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_foreign_toplevel_handle_v1::{Event, State};
        let Some(index) = windows
            .app_ids
            .iter()
            .position(|(known, _)| known == handle)
        else {
            return;
        };
        match event {
            Event::AppId { app_id } => windows.app_ids[index].1 = app_id,
            Event::State { state }
                if state
                    .as_chunks::<4>()
                    .0
                    .contains(&(State::Activated as u32).to_ne_bytes()) =>
            {
                if let Ok(mut focused) = windows.focused.lock() {
                    focused.clone_from(&windows.app_ids[index].1);
                }
            }
            Event::Closed => {
                windows.app_ids.remove(index);
                handle.destroy();
            }
            _ => {}
        }
    }
}
