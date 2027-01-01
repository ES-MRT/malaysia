use std::any::Any;
use std::io;
use std::time::Instant;

use config::{Action, SpaceLayout};
use limitless::server::arrange::limitless_arrange_v1::limitless_arrange_v1::Layout;
use limitless::server::focus::limitless_focus_v1::limitless_focus_surface_v1::Part;
use smithay::backend::input::{
    AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, GestureBeginEvent,
    GestureEndEvent, GesturePinchUpdateEvent as _, GestureSwipeUpdateEvent as _, InputBackend,
    InputEvent, InputTime, KeyState, KeyboardKeyEvent, MouseButton, PointerAxisEvent,
    PointerButtonEvent, PointerMotionEvent, Switch, SwitchState, SwitchToggleEvent,
};
use smithay::desktop::WindowSurfaceType;
use smithay::input::SeatHandler;
use smithay::input::dnd::DnDGrab;
use smithay::input::keyboard::{
    FilterResult, KeyboardSource, Keycode, Keysym, ModifiersState, keysyms,
};
use smithay::input::pointer::{
    AxisFrame, ButtonEvent, GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent,
    GesturePinchEndEvent, GesturePinchUpdateEvent, GestureSwipeBeginEvent, GestureSwipeEndEvent,
    GestureSwipeUpdateEvent, MotionEvent,
};
use smithay::reexports::input::event::gesture::{
    GestureEventCoordinates, GestureSwipeUpdateEvent as LibinputSwipeUpdate,
};
use smithay::reexports::input::{Device as InputDevice, DeviceCapability};
use smithay::reexports::wayland_server::protocol::{
    wl_data_source::WlDataSource, wl_surface::WlSurface,
};
use smithay::reexports::wayland_server::{Client, Resource};
use smithay::utils::{IsAlive, Logical, Point, Rectangle, SERIAL_COUNTER, Serial};
use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity, Layer};

use crate::assisted_keys::typed_by_hand;
use crate::keys::shortcut_keysym;
use crate::mouse_buttons::{model_of, mouse_button_of};
use crate::protocols::window_style::Panel;
use crate::screenshot::destination;
use crate::shell_call::{
    self, ACCESSIBILITY_SHORTCUTS, BRIGHTNESS_DOWN, BRIGHTNESS_UP, DO_NOT_DISTURB, FOCUS_DOCK,
    FORCE_QUIT, HIDE_FRONT_APP, HIDE_OTHER_APPS, KEYBOARD_BRIGHTNESS_DOWN, KEYBOARD_BRIGHTNESS_UP,
    LOG_OUT, MUTE, NEXT_APP, NEXT_TRACK, OPEN_SCREENSHOT, PLAY_PAUSE, PREVIOUS_APP, PREVIOUS_TRACK,
    QUIT_FRONT_APP, SAVE_REPLAY, SEARCH_HELP, SHOW_APPS, STAGE_MANAGER, ShellCall, ShellProgram,
    TOGGLE_DOCK_HIDING, TOGGLE_NOTIFICATION_CENTER, TOGGLE_SEARCH, VOLUME_DOWN, VOLUME_UP,
};
use crate::state::{Backend, State};
use crate::windows::app_switcher::switcher_call;
use crate::windows::frame::Window;
use crate::windows::mosaic::raise_tied;
use crate::windows::sheet::{
    self, child_below, floating_below, main_window, modal_child, under_foreign_sheet,
};
use crate::workspaces::axis;
use crate::workspaces::desktops::{Direction, send_changed_state};
use crate::workspaces::full_screen::nth_desktop;
use crate::workspaces::swipe::{self, Goal, Swipe};

const KEYCODE_1: u32 = 10;
const KEYCODE_0: u32 = 19;
pub const NOTCH: f64 = 15.0;

const SHELL_CALLS: [(Action, &ShellCall); 22] = [
    (Action::ToggleDockHiding, &TOGGLE_DOCK_HIDING),
    (Action::ShowApps, &SHOW_APPS),
    (Action::NotificationCenter, &TOGGLE_NOTIFICATION_CENTER),
    (Action::CaptureTool, &OPEN_SCREENSHOT),
    (Action::SaveReplay, &SAVE_REPLAY),
    (Action::DoNotDisturb, &DO_NOT_DISTURB),
    (Action::FocusDock, &FOCUS_DOCK),
    (Action::Search, &TOGGLE_SEARCH),
    (Action::Help, &SEARCH_HELP),
    (Action::HideApp, &HIDE_FRONT_APP),
    (Action::HideOthers, &HIDE_OTHER_APPS),
    (Action::QuitApp, &QUIT_FRONT_APP),
    (Action::BrightnessDown, &BRIGHTNESS_DOWN),
    (Action::BrightnessUp, &BRIGHTNESS_UP),
    (Action::KeyboardBrightnessDown, &KEYBOARD_BRIGHTNESS_DOWN),
    (Action::KeyboardBrightnessUp, &KEYBOARD_BRIGHTNESS_UP),
    (Action::PreviousTrack, &PREVIOUS_TRACK),
    (Action::PlayPause, &PLAY_PAUSE),
    (Action::NextTrack, &NEXT_TRACK),
    (Action::Mute, &MUTE),
    (Action::VolumeDown, &VOLUME_DOWN),
    (Action::VolumeUp, &VOLUME_UP),
];
const LAYOUTS: [(Action, Layout); 19] = [
    (Action::Zoom, Layout::Zoom),
    (Action::Fill, Layout::Fill),
    (Action::Center, Layout::Center),
    (Action::RestoreSize, Layout::Restore),
    (Action::TileLeft, Layout::Left),
    (Action::TileRight, Layout::Right),
    (Action::TileTop, Layout::Top),
    (Action::TileBottom, Layout::Bottom),
    (Action::TileTopLeft, Layout::TopLeft),
    (Action::TileTopRight, Layout::TopRight),
    (Action::TileBottomLeft, Layout::BottomLeft),
    (Action::TileBottomRight, Layout::BottomRight),
    (Action::TileLeftRight, Layout::LeftRight),
    (Action::TileRightLeft, Layout::RightLeft),
    (Action::TileTopBottom, Layout::TopBottom),
    (Action::TileBottomTop, Layout::BottomTop),
    (Action::TileQuarters, Layout::Quarters),
    (Action::SplitLeft, Layout::FullScreenLeft),
    (Action::SplitRight, Layout::FullScreenRight),
];

