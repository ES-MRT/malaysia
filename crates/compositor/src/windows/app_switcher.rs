use smithay::desktop::{PopupManager, layer_map_for_output};
use smithay::input::keyboard::{Keysym, ModifiersState, keysyms};
use smithay::utils::SERIAL_COUNTER;

use crate::shell_call::{
    ACTIVATE_APP, CANCEL_SWITCH, HIDE_APP, NEXT_APP, PREVIOUS_APP, QUIT_APP, ShellCall,
    TOGGLE_SEARCH,
};
use crate::state::State;
use crate::windows::frame::Window;
use crate::windows::hide::app_id_of;
use crate::windows::sheet::attached;

pub const KEYCODE_ABOVE_TAB: u32 = 49;

#[derive(Default)]
pub struct AppSwitcher {
    pub held: bool,
    pub app_chosen: bool,
}

pub fn switcher_call(
    modifiers: &ModifiersState,
    keysym: Keysym,
    keycode: u32,
) -> Option<&'static ShellCall> {
    match keysym.raw() {
        keysyms::KEY_Tab | keysyms::KEY_ISO_Left_Tab if modifiers.shift => Some(&PREVIOUS_APP),
        keysyms::KEY_Tab | keysyms::KEY_Right => Some(&NEXT_APP),
        keysyms::KEY_Left => Some(&PREVIOUS_APP),
        keysyms::KEY_Escape => Some(&CANCEL_SWITCH),
        keysyms::KEY_q | keysyms::KEY_Q => Some(&QUIT_APP),
        keysyms::KEY_h | keysyms::KEY_H => Some(&HIDE_APP),
        _ if keycode == KEYCODE_ABOVE_TAB => Some(&PREVIOUS_APP),
        _ => None,
    }
}

pub fn wrapped_step(from: usize, count: usize, backwards: bool) -> usize {
    match backwards {
        true => (from + count - 1) % count,
        false => (from + 1) % count,
    }
}

impl State {
    pub fn may_switch_apps(&self) -> bool {
        self.exclusive_surface()
            .is_none_or(|surface| self.is_search(&surface))
    }

    pub fn call_switcher(&mut self, call: &'static ShellCall) {
        if !self.app_switcher.held && self.exclusive_surface().is_some() {
            let _ = self.shell_calls.send((&TOGGLE_SEARCH, None));
        }
        if !self.app_switcher.held {
            self.close_menus();
        }
        let held = *call != CANCEL_SWITCH;
        self.app_switcher = AppSwitcher {
            held,
            app_chosen: held,
        };
        let _ = self.shell_calls.send((call, None));
    }

    pub fn close_menus(&self) {
        self.dismiss_popups();
        for output in self.outputs() {
            for layer in layer_map_for_output(output).layers() {
                for (popup, _) in PopupManager::popups_for_surface(layer.wl_surface()) {
                    let _ = PopupManager::dismiss_popup(layer.wl_surface(), &popup);
                }
            }
        }
    }

    pub fn finish_switch(&mut self) {
        if std::mem::take(&mut self.app_switcher.held) {
            let _ = self.shell_calls.send((&ACTIVATE_APP, None));
        }
    }

    pub fn cancel_switch(&mut self) {
        if self.app_switcher.held {
            self.call_switcher(&CANCEL_SWITCH);
        }
    }

    pub fn raise_app(&mut self, latest: &Window) -> Window {
        let windows = app_id_of(latest).map_or_else(Vec::new, |app_id| self.app_windows(&app_id));
        let shown = windows
            .iter()
            .map(|(entry, _)| *entry)
            .find(|entry| self.shown(*entry))
            .or_else(|| self.entry_holding(latest));
        let mut front = latest.clone();
        for (entry, window) in windows {
            if Some(entry) != shown {
                continue;
            }
            self.desktops[entry].raise_element(&window, false);
            if window.panel().is_none() && !attached(&window) {
                front = window;
            }
        }
        front
    }

    pub fn cycle_windows(&mut self, backwards: bool) {
        let Some(front) = self.active_window() else {
            return;
        };
        let app_id = app_id_of(&front);
        let entry = self
            .entry_holding(&front)
            .unwrap_or_else(|| self.pointed_current());
        let desktop = &self.desktops[entry];
        let next = self.window_beside(&front, backwards, |window| {
            desktop.element_location(window).is_some() && app_id_of(window) == app_id
        });
        if let Some(next) = next {
            self.close_menus();
            self.focus_window(&next, SERIAL_COUNTER.next_serial());
        }
    }

    pub fn toplevel_windows(&self) -> impl Iterator<Item = &Window> {
        self.xdg_shell_state
            .toplevel_surfaces()
            .iter()
            .filter_map(|toplevel| self.window_for_surface(toplevel.wl_surface()))
    }

    pub fn window_beside(
        &self,
        front: &Window,
        backwards: bool,
        among: impl Fn(&Window) -> bool,
    ) -> Option<Window> {
        let windows: Vec<&Window> = self
            .toplevel_windows()
            .filter(|window| window.panel().is_none() && !attached(window) && among(window))
            .collect();
        let at = windows.iter().position(|window| *window == front)?;
        Some(windows[wrapped_step(at, windows.len(), backwards)].clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn while_the_switcher_is_open_shift_tab_left_and_the_key_above_tab_go_back_and_other_keys_do_nothing()
     {
        let command = ModifiersState {
            logo: true,
            ..Default::default()
        };
        let command_shift = ModifiersState {
            shift: true,
            ..command
        };
        let call =
            |modifiers, keysym, keycode| switcher_call(&modifiers, Keysym::new(keysym), keycode);
        assert_eq!(call(command, keysyms::KEY_Tab, 23), Some(&NEXT_APP));
        assert_eq!(call(command, keysyms::KEY_Right, 114), Some(&NEXT_APP));
        assert_eq!(
            call(command_shift, keysyms::KEY_ISO_Left_Tab, 23),
            Some(&PREVIOUS_APP)
        );
        assert_eq!(call(command, keysyms::KEY_Left, 113), Some(&PREVIOUS_APP));
        assert_eq!(
            call(command, keysyms::KEY_masculine, KEYCODE_ABOVE_TAB),
            Some(&PREVIOUS_APP)
        );
        assert_eq!(call(command, keysyms::KEY_Escape, 9), Some(&CANCEL_SWITCH));
        assert_eq!(call(command, keysyms::KEY_Q, 24), Some(&QUIT_APP));
        assert_eq!(call(command, keysyms::KEY_h, 43), Some(&HIDE_APP));
        assert_eq!(call(command, keysyms::KEY_a, 38), None);
    }

    #[test]
    fn the_windows_of_an_app_wrap_at_both_ends() {
        assert_eq!(wrapped_step(0, 3, false), 1);
        assert_eq!(wrapped_step(2, 3, false), 0);
        assert_eq!(wrapped_step(0, 3, true), 2);
        assert_eq!(wrapped_step(0, 1, true), 0);
    }
}
