use smithay::backend::input::InputTime;
use smithay::utils::{IsAlive, Logical, Point, SERIAL_COUNTER};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::XdgToplevelSurfaceData;

use crate::state::State;
use crate::windows::frame::Window;
use crate::workspaces::desktops::send_changed_state;
use crate::workspaces::full_screen::is_full_screen;

pub struct Hidden {
    pub window: Window,
    pub entry: usize,
    location: Point<i32, Logical>,
}

pub fn app_id_of(window: &Window) -> Option<String> {
    let toplevel = window.toplevel()?;
    with_states(toplevel.wl_surface(), |states| {
        states
            .data_map
            .get::<XdgToplevelSurfaceData>()?
            .lock()
            .ok()?
            .app_id
            .clone()
    })
}

impl State {
    pub fn app_windows(&self, app_id: &str) -> Vec<(usize, Window)> {
        self.desktops
            .iter()
            .enumerate()
            .flat_map(|(entry, desktop)| desktop.elements().map(move |window| (entry, window)))
            .filter(|(_, window)| window.alive() && app_id_of(window).as_deref() == Some(app_id))
            .map(|(entry, window)| (entry, window.clone()))
            .collect()
    }

    pub fn hide_app(&mut self, app_id: &str) {
        for (entry, window) in self.app_windows(app_id) {
            if is_full_screen(&window) {
                continue;
            }
            let Some(location) = self.desktops[entry].element_location(&window) else {
                continue;
            };
            self.release_popups(&window);
            self.desktops[entry].unmap_elem(&window);
            self.by_surface
                .remove(window.toplevel().unwrap().wl_surface());
            window.set_activated(false);
            send_changed_state(&window);
            self.hidden.push(Hidden {
                window,
                entry,
                location,
            });
        }
        self.focus_top_window(SERIAL_COUNTER.next_serial());
        self.toplevels_changed = true;
        self.needs_redraw = true;
    }

    pub fn unhide(&mut self, window: &Window) {
        self.hidden.retain(|hidden| hidden.window.alive());
        let Some(app_id) = app_id_of(window) else {
            return;
        };
        let shown: Vec<Hidden> = self
            .hidden
            .extract_if(.., |hidden| {
                app_id_of(&hidden.window).as_deref() == Some(&app_id)
            })
            .collect();
        for hidden in shown {
            let entry = self.restored_entry(hidden.entry);
            let surface = hidden.window.toplevel().unwrap().wl_surface().clone();
            let window = hidden.window;
            self.desktops[entry].map_element(window.clone(), hidden.location, false);
            self.by_surface.insert(surface, window);
        }
        self.needs_redraw = true;
    }

    pub fn show_app_windows(&mut self, app_id: &str) {
        let hidden = self
            .hidden
            .iter()
            .find(|hidden| app_id_of(&hidden.window).as_deref() == Some(app_id))
            .map(|hidden| hidden.window.clone());
        if let Some(window) = hidden {
            self.unhide(&window);
        }
        let top = self
            .app_windows(app_id)
            .into_iter()
            .min_by_key(|(entry, _)| usize::from(*entry != self.current_desktop))
            .map(|(_, window)| window);
        if let Some(window) = top {
            self.open_expansion(Some(window), InputTime::now());
        }
    }
}