#[derive(Debug, PartialEq)]
pub enum KeyAction {
    Quit,
    SwitchVt(i32),
    GoToDesktop(usize),
    CloseExpansion,
    Preview,
    CancelDrag,
    CancelPick,
    FinishDictation,
    SwitchApp(&'static ShellCall),
    Shortcut(Action, bool),
    CancelSelection,
    ToggleWindowSelection,
}

fn captures(action: Action) -> bool {
    matches!(
        action,
        Action::SaveScreen
            | Action::CopyScreen
            | Action::SaveSelection
            | Action::CopySelection
            | Action::SaveWindow
            | Action::CopyWindow
            | Action::CaptureTool
            | Action::SaveReplay
    )
}

fn changes_hardware(action: Action) -> bool {
    action.works_while_locked() || matches!(action, Action::DoNotDisturb | Action::Sleep)
}

fn survives_inhibit(action: Action) -> bool {
    matches!(action, Action::LockScreen | Action::ForceQuit)
}

fn is_in_system_menu(action: Action) -> bool {
    matches!(
        action,
        Action::Help | Action::ForceQuit | Action::LockScreen | Action::LogOut | Action::LogOutNow
    )
}

fn works_over_lock_editor(action: Action) -> bool {
    action == Action::LockScreen
        || changes_hardware(action)
        || captures(action) && action != Action::CaptureTool
}

fn is_in_app_menu(action: Action) -> bool {
    matches!(
        action,
        Action::HideApp | Action::HideOthers | Action::QuitApp
    )
}

fn works_over_expansion(action: Action) -> bool {
    captures(action)
        || changes_hardware(action)
        || is_in_system_menu(action)
        || matches!(
            action,
            Action::MissionControl
                | Action::AppWindows
                | Action::PreviousSpace
                | Action::NextSpace
                | Action::Search
                | Action::PreviousInputSource
                | Action::NextInputSource
        )
}

fn fixed_action(modifiers: &ModifiersState, keysym: Keysym) -> Option<KeyAction> {
    match keysym.raw() {
        vt @ keysyms::KEY_XF86Switch_VT_1..=keysyms::KEY_XF86Switch_VT_12 => Some(
            KeyAction::SwitchVt((vt - keysyms::KEY_XF86Switch_VT_1 + 1) as i32),
        ),
        keysyms::KEY_BackSpace if modifiers.ctrl && modifiers.alt => Some(KeyAction::Quit),
        _ => None,
    }
}

fn expansion_action(modifiers: &ModifiersState, keysym: Keysym, keycode: u32) -> Option<KeyAction> {
    let control_only = modifiers.ctrl && !modifiers.alt && !modifiers.shift && !modifiers.logo;
    let unmodified = !modifiers.ctrl && !modifiers.alt && !modifiers.shift && !modifiers.logo;
    match keysym.raw() {
        keysyms::KEY_Escape => Some(KeyAction::CloseExpansion),
        _ if control_only && (KEYCODE_1..=KEYCODE_0).contains(&keycode) => {
            Some(KeyAction::GoToDesktop((keycode - KEYCODE_1 + 1) as usize))
        }
        keysyms::KEY_space if unmodified => Some(KeyAction::Preview),
        _ => None,
    }
}

fn key_action(
    modifiers: &ModifiersState,
    keysym: Keysym,
    keycode: u32,
    bound: Option<(Action, bool)>,
    expansion_open: bool,
) -> Option<KeyAction> {
    let bound = bound
        .filter(|(action, _)| !expansion_open || works_over_expansion(*action))
        .map(|(action, back)| KeyAction::Shortcut(action, back));
    fixed_action(modifiers, keysym)
        .or(bound)
        .or_else(|| expansion_action(modifiers, keysym, keycode).filter(|_| expansion_open))
}

pub fn scrolled<I: InputBackend>(event: &impl PointerAxisEvent<I>, axis: Axis) -> f64 {
    event
        .amount(axis)
        .unwrap_or_else(|| event.amount_v120(axis).unwrap_or(0.0) / 120.0 * NOTCH)
}

fn store_apart(store: fn(bool) -> io::Result<()>, on: bool) {
    std::thread::spawn(move || {
        if let Err(error) = store(on) {
            tracing::warn!(%error, "the setting was not stored");
        }
    });
}

impl State {
    pub fn release_keys(&mut self) {
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.release_source(self, KeyboardSource::Physical);
        self.suppressed_keys.clear();
        self.assisted_keys.forget();
        self.needs_redraw = true;
        self.forget_mouse_keys();
        self.cancel_switch();
    }

    pub fn may_run(&self, action: &KeyAction) -> bool {
        if self.agent.may_not_run(action) {
            return false;
        }
        let always = match action {
            KeyAction::SwitchVt(_) => true,
            KeyAction::Quit => !self.lock.locked(),
            _ => false,
        };
        let KeyAction::Shortcut(shortcut, _) = *action else {
            return always
                || !(self.lock.locked() || self.editing())
                    && (!self.expansion.open || self.exclusive_surface().is_none());
        };
        let over_search = self.expansion.open && self.exclusive_surface().is_some();
        let switches = matches!(shortcut, Action::SwitchApps | Action::NextWindow);
        let changes_source = matches!(
            shortcut,
            Action::PreviousInputSource | Action::NextInputSource
        );
        (!self.shortcuts_inhibited() || survives_inhibit(shortcut))
            && (!over_search
                || shortcut == Action::Search
                || captures(shortcut)
                || changes_hardware(shortcut))
            && (!self.lock.locked() || shortcut.works_while_locked())
            && (!switches || self.may_switch_apps())
            && self.may_move_focus(shortcut)
            && (!changes_source || self.keyboard.input_sources.len() > 1)
            && (!is_in_app_menu(shortcut) || self.exclusive_surface().is_none())
            && (!self.edits_lock() || works_over_lock_editor(shortcut))
            && (!self.edit_space.editing()
                || is_in_system_menu(shortcut)
                || captures(shortcut)
                || changes_hardware(shortcut))
    }

