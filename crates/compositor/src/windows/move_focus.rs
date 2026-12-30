use config::Action;
use limitless::server::focus::limitless_focus_v1::limitless_focus_surface_v1::Part;
use smithay::desktop::{PopupManager, layer_map_for_output};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::SERIAL_COUNTER;
use smithay::wayland::shell::wlr_layer::Layer;

use crate::layers::{is_dock, shell_layer};
use crate::protocols::focus;
use crate::protocols::window_style::Panel;
use crate::state::State;
use crate::windows::app_switcher::wrapped_step;
use crate::windows::frame::Window;
use crate::windows::sheet::attached;
use crate::workspaces::desktops::send_changed_state;

impl State {
    pub fn may_move_focus(&self, shortcut: Action) -> bool {
        match shortcut {
            Action::FocusMenuBar | Action::FocusStatusMenus | Action::FocusWindow => {
                self.only_dock_has_keys()
            }
            Action::FocusFloatingWindow => {
                self.only_dock_has_keys() && self.floating_windows().next().is_some()
            }
            Action::FocusToolbar | Action::ContextualMenu => {
                self.focused_window().is_some_and(|window| {
                    focus::can_move_focus(window.toplevel().unwrap().wl_surface())
                })
            }
            _ => true,
        }
    }

    fn only_dock_has_keys(&self) -> bool {
        self.exclusive_surface().is_none_or(|surface| {
            self.shell_layer(&surface)
                .is_some_and(|layer| is_dock(&layer))
        })
    }

    fn focused_window(&self) -> Option<&Window> {
        let focus = self.seat.get_keyboard().unwrap().current_focus()?;
        self.window_for_surface(&focus)
    }

    fn floating_windows(&self) -> impl Iterator<Item = &Window> {
        self.toplevel_windows()
            .filter(|window| window.panel().is_some() && self.shows(window))
    }

    pub fn focus_part(&self, part: Part) {
        if let Some(window) = self.focused_window() {
            focus::move_focus(window.toplevel().unwrap().wl_surface(), part);
        }
    }

    pub fn focus_bar(&mut self, part: Part) {
        let active = self.active_output();
        let revealed = self.bar_display();
        let output = match self.shell_shown(&active).bar > 0.0 {
            true => active,
            false => revealed.clone(),
        };
        let bar = shell_layer(&layer_map_for_output(&output), Layer::Top, "menubar")
            .map(|bar| bar.wl_surface().clone())
            .filter(|bar| PopupManager::popups_for_surface(bar).next().is_none());
        let Some(bar) = bar else {
            return;
        };
        if output == revealed {
            self.reveal_bar();
        }
        self.take_keys_from_dock();
        self.close_menus();
        self.give_keys(bar.clone());
        focus::move_focus(&bar, part);
    }

    fn give_keys(&mut self, surface: WlSurface) {
        if let Some((_, after_popup)) = &mut self.popup_return_focus {
            *after_popup = Some(surface.clone());
        }
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.unset_grab(self);
        keyboard.set_focus(self, Some(surface), SERIAL_COUNTER.next_serial());
        self.needs_redraw = true;
    }

    pub fn focus_active_or_next_window(&mut self) {
        let next = match self.active_window() {
            Some(front)
                if self
                    .focused_window()
                    .is_some_and(|focused| *focused == front || attached(focused)) =>
            {
                self.window_beside(&front, false, |window| self.shows(window))
            }
            front => front.or_else(|| self.top_window()),
        };
        if let Some(next) = next {
            self.take_keys_from_dock();
            self.close_menus();
            self.focus_window(&next, SERIAL_COUNTER.next_serial());
        }
    }

    pub fn focus_floating_window(&mut self, backwards: bool) {
        let floating: Vec<&Window> = self.floating_windows().collect();
        let focused = self.focused_window();
        let next = match floating.iter().position(|window| Some(*window) == focused) {
            Some(at) => wrapped_step(at, floating.len(), backwards),
            None if backwards => floating.len() - 1,
            None => 0,
        };
        let next = floating[next].clone();
        self.take_keys_from_dock();
        self.close_menus();
        self.focus_window(&next, SERIAL_COUNTER.next_serial());
        if next
            .panel()
            .is_some_and(|panel| panel.contains(Panel::KeyOnlyIfNeeded))
        {
            next.set_activated(true);
            send_changed_state(&next);
            self.give_keys(next.toplevel().unwrap().wl_surface().clone());
        }
    }
}
