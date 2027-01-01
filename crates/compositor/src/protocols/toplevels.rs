use std::iter::{once, successors};

use smithay::backend::input::InputTime;
use smithay::desktop::Space;
use smithay::reexports::wayland_protocols_wlr::foreign_toplevel::v1::server::zwlr_foreign_toplevel_handle_v1::{
    self, ZwlrForeignToplevelHandleV1,
};
use smithay::reexports::wayland_protocols_wlr::foreign_toplevel::v1::server::zwlr_foreign_toplevel_manager_v1::{
    self, ZwlrForeignToplevelManagerV1,
};
use smithay::reexports::wayland_server::{Client, DataInit, DisplayHandle, New, Resource};
use smithay::utils::{IsAlive, Rectangle, SERIAL_COUNTER};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::XdgToplevelSurfaceData;
use smithay::wayland::{Dispatch2, GlobalDispatch2};

use crate::protocols::sibling;
use crate::state::State;
use crate::windows::frame::Window;
use crate::windows::hide::Hidden;
use crate::windows::minimize::Minimized;
use crate::windows::sheet::{attached, system_window};
use crate::workspaces::expansion::of_app;
use crate::workspaces::full_screen::fills_screen;

pub const VERSION: u32 = 2;

pub struct Follower {
    manager: ZwlrForeignToplevelManagerV1,
    listed: Vec<Listed>,
}

struct Listed {
    window: Window,
    handle: ZwlrForeignToplevelHandleV1,
    app_id: String,
    title: String,
    states: States,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct States {
    active: bool,
    minimized: bool,
    full_screen: bool,
}

pub struct ToplevelManager;

struct ToplevelHandle(Window);

impl Follower {
    fn list(&mut self, display: &DisplayHandle, window: &Window, states: States) {
        let known = self
            .listed
            .iter()
            .position(|listed| listed.window == *window);
        let index = match known {
            Some(index) => index,
            None => {
                let Some(handle) = self.manager.client().and_then(|client| {
                    client
                        .create_resource::<ZwlrForeignToplevelHandleV1, _, State>(
                            display,
                            self.manager.version(),
                            ToplevelHandle(window.clone()),
                        )
                        .ok()
                }) else {
                    return;
                };
                self.manager.toplevel(&handle);
                self.listed.push(Listed {
                    window: window.clone(),
                    handle,
                    app_id: String::new(),
                    title: String::new(),
                    states: States::default(),
                });
                self.listed.len() - 1
            }
        };
        let listed = &mut self.listed[index];
        let (renamed, retitled) = with_states(window.toplevel().unwrap().wl_surface(), |states| {
            let role = states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .unwrap()
                .lock()
                .unwrap();
            let app_id = role.app_id.as_deref().unwrap_or_default();
            let renamed = listed.app_id != app_id;
            if renamed {
                listed.handle.app_id(app_id.to_owned());
                app_id.clone_into(&mut listed.app_id);
            }
            let title = role.title.as_deref().unwrap_or_default();
            let retitled = listed.title != title;
            if retitled {
                listed.handle.title(title.to_owned());
                title.clone_into(&mut listed.title);
            }
            (renamed, retitled)
        });
        let states_changed = listed.states != states;
        if states_changed {
            listed.states = states;
            listed.handle.state(state_bytes(states));
        }
        if known.is_none() || renamed || retitled || states_changed {
            listed.handle.done();
        }
    }
}

fn state_bytes(states: States) -> Vec<u8> {
    use zwlr_foreign_toplevel_handle_v1::State as Flag;
    [
        (states.active, Flag::Activated),
        (states.minimized, Flag::Minimized),
        (states.full_screen, Flag::Fullscreen),
    ]
    .into_iter()
    .filter(|(set, _)| *set)
    .flat_map(|(_, flag)| (flag as u32).to_ne_bytes())
    .collect()
}

fn app_window<T>(
    shown: Option<T>,
    parent: impl FnMut(&T) -> Option<T>,
    attached: impl FnOnce(&T) -> bool,
) -> Option<T> {
    successors(shown, parent)
        .last()
        .filter(|root| !attached(root))
}

pub fn listed_windows<'a>(
    desktops: &'a [Space<Window>],
    minimized: &'a [Minimized],
    hidden: &'a [Hidden],
) -> impl Iterator<Item = (usize, &'a Window, bool)> {
    desktops
        .iter()
        .enumerate()
        .flat_map(|(entry, desktop)| desktop.elements().map(move |window| (entry, window, false)))
        .filter(|(_, window, _)| !window.geometry().size.is_empty() && !attached(window))
        .chain(minimized.iter().flat_map(|minimized| {
            let tied = minimized.tied();
            let tied = tied.map(|window| (minimized.entry, window, false));
            once((minimized.entry, &minimized.window, true)).chain(tied)
        }))
        .chain(
            hidden
                .iter()
                .filter(|hidden| !attached(&hidden.window))
                .map(|hidden| (hidden.entry, &hidden.window, false)),
        )
        .filter(|(_, window, _)| window.alive() && !system_window(window))
}

impl State {
    pub fn active_window(&self) -> Option<Window> {
        app_window(
            self.global_menu.toplevel.clone(),
            |surface| self.window_for_surface(surface)?.toplevel()?.parent(),
            |surface| self.window_for_surface(surface).is_none_or(attached),
        )
        .and_then(|surface| self.window_for_surface(&surface).cloned())
    }