    fn open_shell(&mut self, program: ShellProgram, window: Option<&str>) {
        match window.and_then(|id| self.open_shell_window(id)) {
            Some(open) => self.activate_toplevel(&open),
            None => shell_call::open(self.lock.socket.clone(), program),
        }
    }

    pub fn run_shortcut(&mut self, shortcut: Action, back: bool, time: InputTime) {
        if shortcut == Action::Help {
            self.reveal_bar();
        }
        if let Some((_, call)) = SHELL_CALLS.iter().find(|(action, _)| *action == shortcut) {
            let _ = self.shell_calls.send((call, None));
            return;
        }
        if let Some((_, layout)) = LAYOUTS.iter().find(|(action, _)| *action == shortcut) {
            if !self.focus_beside(*layout) {
                self.arrange(*layout);
            }
            return;
        }
        let copies = matches!(
            shortcut,
            Action::CopyScreen | Action::CopySelection | Action::CopyWindow
        );
        match shortcut {
            Action::ForceQuit => self.open_shell(FORCE_QUIT, Some(sheet::FORCE_QUIT)),
            Action::AccessibilityShortcuts => self.open_shell(
                ACCESSIBILITY_SHORTCUTS,
                Some(sheet::ACCESSIBILITY_SHORTCUTS),
            ),
            Action::LogOut => self.open_shell(LOG_OUT, None),
            Action::LogOutNow => {
                if let Some(logind) = &self.lock.logind {
                    logind.log_out();
                }
            }
            Action::LockScreen => self.lock_session(),
            Action::MissionControl | Action::AppWindows if self.expansion.open => {
                self.close_expansion(None, time)
            }
            Action::MissionControl => self.open_expansion(None, time),
            Action::AppWindows => {
                if let Some(window) = self.top_window() {
                    self.open_expansion(Some(window), time);
                }
            }
            Action::ShowDesktop => self.toggle_reveal(),
            Action::ToggleStageManager => match self.stage.toggled() {
                Some(on) => store_apart(config::StageManager::store_enabled, on),
                None => self.open_shell(STAGE_MANAGER, Some(sheet::STAGE_MANAGER)),
            },
            Action::PreviousSpace | Action::NextSpace if self.expansion.app.is_some() => {}
            Action::PreviousSpace => self.switch_desktop(Direction::Left, time),
            Action::NextSpace => self.switch_desktop(Direction::Right, time),
            Action::Minimize => {
                if let Some(window) = self.top_window() {
                    self.minimize(&window);
                }
            }
            Action::FullScreen => self.toggle_full_screen(),
            Action::NextWindow => self.cycle_windows(back),
            Action::SwitchApps if back => self.call_switcher(&PREVIOUS_APP),
            Action::SwitchApps => self.call_switcher(&NEXT_APP),
            Action::SaveScreen | Action::CopyScreen => {
                self.take_screenshot(destination(copies), None)
            }
            Action::SaveSelection | Action::CopySelection => {
                self.start_selection(destination(copies))
            }
            Action::SaveWindow | Action::CopyWindow => {
                self.start_selection(destination(copies));
                self.toggle_window_selection();
            }
            Action::Sleep if self.keys.apple_keyboard => {
                _ = self.shell_calls.send((&DO_NOT_DISTURB, None))
            }
            Action::Sleep => {
                if let Some(logind) = &self.lock.logind {
                    logind.suspend();
                }
            }
            Action::PreviousInputSource => self.next_input_source(true),
            Action::NextInputSource => self.next_input_source(false),
            Action::Desktop(number) => self.go_to_nth_desktop(number, time),
            Action::ChangeTabFocus => store_apart(
                config::Keyboard::store_keyboard_navigation,
                !self.keyboard.keyboard_navigation,
            ),
            Action::KeyboardAccess => store_apart(
                config::Keyboard::store_keyboard_access,
                !self.keyboard.keyboard_access,
            ),
            Action::FocusMenuBar => self.focus_bar(Part::MenuBar),
            Action::FocusStatusMenus => self.focus_bar(Part::StatusMenus),
            Action::FocusWindow => self.focus_active_or_next_window(),
            Action::FocusFloatingWindow => self.focus_floating_window(back),
            Action::FocusToolbar => self.focus_part(Part::Toolbar),
            Action::ContextualMenu => self.focus_part(Part::ContextualMenu),
            Action::ToggleScreenZoom => self.toggle_zoom(),
            Action::ScreenZoomOut => self.zoom_by(-1.0),
            Action::ScreenZoomIn => self.zoom_by(1.0),
            _ => {}
        }
    }

    fn go_to_nth_desktop(&mut self, number: usize, time: InputTime) {
        if let Some(index) =
            nth_desktop(number, self.desktops.len(), |index| self.is_desktop(index))
        {
            self.go_to_desktop(index, time);
        }
    }

