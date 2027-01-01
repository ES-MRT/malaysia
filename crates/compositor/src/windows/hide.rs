use smithay::backend::input::InputTime;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State as ToplevelState;
use smithay::reexports::wayland_server::{Client, Resource};
use smithay::utils::{IsAlive, Logical, Point, SERIAL_COUNTER};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::{ToplevelSurface, XdgToplevelSurfaceData};

use crate::effects::{app_id, with_text};
use crate::protocols::toplevels::listed_windows;
use crate::security::pid_of;
use crate::state::State;
use crate::windows::frame::Window;
use crate::windows::sheet::sheet_parent;
use crate::workspaces::desktops::{send_changed_state, suspend};
use crate::workspaces::full_screen::is_full_screen;
use crate::xwayland;

pub struct Hidden {
    pub window: Window,
    pub entry: usize,
    location: Point<i32, Logical>,
}

impl Hidden {
    pub fn rescue(
        &mut self,
        rescued: impl Fn(&Window, Point<i32, Logical>) -> Option<Point<i32, Logical>>,
    ) {
        self.location = rescued(&self.window, self.location).unwrap_or(self.location);
    }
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

fn hides_with(window: &Window, app: &str) -> bool {
    match sheet_parent(window) {
        Some(parent) => with_text(&parent, app_id, |id| id == app) == Some(true),
        None => app_id_of(window).as_deref() == Some(app),
    }
}

pub fn name_unnamed(surface: &ToplevelSurface) {
    with_states(surface.wl_surface(), |states| {
        let Some(Ok(mut role)) = states
            .data_map
            .get::<XdgToplevelSurfaceData>()
            .map(|data| data.lock())
        else {
            return;
        };
        if role.app_id.as_deref().is_none_or(str::is_empty) {
            role.app_id = surface
                .wl_surface()
                .client()
                .and_then(|client| executable_of(&client));
        }
    });
}

pub fn executable_of(client: &Client) -> Option<String> {
    let pid = pid_of(client)?;
    let program = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    Some(unwrapped(program.file_name()?.to_str()?).to_owned())
}

pub fn command_of(window: &Window) -> Vec<String> {
    let client = window
        .toplevel()
        .and_then(|toplevel| toplevel.wl_surface().client());
    let pid = client
        .filter(|client| executable_of(client).is_some_and(|program| program != xwayland::BRIDGE))
        .and_then(|client| pid_of(&client));
    pid.and_then(|pid| std::fs::read(format!("/proc/{pid}/cmdline")).ok())
        .unwrap_or_default()
        .split(|byte| *byte == 0)
        .filter(|argument| !argument.is_empty())
        .map(|argument| String::from_utf8_lossy(argument).into_owned())
        .collect()
}

fn unwrapped(name: &str) -> &str {
    name.strip_prefix('.')
        .and_then(|name| name.strip_suffix("-wrapped"))
        .unwrap_or(name)
}

fn runs_without_windows(app_id: &str) -> bool {
    let dirs =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".to_owned());
    let home = std::env::var("XDG_DATA_HOME").ok().or_else(|| {
        let home = std::env::var("HOME").ok()?;
        Some(format!("{home}/.local/share"))
    });
    home.iter()
        .map(String::as_str)
        .chain(dirs.split(':'))
        .find_map(|dir| {
            std::fs::read_to_string(format!("{dir}/applications/{app_id}.desktop")).ok()
        })
        .is_some_and(|entry| stays_in_the_dock(&entry))
}

fn stays_in_the_dock(entry: &str) -> bool {
    !entry
        .lines()
        .take_while(|line| !line.starts_with("[Desktop Action"))
        .any(|line| line.replace(' ', "") == "NoDisplay=true")
}

impl State {
    pub fn close_window(&mut self, window: &Window) {
        let toplevel = window.toplevel().unwrap();
        let last = |app_id: &String| {
            listed_windows(&self.desktops, &self.minimized, &self.hidden)
                .all(|(_, other, _)| other == window || app_id_of(other).as_ref() != Some(app_id))
        };
        let kept = app_id_of(window)
            .filter(|_| toplevel.parent().is_none() && !window.close_blocked().get())
            .filter(last)
            .filter(|app_id| runs_without_windows(app_id));
        match kept {
            None => toplevel.send_close(),
            Some(_) if is_full_screen(window) => {
                self.leaving_to_close = Some(window.clone());
                self.request_leave_full_screen(toplevel);
            }
            Some(app_id) => self.hide_app(&app_id),
        }
    }

    pub fn app_windows(&self, app_id: &str) -> Vec<(usize, Window)> {
        self.desktops
            .iter()
            .enumerate()
            .flat_map(|(entry, desktop)| desktop.elements().map(move |window| (entry, window)))
            .filter(|(_, window)| window.alive() && hides_with(window, app_id))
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
            suspend(&window, &self.output);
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
            .extract_if(.., |hidden| hides_with(&hidden.window, &app_id))
            .collect();
        for hidden in shown {
            let entry = self.restored_entry(hidden.entry);
            let surface = hidden.window.toplevel().unwrap().wl_surface().clone();
            let window = hidden.window;
            window.toplevel().unwrap().with_pending_state(|state| {
                state.states.unset(ToplevelState::Suspended);
            });
            send_changed_state(&window);
            self.toplevels_changed = true;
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
            .min_by_key(|(entry, _)| usize::from(!self.shown(*entry)))
            .map(|(_, window)| window);
        if let Some(window) = top {
            self.open_expansion(Some(window), InputTime::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_app_the_dock_shows_keeps_running_without_windows() {
        assert!(stays_in_the_dock("[Desktop Entry]\nName=Editor\n"));
        assert!(!stays_in_the_dock("[Desktop Entry]\nNoDisplay=true\n"));
        assert!(stays_in_the_dock(
            "[Desktop Entry]\nName=Editor\n[Desktop Action new]\nNoDisplay=true\n"
        ));
    }

    #[test]
    fn a_nix_wrapped_program_is_named_as_the_program_it_wraps_and_others_keep_their_name() {
        assert_eq!(unwrapped(".featherpad-wrapped"), "featherpad");
        assert_eq!(unwrapped("qdbusviewer"), "qdbusviewer");
        assert_eq!(unwrapped(".hidden"), ".hidden");
    }
}