    pub fn refresh_toplevels(&mut self) {
        let active = self.active_window();
        self.asking_attention.retain(|window| {
            window.alive()
                && active
                    .as_ref()
                    .is_none_or(|active| !of_app(window, Some(active)))
        });
        let windows = || listed_windows(&self.desktops, &self.minimized, &self.hidden);
        let hidden = |listed: &Listed| {
            listed.window.alive()
                && self
                    .hidden_panels
                    .iter()
                    .any(|(window, ..)| *window == listed.window)
        };
        for follower in &mut self.toplevel_followers {
            follower.listed.retain(|listed| {
                let open =
                    hidden(listed) || windows().any(|(_, window, _)| *window == listed.window);
                if !open {
                    listed.handle.closed();
                }
                open
            });
            for (_, window, minimized) in windows() {
                follower.list(
                    &self.display_handle,
                    window,
                    States {
                        active: active.as_ref() == Some(window),
                        minimized,
                        full_screen: fills_screen(window),
                    },
                );
            }
        }
        let shown = self.desktops.iter().flat_map(Space::elements);
        let shown = shown.chain(self.minimized.iter().flat_map(Minimized::windows));
        let hidden = self.hidden.iter().map(|hidden| &hidden.window);
        self.nap.update(hidden, shown);
    }

    pub fn activate_toplevel(&mut self, window: &Window) {
        let time = InputTime::now();
        self.end_swipe(true, time);
        if self.expansion.open {
            return;
        }
        let app_chosen = std::mem::take(&mut self.app_switcher.app_chosen);
        if self.is_minimized(window) {
            self.restore(window);
            return;
        }
        self.unhide(window);
        let front = app_chosen.then(|| self.raise_app(window));
        let window = front.as_ref().unwrap_or(window);
        match self.entry_holding(window) {
            Some(_) if self.shows(window) => {
                self.focus_window(window, SERIAL_COUNTER.next_serial());
            }
            Some(entry) if self.dock.switch_on_activate => {
                self.desktops[entry].raise_element(window, false);
                self.bring_to_stage(window);
                let output = self.window_output(window);
                let entry = match self.dock.mru_spaces && !self.desktops_keep_their_numbers() {
                    true => self.bring_beside_current(&output, entry),
                    false => entry,
                };
                self.go_to_desktop_on(&output, entry, time);
            }
            Some(_) => {}
            None => {}
        }
    }
}

impl GlobalDispatch2<ZwlrForeignToplevelManagerV1, State> for ToplevelManager {
    fn bind(
        &self,
        state: &mut State,
        _handle: &DisplayHandle,
        client: &Client,
        resource: New<ZwlrForeignToplevelManagerV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        let manager = data_init.init(resource, ToplevelManager);
        if sibling::runs_sibling(client, "malaysia-shell") {
            state.toplevels_changed = true;
            state.toplevel_followers.push(Follower {
                manager,
                listed: Vec::new(),
            });
        }
    }
}

impl Dispatch2<ZwlrForeignToplevelManagerV1, State> for ToplevelManager {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        resource: &ZwlrForeignToplevelManagerV1,
        request: zwlr_foreign_toplevel_manager_v1::Request,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Request::Stop = request {
            state
                .toplevel_followers
                .retain(|follower| follower.manager != *resource);
            resource.finished();
        }
    }

    fn destroyed(
        &self,
        state: &mut State,
        _client: smithay::reexports::wayland_server::backend::ClientId,
        resource: &ZwlrForeignToplevelManagerV1,
    ) {
        state
            .toplevel_followers
            .retain(|follower| follower.manager != *resource);
    }
}

impl Dispatch2<ZwlrForeignToplevelHandleV1, State> for ToplevelHandle {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        _resource: &ZwlrForeignToplevelHandleV1,
        request: zwlr_foreign_toplevel_handle_v1::Request,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        use zwlr_foreign_toplevel_handle_v1::Request;
        match request {
            Request::Activate { .. } => state.activate_toplevel(&self.0),
            Request::SetMinimized => state.minimize(&self.0),
            Request::UnsetMinimized => state.restore(&self.0),
            Request::SetFullscreen { .. } => {
                if let Some(toplevel) = self.0.toplevel() {
                    state.request_full_screen(toplevel);
                }
            }
            Request::UnsetFullscreen => {
                if let Some(toplevel) = self.0.toplevel() {
                    state.request_leave_full_screen(toplevel);
                }
            }
            Request::Close => {
                if let Some(toplevel) = self.0.toplevel() {
                    state.unhide(&self.0);
                    toplevel.send_close();
                }
            }
            Request::SetRectangle {
                surface,
                x,
                y,
                width,
                height,
            } => {
                let slot = (width > 0 && height > 0).then(|| {
                    (
                        surface,
                        Rectangle::new((x, y).into(), (width, height).into()),
                    )
                });
                state.set_minimize_slot(&self.0, slot);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::app_window;

    #[test]
    fn a_sheet_over_a_sheet_counts_as_the_window_under_both_and_a_sheet_with_no_window_as_none() {
        let parent = |window: &u8| [None, Some(0), Some(1), None][usize::from(*window)];
        let attached = |window: &u8| *window != 0;
        assert_eq!(app_window(Some(2), parent, attached), Some(0));
        assert_eq!(app_window(Some(0), parent, attached), Some(0));
        assert_eq!(app_window(Some(3), parent, attached), None);
        assert_eq!(app_window(None, parent, attached), None);
    }
}