    pub fn press_key(
        &mut self,
        source: KeyboardSource,
        keycode: Keycode,
        key_state: KeyState,
        time: InputTime,
    ) {
        self.note_globe(keycode, key_state);
        self.keep_lock_focus();
        self.keep_answer_from_input_method();
        let serial = SERIAL_COUNTER.next_serial();
        let pressed = key_state == KeyState::Pressed;
        let action = self
            .seat
            .get_keyboard()
            .unwrap()
            .input_from_source(
                source,
                self,
                keycode,
                key_state,
                serial,
                time,
                |state, modifiers, handle| {
                    if !pressed {
                        if !(modifiers.logo || modifiers.ctrl || modifiers.alt) {
                            state.finish_switch();
                        }
                        return match state.suppressed_keys.iter().position(|key| *key == keycode) {
                            Some(index) => {
                                state.suppressed_keys.swap_remove(index);
                                FilterResult::Intercept(None)
                            }
                            None => FilterResult::Forward,
                        };
                    }
                    let keysym = shortcut_keysym(&handle);
                    let bound = state.bound_action(modifiers, keycode, &handle);
                    if state.app_switcher.held && !keysym.is_modifier_key() {
                        state.suppressed_keys.push(keycode);
                        let call = match bound {
                            Some((Action::SwitchApps, true)) => Some(&PREVIOUS_APP),
                            Some((Action::SwitchApps, false)) => Some(&NEXT_APP),
                            _ => switcher_call(modifiers, keysym, keycode.raw()),
                        };
                        return FilterResult::Intercept(call.map(KeyAction::SwitchApp));
                    }
                    let escape = keysym.raw() == keysyms::KEY_Escape;
                    let menu_open = state.layout_menu_open();
                    let action = if escape && state.pick.is_some() {
                        Some(KeyAction::CancelPick)
                    } else if escape && state.is_listening() {
                        Some(KeyAction::FinishDictation)
                    } else if escape && state.selection.is_some() {
                        Some(KeyAction::CancelSelection)
                    } else if keysym.raw() == keysyms::KEY_space && state.selection.is_some() {
                        Some(KeyAction::ToggleWindowSelection)
                    } else if escape && state.dragging() {
                        Some(KeyAction::CancelDrag)
                    } else {
                        key_action(
                            modifiers,
                            keysym,
                            keycode.raw(),
                            bound.filter(|(action, _)| !menu_open || works_over_expansion(*action)),
                            state.expansion.open && !menu_open,
                        )
                        .filter(|action| state.may_run(action))
                    };
                    match action {
                        Some(action) => {
                            state.suppressed_keys.push(keycode);
                            FilterResult::Intercept(Some(action))
                        }
                        None if state.composes(modifiers, handle.modified_sym()) => {
                            state.suppressed_keys.push(keycode);
                            FilterResult::Intercept(None)
                        }
                        None => {
                            state.follow_typing(modifiers, handle.modified_sym());
                            FilterResult::Forward
                        }
                    }
                },
            )
            .flatten();
        if action.is_some() {
            self.end_swipe(true, time);
        }
        match action {
            Some(KeyAction::Quit) => {
                tracing::info!("stopping: quit key");
                self.loop_signal.stop();
            }
            Some(KeyAction::SwitchVt(vt)) => {
                if let Backend::Drm(drm) = &mut self.backend {
                    drm.change_vt(vt);
                }
            }
            Some(KeyAction::GoToDesktop(_)) if self.expansion.app.is_some() => {}
            Some(KeyAction::GoToDesktop(number)) => self.go_to_nth_desktop(number, time),
            Some(KeyAction::CloseExpansion) => self.close_expansion(None, time),
            Some(KeyAction::Preview) => self.toggle_preview(),
            Some(KeyAction::CancelDrag) => {
                let pointer = self.seat.get_pointer().unwrap();
                pointer.unset_grab(self, serial, time);
            }
            Some(KeyAction::FinishDictation) => self.finish_dictation(),
            Some(KeyAction::CancelPick) => self.finish_pick(false),
            Some(KeyAction::SwitchApp(call)) => self.call_switcher(call),
            Some(KeyAction::Shortcut(shortcut, back)) => self.run_shortcut(shortcut, back, time),
            Some(KeyAction::CancelSelection) => self.finish_selection(None),
            Some(KeyAction::ToggleWindowSelection) => self.toggle_window_selection(),
            None => {}
        }
    }

    pub fn press_button(
        &mut self,
        button: Option<MouseButton>,
        code: u32,
        state: ButtonState,
        time: InputTime,
    ) {
        self.interrupt_typing();
        if self.selection.is_some() {
            let at = self.seat.get_pointer().unwrap().current_location();
            match state {
                ButtonState::Pressed => self.press_selection(at),
                ButtonState::Released => self.finish_selection(Some(at)),
            }
            return;
        }
        if let Some(pick) = &mut self.pick {
            if state == ButtonState::Pressed {
                pick.pressed = true;
                return;
            }
            if pick.pressed {
                self.finish_pick(true);
                return;
            }
        }
        let pointer = self.seat.get_pointer().unwrap();
        if self.editing()
            && state == ButtonState::Pressed
            && pointer.is_grabbed()
            && pointer.current_focus().is_none()
        {
            return;
        }
        let serial = SERIAL_COUNTER.next_serial();
        let expansion_open = self.expansion.open;
        let menu_open = self.layout_menu_open();
        if state == ButtonState::Pressed
            && !expansion_open
            && !pointer.is_grabbed()
            && !self.lock.locked()
        {
            self.move_pointer(pointer.current_location(), time);
            let seam = self
                .handle_under(pointer.current_location())
                .filter(|_| button == Some(MouseButton::Left));
            match self.shell_under(pointer.current_location()) {
                None if self.press_strip(pointer.current_location(), button) => {
                    if button != Some(MouseButton::Left) {
                        return;
                    }
                }
                None if seam.is_some() => self.press_handle(seam.unwrap(), code, serial),
                Some((layer, ..))
                    if layer.cached_state().keyboard_interactivity
                        == KeyboardInteractivity::Exclusive =>
                {
                    self.focus_keys(Some(layer.wl_surface().clone()), serial);
                }
                Some(_) => {}
                None => match self
                    .window_under(pointer.current_location())
                    .filter(|_| !self.expansion.revealed && !self.editing())
                    .map(|(window, origin)| {
                        let point = pointer.current_location() - origin.to_f64();
                        (window.clone(), window.part_at(point, &self.button_layout))
                    }) {
                    Some((window, _)) if self.press_inside(&window, button, code, serial) => {}
                    Some((window, Some(part))) if button == Some(MouseButton::Left) => {
                        self.press_frame(&window, part, code, time, serial)
                    }
                    Some((window, _)) => {
                        if button == Some(MouseButton::Left) {
                            self.remember_app_press(time);
                        }
                        self.focus_window(&window, serial)
                    }
                    None if self.editing() => {}
                    None if button == Some(MouseButton::Left)
                        && self.stage.enabled()
                        && self.is_desktop(self.pointed_current())
                        && self
                            .desktop_under(pointer.current_location(), WindowSurfaceType::ALL)
                            .is_none() =>
                    {
                        self.click_wallpaper()
                    }
                    None if self.is_desktop(self.pointed_current()) => self.clear_focus(serial),
                    None if button == Some(MouseButton::Left) => {
                        self.press_divider(code, time, serial)
                    }
                    None => {}
                },
            }
        }
        pointer.button(
            self,
            &ButtonEvent {
                button: code,
                state,
                serial,
                time,
            },
        );
        pointer.frame(self);
        if state == ButtonState::Released {
            self.lift_sticky_keys(time);
        }
        if state == ButtonState::Pressed {
            self.pointer_press = pointer
                .current_focus()
                .map(|focus| (serial, focus, Instant::now()));
        }
        if button == Some(MouseButton::Left) {
            if state == ButtonState::Released {
                self.release_strip();
                self.release_lights();
                self.track_frame(pointer.current_location());
            }
            let picking =
                expansion_open && state == ButtonState::Released && self.expansion.pressed;
            let on_overlay = self
                .shell_under(pointer.current_location())
                .is_some_and(|(layer, ..)| layer.layer() == Layer::Overlay);
            self.expansion.pressed =
                expansion_open && state == ButtonState::Pressed && !on_overlay && !menu_open;
            self.needs_redraw |= expansion_open;
            self.expansion.drag_origin = self.expansion.pressed.then(|| pointer.current_location());
            if picking {
                self.pick_in_expansion(time);
            }
        }
    }

    pub fn process_input_event<I: InputBackend + 'static>(&mut self, event: InputEvent<I>) {
        if self.takes_control_back(&event) {
            self.release_agent();
        }
        if !matches!(
            event,
            InputEvent::DeviceAdded { .. } | InputEvent::DeviceRemoved { .. }
        ) {
            self.note_activity();
        }
        match event {
            InputEvent::Keyboard { event, .. } => {
                if self.side_key(
                    &event.device(),
                    event.key_code(),
                    event.state(),
                    event.time(),
                ) {
                    return;
                }
                let source = self.follow_keyboard(&event.device());
                self.note_keyboard(&event.device());
                let Some(keycode) = self.remapped::<I>(event.key_code()) else {
                    return;
                };
                if typed_by_hand::<I>() {
                    self.hear_key(keycode, event.state(), event.time());
                } else {
                    self.press_key(source, keycode, event.state(), event.time());
                }
            }
            InputEvent::DeviceAdded { device } => {
                let Some(device) = (&device as &dyn Any).downcast_ref::<InputDevice>() else {
                    return;
                };
                if device.has_capability(DeviceCapability::Keyboard) {
                    self.note_side_keys(device);
                }
                if let Backend::Drm(drm) = &mut self.backend {
                    drm.add_input_device(device.clone());
                }
                self.refresh_mouse_hardware();
            }
            InputEvent::DeviceRemoved { device } => {
                let Some(device) = (&device as &dyn Any).downcast_ref::<InputDevice>() else {
                    return;
                };
                self.forget_device(device);
                if let Backend::Drm(drm) = &mut self.backend {
                    drm.remove_input_device(device);
                }
            }
            InputEvent::PointerMotion { event, .. } => {
                if self.holds_pointer((event.delta_x_unaccel(), event.delta_y_unaccel())) {
                    return;
                }
                self.shake
                    .observe(event.delta_x(), self.start_time.elapsed());
                self.move_pointer_by(event.delta(), event.delta_unaccel(), event.time());
            }
            InputEvent::PointerMotionAbsolute { event, .. } => {
                let Some(output_geometry) = self.output_geometry() else {
                    return;
                };
                let location =
                    event.position_transformed(output_geometry.size) + output_geometry.loc.to_f64();
                let pointer = self.seat.get_pointer().unwrap().current_location();
                self.shake
                    .observe(location.x - pointer.x, self.start_time.elapsed());
                self.move_pointer(location, event.time());
            }
            InputEvent::PointerButton { event, .. } => {
                self.forget_lone_keys();
                let model = model_of(&event.device());
                let pressed = event.button_code();
                if let Some(code) = self.mouse_button(model, pressed, event.state(), event.time()) {
                    self.press_button(mouse_button_of(code), code, event.state(), event.time());
                }
            }
            InputEvent::PointerAxis { event, .. } => {
                self.forget_lone_keys();
                if let Some(steps) = self.zoom_steps(&event) {
                    return self.zoom_by(steps);
                }
                let source = event.source();
                let model = model_of(&event.device()).filter(|_| source != AxisSource::Finger);
                let wheel = self.wheel(model);
                let speed = match (source, wheel) {
                    (AxisSource::Finger, _) => f64::from(self.trackpad.scroll_speed),
                    (_, Some(wheel)) => wheel.speed,
                    _ => f64::from(self.mouse.scroll_speed),
                };
                let mut frame = AxisFrame::new(event.time()).source(source);
                for axis in [Axis::Horizontal, Axis::Vertical] {
                    let mut v120 = event.amount_v120(axis);
                    let mut amount = scrolled(&event, axis);
                    if let (Some(wheel), Some(model)) = (wheel, model)
                        && amount != 0.0
                    {
                        let Some(turned) =
                            self.turn_wheel(wheel, model, axis, amount, v120, event.time())
                        else {
                            continue;
                        };
                        (amount, v120) = turned;
                    }
                    if amount != 0.0 {
                        frame = frame
                            .value(axis, amount * speed)
                            .relative_direction(axis, event.relative_direction(axis));
                        if let Some(discrete) = v120 {
                            let rest = &mut self.wheel_rest[axis as usize];
                            let steps = discrete * speed + *rest;
                            *rest = steps.fract();
                            frame = frame.v120(axis, steps as i32);
                        }
                    }
                    if source == AxisSource::Finger && event.amount(axis) == Some(0.0) {
                        frame = frame.stop(axis);
                    }
                }
                let pointer = self.seat.get_pointer().unwrap();
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            InputEvent::GestureSwipeBegin { event, .. } => {
                self.end_swipe(true, event.time());
                let wanted = swipe::fingers(&self.trackpad, self.expansion.strip.axis);
                let fingers = event.fingers();
                if !wanted.contains(&fingers) {
                    let begin = GestureSwipeBeginEvent {
                        serial: SERIAL_COUNTER.next_serial(),
                        time: event.time(),
                        fingers,
                    };
                    let pointer = self.seat.get_pointer().unwrap();
                    return pointer.gesture_swipe_begin(self, &begin);
                }
                self.swipe =
                    (!self.editing() && !self.lock.locked()).then(|| Swipe::with_fingers(fingers));
            }
            InputEvent::GestureSwipeUpdate { event, .. } => {
                let delta = (&event as &dyn Any)
                    .downcast_ref::<LibinputSwipeUpdate>()
                    .map_or_else(
                        || event.delta(),
                        |event| (event.dx_unaccelerated(), event.dy_unaccelerated()).into(),
                    );
                self.update_swipe(delta, event.time());
                let update = GestureSwipeUpdateEvent {
                    time: event.time(),
                    delta: event.delta(),
                };
                let pointer = self.seat.get_pointer().unwrap();
                pointer.gesture_swipe_update(self, &update);
            }
            InputEvent::GestureSwipeEnd { event, .. } => {
                self.end_swipe(event.cancelled(), event.time());
                let end = GestureSwipeEndEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: event.time(),
                    cancelled: event.cancelled(),
                };
                let pointer = self.seat.get_pointer().unwrap();
                pointer.gesture_swipe_end(self, &end);
            }
            InputEvent::GesturePinchBegin { event, .. } => {
                let begin = GesturePinchBeginEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: event.time(),
                    fingers: event.fingers(),
                };
                let pointer = self.seat.get_pointer().unwrap();
                pointer.gesture_pinch_begin(self, &begin);
            }
            InputEvent::GesturePinchUpdate { event, .. } => {
                let update = GesturePinchUpdateEvent {
                    time: event.time(),
                    delta: event.delta(),
                    scale: event.scale(),
                    rotation: event.rotation(),
                };
                let pointer = self.seat.get_pointer().unwrap();
                pointer.gesture_pinch_update(self, &update);
            }
            InputEvent::GesturePinchEnd { event, .. } => {
                let end = GesturePinchEndEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: event.time(),
                    cancelled: event.cancelled(),
                };
                let pointer = self.seat.get_pointer().unwrap();
                pointer.gesture_pinch_end(self, &end);
            }
            InputEvent::GestureHoldBegin { event, .. } => {
                let begin = GestureHoldBeginEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: event.time(),
                    fingers: event.fingers(),
                };
                let pointer = self.seat.get_pointer().unwrap();
                pointer.gesture_hold_begin(self, &begin);
            }
            InputEvent::GestureHoldEnd { event, .. } => {
                let end = GestureHoldEndEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: event.time(),
                    cancelled: event.cancelled(),
                };
                let pointer = self.seat.get_pointer().unwrap();
                pointer.gesture_hold_end(self, &end);
            }
            InputEvent::SwitchToggle { event } if event.switch() == Some(Switch::Lid) => {
                self.switch_lid(event.state() == SwitchState::On)
            }
            _ => {}
        }
    }

    fn update_swipe(&mut self, delta: Point<f64, Logical>, time: InputTime) {
        let Some(mut swipe) = self.swipe.take() else {
            return;
        };
        if swipe.goal.is_none() {
            let Some((axis, along)) = swipe.lock(delta) else {
                self.swipe = Some(swipe);
                return;
            };
            self.start_swipe(&mut swipe, axis, along, time);
        }
        if let Some(goal) = swipe.goal.filter(|goal| self.swipe_held(*goal)) {
            let progress = swipe.follow(delta, time.micros());
            self.hold_swipe(goal, progress);
            self.swipe = Some(swipe);
        }
    }

    fn start_swipe(&mut self, swipe: &mut Swipe, axis: axis::Axis, along: f64, time: InputTime) {
        let domains = self.expansion.strip.axis;
        let wanted = swipe::fingers(&self.trackpad, domains);
        let Some(goal) = swipe::goal(wanted, domains, swipe.fingers, axis) else {
            return;
        };
        let now = self.start_time.elapsed();
        let travel = match goal {
            Goal::Expansion if along > 0.0 && !self.expansion.open => {
                let progress = self.expansion.at(now).0;
                self.open_expansion(None, time);
                [progress, 0.0, 1.0]
            }
            Goal::Expansion if along < 0.0 && self.expansion.open => {
                [self.expansion.at(now).0, 1.0, 1.0]
            }
            Goal::Desktops
                if self.expansion.dragged.is_none()
                    && self.expansion.app.is_none()
                    && !self.seat.get_pointer().unwrap().is_grabbed() =>
            {
                self.wake_desktops();
                let output = self.pointed_output();
                let last = self.rank(output, self.desktops.len()) - 1;
                [
                    self.strip(output, now).0,
                    self.rank(output, self.current_on(output)) as f64,
                    last as f64,
                ]
            }
            Goal::Ribbon if !self.expansion.open => {
                let beside = match along > 0.0 {
                    true => Layout::Right,
                    false => Layout::Left,
                };
                if self.layout_on(&self.active_output()) == SpaceLayout::Ribbon {
                    self.focus_beside(beside);
                }
                return;
            }
            _ => return,
        };
        swipe.track((goal, axis), travel, time.micros());
        self.hold_swipe(goal, travel[0]);
    }

    fn swipe_held(&self, goal: Goal) -> bool {
        match goal {
            Goal::Expansion => self.expansion.held,
            Goal::Desktops => self.slide_held(),
            Goal::Ribbon => false,
        }
    }

    fn hold_swipe(&mut self, goal: Goal, progress: f64) {
        match goal {
            Goal::Expansion => self.hold_expansion(progress),
            Goal::Desktops => self.hold_slide(progress),
            Goal::Ribbon => {}
        }
    }

    pub fn end_swipe(&mut self, cancelled: bool, time: InputTime) {
        let Some(swipe) = self.swipe.take() else {
            return;
        };
        let Some(goal) = swipe.goal.filter(|goal| self.swipe_held(*goal)) else {
            return;
        };
        let (target, velocity) = swipe.release(cancelled, time.micros());
        match goal {
            Goal::Expansion => self.release_expansion(target > 0.5, velocity, time),
            Goal::Desktops => self.release_slide(target as usize, velocity, time),
            Goal::Ribbon => {}
        }
    }

    pub fn move_pointer(
        &mut self,
        location: Point<f64, Logical>,
        time: InputTime,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        let under = self
            .surface_under(location)
            .filter(|_| self.pick.is_none() && self.selection.is_none());
        let pointer = self.seat.get_pointer().unwrap();
        let from = pointer.current_location();
        pointer.motion(
            self,
            under.clone(),
            &MotionEvent {
                location,
                serial: SERIAL_COUNTER.next_serial(),
                time,
            },
        );
        pointer.frame(self);
        self.track_frame(location);
        if self.expansion.open {
            self.hover_expansion(location);
        }
        self.needs_redraw = true;
        self.track_bar(location);
        self.track_dock(location);
        self.track_strip(location);
        self.focus_crossed(from, location);
        under
    }

    pub fn refocus_pointer(&mut self) {
        let pointer = self.seat.get_pointer().unwrap();
        let location = pointer.current_location();
        let under = self.surface_under(location).map(|(surface, _)| surface);
        if pointer.current_focus() != under && !pointer.is_grabbed() {
            self.move_pointer(location, InputTime::now());
        }
    }

    fn dragging(&self) -> bool {
        self.seat
            .get_pointer()
            .unwrap()
            .with_grab(|_, grab| {
                grab.is::<DnDGrab<State, WlDataSource, WlSurface>>()
                    || grab.is::<DnDGrab<State, WlSurface, WlSurface>>()
            })
            .unwrap_or(false)
    }

    pub fn focus_window(&mut self, window: &Window, serial: Serial) {
        self.set_revealed(false);
        self.bring_to_stage(window);
        let panel = window.panel().unwrap_or(Panel::empty());
        let takes_focus = !panel.contains(Panel::KeyOnlyIfNeeded);
        if takes_focus {
            self.sync_hidden_panels(window.toplevel().unwrap().wl_surface().client());
        }
        let entry = self
            .entry_holding(window)
            .unwrap_or_else(|| self.pointed_current());
        if takes_focus {
            for other in self.shown_windows() {
                if self.entry_holding(other) != Some(entry) && other.set_activated(false) {
                    send_changed_state(other);
                }
            }
        }
        let desktop = &mut self.desktops[entry];
        raise_tied(desktop, window);
        let mut focused = window.clone();
        desktop.raise_element(&focused, takes_focus);
        while let Some(child) = child_below(desktop, &focused) {
            desktop.raise_element(&child, false);
        }
        while let Some(child) = modal_child(desktop, &focused) {
            desktop.raise_element(&child, takes_focus);
            focused = child;
        }
        if !panel.contains(Panel::Floating) {
            while let Some(floating) = floating_below(desktop, window) {
                desktop.raise_element(&floating, false);
            }
        }
        if !takes_focus {
            self.needs_redraw = true;
            return;
        }
        if let Some(main) = main_window(desktop) {
            main.set_activated(true);
        }
        for window in desktop.elements() {
            send_changed_state(window);
        }
        let surface = focused.toplevel().unwrap().wl_surface().clone();
        let exclusive = self.exclusive_surface();
        if exclusive.is_some() {
            self.show_menu_of(Some(&surface));
        }
        let keys = exclusive.unwrap_or(surface);
        if let Some((_, after_popup)) = &mut self.popup_return_focus {
            *after_popup = Some(keys.clone());
        }
        self.focus_keys(Some(keys), serial);
        self.needs_redraw = true;
    }

    pub fn clear_focus(&mut self, serial: Serial) {
        for window in self.shown_windows() {
            if window.set_activated(false) {
                send_changed_state(window);
            }
        }
        let layer = self.exclusive_surface().or_else(|| self.desktop_layer());
        self.sync_hidden_panels(layer.as_ref().and_then(Resource::client));
        let unfocused = layer.is_none();
        self.focus_keys(layer, serial);
        if unfocused {
            let seat = self.seat.clone();
            self.focus_changed(&seat, None);
        }
        self.needs_redraw = true;
    }

    fn sync_hidden_panels(&mut self, active: Option<Client>) {
        let away = |window: &Window| window.toplevel().unwrap().wl_surface().client() != active;
        for (window, desktop, location) in self
            .hidden_panels
            .extract_if(.., |(window, _, _)| window.alive() && !away(window))
        {
            window.on_commit();
            self.desktops[desktop].map_element(window.clone(), location, false);
            self.by_surface
                .insert(window.toplevel().unwrap().wl_surface().clone(), window);
        }
        self.hidden_panels.retain(|(window, _, _)| window.alive());
        for (index, desktop) in self.desktops.iter_mut().enumerate() {
            loop {
                let Some(window) = desktop
                    .elements()
                    .find(|window| {
                        window
                            .panel()
                            .is_some_and(|flags| flags.contains(Panel::HidesOnDeactivate))
                            && away(window)
                    })
                    .cloned()
                else {
                    break;
                };
                let location = desktop.element_location(&window).unwrap_or_default();
                desktop.unmap_elem(&window);
                self.by_surface
                    .remove(window.toplevel().unwrap().wl_surface());
                self.hidden_panels.push((window, index, location));
            }
        }
    }

    pub fn surface_under(
        &self,
        location: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        if self.lock.locked() {
            return self.lock_surface_under(location);
        }
        if let Some((_, surface, at)) = self.shell_under(location) {
            return Some((surface, at));
        }
        if self.expansion.open || self.editing() {
            return None;
        }
        if self.expansion.revealed {
            return self.desktop_under(location, WindowSurfaceType::ALL);
        }
        if self.strip_holds(location) {
            return None;
        }
        if let Some(popup) = self.desktop_under(location, WindowSurfaceType::POPUP) {
            return Some(popup);
        }
        if self.handle_under(location).is_some() {
            return None;
        }
        let Some((window, window_location)) = self.window_under(location) else {
            return self.desktop_under(
                location,
                WindowSurfaceType::TOPLEVEL | WindowSurfaceType::SUBSURFACE,
            );
        };
        if window
            .part_at(location - window_location.to_f64(), &self.button_layout)
            .is_some()
        {
            return None;
        }
        if under_foreign_sheet(&self.desktops[self.current_at(location)], window) {
            return None;
        }
        window
            .surface_under(location - window_location.to_f64(), WindowSurfaceType::ALL)
            .map(|(surface, surface_location)| {
                let at = (surface_location + window_location).to_f64();
                let screen = Rectangle::new(window_location, window.geometry().size);
                let within = self.point_in_whole_game(&surface, screen, location);
                (surface, within.map_or(at, |within| location - within))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(
        modifiers: ModifiersState,
        keysym: u32,
        bound: Option<Action>,
        expansion_open: bool,
    ) -> Option<KeyAction> {
        let bound = bound.map(|action| (action, false));
        key_action(&modifiers, Keysym::new(keysym), 0, bound, expansion_open)
    }

    #[test]
    fn only_lock_screen_and_force_quit_run_while_an_app_inhibits_the_shortcuts() {
        assert!(survives_inhibit(Action::LockScreen));
        assert!(survives_inhibit(Action::ForceQuit));
        assert!(!survives_inhibit(Action::LogOut));
        assert!(!survives_inhibit(Action::MissionControl));
        assert!(!survives_inhibit(Action::VolumeUp));
    }

    #[test]
    fn ctrl_alt_backspace_quits_before_any_shortcut_and_a_vt_key_switches_to_its_vt() {
        let none = ModifiersState::default();
        let ctrl_alt = ModifiersState {
            ctrl: true,
            alt: true,
            ..none
        };
        assert_eq!(
            action(
                ctrl_alt,
                keysyms::KEY_BackSpace,
                Some(Action::Minimize),
                false
            ),
            Some(KeyAction::Quit)
        );
        assert_eq!(action(none, keysyms::KEY_BackSpace, None, false), None);
        assert_eq!(
            action(none, keysyms::KEY_XF86Switch_VT_3, None, true),
            Some(KeyAction::SwitchVt(3))
        );
    }

    #[test]
    fn over_expansion_window_shortcuts_do_nothing_and_escape_space_and_ctrl_digits_are_its_own() {
        let none = ModifiersState::default();
        let shortcut = |action| Some(KeyAction::Shortcut(action, false));
        assert_eq!(
            action(none, keysyms::KEY_m, Some(Action::Minimize), false),
            shortcut(Action::Minimize)
        );
        assert_eq!(
            action(none, keysyms::KEY_m, Some(Action::Minimize), true),
            None
        );
        for kept in [
            Action::MissionControl,
            Action::NextSpace,
            Action::Search,
            Action::ForceQuit,
            Action::SaveScreen,
            Action::VolumeUp,
        ] {
            assert_eq!(
                action(none, keysyms::KEY_m, Some(kept), true),
                shortcut(kept)
            );
        }
        assert_eq!(
            action(none, keysyms::KEY_Escape, Some(Action::ForceQuit), true),
            shortcut(Action::ForceQuit)
        );
        assert_eq!(
            action(none, keysyms::KEY_Escape, None, true),
            Some(KeyAction::CloseExpansion)
        );
        assert_eq!(action(none, keysyms::KEY_Escape, None, false), None);
        assert_eq!(
            action(none, keysyms::KEY_space, None, true),
            Some(KeyAction::Preview)
        );
        let ctrl = ModifiersState { ctrl: true, ..none };
        assert_eq!(
            key_action(&ctrl, Keysym::new(keysyms::KEY_3), 12, None, true),
            Some(KeyAction::GoToDesktop(3))
        );
        assert_eq!(
            key_action(&ctrl, Keysym::new(keysyms::KEY_3), 12, None, false),
            None
        );
    }

    #[test]
    fn every_action_that_calls_the_shell_has_one_call() {
        for (index, (action, _)) in SHELL_CALLS.iter().enumerate() {
            assert!(
                SHELL_CALLS[..index]
                    .iter()
                    .all(|(other, _)| other != action),
                "{action:?}"
            );
        }
    }
}
