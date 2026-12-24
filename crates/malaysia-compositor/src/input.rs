use std::any::Any;

use smithay::backend::input::{
    AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, GestureBeginEvent,
    GestureEndEvent, GestureSwipeUpdateEvent, InputBackend, InputEvent, InputTime, KeyState,
    KeyboardKeyEvent, MouseButton, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
    Switch, SwitchState, SwitchToggleEvent,
};
use smithay::desktop::WindowSurfaceType;
use smithay::input::SeatHandler;
use smithay::input::dnd::DnDGrab;
use smithay::input::keyboard::{FilterResult, KeyboardSource, Keysym, ModifiersState, keysyms};
use smithay::input::pointer::{AxisFrame, ButtonEvent, MotionEvent};
use smithay::reexports::input::Device as InputDevice;
use smithay::reexports::input::event::gesture::{
    GestureEventCoordinates, GestureSwipeUpdateEvent as LibinputSwipeUpdate,
};
use smithay::reexports::wayland_server::protocol::{
    wl_data_source::WlDataSource, wl_surface::WlSurface,
};
use smithay::reexports::wayland_server::{Client, Resource};
use smithay::utils::{IsAlive, Logical, Point, SERIAL_COUNTER, Serial};
use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity, Layer};

use crate::keys::shortcut_keysym;
use crate::protocols::window_style::Panel;
use crate::screenshot::destination;
use crate::shell_call::{
    FOCUS_DOCK, FORCE_QUIT, HIDE_FRONT_APP, HIDE_OTHER_APPS, LOCK_SCREEN, LOG_OUT, LOG_OUT_NOW,
    NEXT_APP, PREVIOUS_APP, QUIT_FRONT_APP, SEARCH_HELP, ShellCall, TOGGLE_SEARCH,
};
use crate::state::{Backend, State};
use crate::windows::app_switcher::{KEYCODE_ABOVE_TAB, switcher_call};
use crate::windows::frame::Window;
use crate::windows::sheet::{child_below, floating_below, main_window, modal_child};
use crate::windows::tiling::{BOTTOM_TOP, LEFT_RIGHT, RIGHT_LEFT, TOP_BOTTOM, Tile};
use crate::workspaces::desktops::{Direction, send_changed_state};
use crate::workspaces::full_screen::nth_desktop;
use crate::workspaces::swipe::{self, Swipe};

const KEYCODE_1: u32 = 10;
const KEYCODE_0: u32 = 19;
const KEYCODE_3: u32 = 12;
const KEYCODE_4: u32 = 13;

#[derive(Debug, PartialEq)]
enum KeyAction {
    Quit,
    SwitchVt(i32),
    SwitchDesktop(Direction),
    GoToDesktop(usize),
    Tile(Tile),
    TileTogether(&'static [Tile]),
    RestoreTiled,
    Minimize,
    OpenExpansion,
    CloseExpansion,
    Preview,
    OpenAppExpose,
    ToggleFullScreen,
    Split(Direction),
    CancelDrag,
    CancelPick,
    ToggleSearch,
    SwitchApp(&'static ShellCall),
    CycleWindows { backwards: bool },
    RevealDesktop,
    FocusDock,
    SystemMenu(&'static ShellCall),
    AppMenu(&'static ShellCall),
    Screenshot { copy: bool },
    SelectScreenshot { copy: bool },
    CancelSelection,
    ToggleWindowSelection,
}

fn key_action(
    modifiers: &ModifiersState,
    keysym: Keysym,
    keycode: u32,
    expansion_open: bool,
) -> Option<KeyAction> {
    let control_only = modifiers.ctrl && !modifiers.alt && !modifiers.shift && !modifiers.logo;
    let control_super = modifiers.ctrl && modifiers.logo && !modifiers.alt && !modifiers.shift;
    let control_alt = modifiers.ctrl && modifiers.alt && !modifiers.shift && !modifiers.logo;
    let control_shift_super = modifiers.ctrl && modifiers.shift && modifiers.logo && !modifiers.alt;
    let super_only = modifiers.logo && !modifiers.ctrl && !modifiers.alt && !modifiers.shift;
    let alt_only = modifiers.alt && !modifiers.ctrl && !modifiers.shift && !modifiers.logo;
    let unmodified = !modifiers.ctrl && !modifiers.alt && !modifiers.shift && !modifiers.logo;
    let alt_super = modifiers.alt && modifiers.logo && !modifiers.ctrl && !modifiers.shift;
    let shift_super = modifiers.shift && modifiers.logo && !modifiers.ctrl && !modifiers.alt;
    let alt_shift_super = modifiers.alt && modifiers.shift && modifiers.logo && !modifiers.ctrl;
    match keycode {
        KEYCODE_3 if shift_super || control_shift_super => {
            return Some(KeyAction::Screenshot {
                copy: modifiers.ctrl,
            });
        }
        KEYCODE_4 if shift_super || control_shift_super => {
            return Some(KeyAction::SelectScreenshot {
                copy: modifiers.ctrl,
            });
        }
        _ => {}
    }
    match keysym.raw() {
        vt @ keysyms::KEY_XF86Switch_VT_1..=keysyms::KEY_XF86Switch_VT_12 => Some(
            KeyAction::SwitchVt((vt - keysyms::KEY_XF86Switch_VT_1 + 1) as i32),
        ),
        keysyms::KEY_BackSpace if modifiers.ctrl && modifiers.alt => Some(KeyAction::Quit),
        keysyms::KEY_Escape if alt_super => Some(KeyAction::SystemMenu(&FORCE_QUIT)),
        keysyms::KEY_q | keysyms::KEY_Q if control_super => {
            Some(KeyAction::SystemMenu(&LOCK_SCREEN))
        }
        keysyms::KEY_q | keysyms::KEY_Q if shift_super => Some(KeyAction::SystemMenu(&LOG_OUT)),
        keysyms::KEY_question if shift_super => Some(KeyAction::SystemMenu(&SEARCH_HELP)),
        keysyms::KEY_q | keysyms::KEY_Q if alt_shift_super => {
            Some(KeyAction::SystemMenu(&LOG_OUT_NOW))
        }
        keysyms::KEY_Up | keysyms::KEY_Down if control_only && expansion_open => {
            Some(KeyAction::CloseExpansion)
        }
        keysyms::KEY_Escape | keysyms::KEY_XF86LaunchA if expansion_open => {
            Some(KeyAction::CloseExpansion)
        }
        keysyms::KEY_Left if control_only => Some(KeyAction::SwitchDesktop(Direction::Left)),
        keysyms::KEY_Right if control_only => Some(KeyAction::SwitchDesktop(Direction::Right)),
        _ if control_only && expansion_open && (KEYCODE_1..=KEYCODE_0).contains(&keycode) => {
            Some(KeyAction::GoToDesktop((keycode - KEYCODE_1 + 1) as usize))
        }
        keysyms::KEY_space if unmodified && expansion_open => Some(KeyAction::Preview),
        keysyms::KEY_space if super_only => Some(KeyAction::ToggleSearch),
        _ if expansion_open => None,
        keysyms::KEY_h | keysyms::KEY_H if super_only => Some(KeyAction::AppMenu(&HIDE_FRONT_APP)),
        keysyms::KEY_h | keysyms::KEY_H if alt_super => Some(KeyAction::AppMenu(&HIDE_OTHER_APPS)),
        keysyms::KEY_q | keysyms::KEY_Q if super_only => Some(KeyAction::AppMenu(&QUIT_FRONT_APP)),
        keysyms::KEY_Tab if super_only => Some(KeyAction::SwitchApp(&NEXT_APP)),
        keysyms::KEY_Tab | keysyms::KEY_ISO_Left_Tab if shift_super => {
            Some(KeyAction::SwitchApp(&PREVIOUS_APP))
        }
        _ if keycode == KEYCODE_ABOVE_TAB && (super_only || shift_super) => {
            Some(KeyAction::CycleWindows {
                backwards: modifiers.shift,
            })
        }
        keysyms::KEY_Up if control_only => Some(KeyAction::OpenExpansion),
        keysyms::KEY_XF86LaunchA if unmodified => Some(KeyAction::OpenExpansion),
        keysyms::KEY_XF86LaunchA if alt_only => Some(KeyAction::RevealDesktop),
        keysyms::KEY_F11 if super_only => Some(KeyAction::RevealDesktop),
        keysyms::KEY_F3 if control_only => Some(KeyAction::FocusDock),
        keysyms::KEY_Down | keysyms::KEY_XF86LaunchA if control_only => {
            Some(KeyAction::OpenAppExpose)
        }
        keysyms::KEY_f | keysyms::KEY_F if control_super => Some(KeyAction::Tile(Tile::Fill)),
        keysyms::KEY_f | keysyms::KEY_F if control_alt => Some(KeyAction::ToggleFullScreen),
        keysyms::KEY_Left if control_alt => Some(KeyAction::Split(Direction::Left)),
        keysyms::KEY_Right if control_alt => Some(KeyAction::Split(Direction::Right)),
        keysyms::KEY_c | keysyms::KEY_C if control_super => Some(KeyAction::Tile(Tile::Center)),
        keysyms::KEY_Left if control_super => Some(KeyAction::Tile(Tile::Left)),
        keysyms::KEY_Right if control_super => Some(KeyAction::Tile(Tile::Right)),
        keysyms::KEY_Up if control_super => Some(KeyAction::Tile(Tile::Top)),
        keysyms::KEY_Down if control_super => Some(KeyAction::Tile(Tile::Bottom)),
        keysyms::KEY_r | keysyms::KEY_R if control_super => Some(KeyAction::RestoreTiled),
        keysyms::KEY_m | keysyms::KEY_M if super_only => Some(KeyAction::Minimize),
        keysyms::KEY_Left if control_shift_super => Some(KeyAction::TileTogether(LEFT_RIGHT)),
        keysyms::KEY_Right if control_shift_super => Some(KeyAction::TileTogether(RIGHT_LEFT)),
        keysyms::KEY_Up if control_shift_super => Some(KeyAction::TileTogether(TOP_BOTTOM)),
        keysyms::KEY_Down if control_shift_super => Some(KeyAction::TileTogether(BOTTOM_TOP)),
        _ => None,
    }
}

impl State {
    pub fn release_keys(&mut self) {
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.release_source(self, KeyboardSource::Physical);
        self.suppressed_keys.clear();
        self.cancel_switch();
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
                self.restore_keymap::<I>();
                self.keep_lock_focus();
                let serial = SERIAL_COUNTER.next_serial();
                let Some(keycode) = self.remapped::<I>(event.key_code()) else {
                    return;
                };
                let pressed = event.state() == KeyState::Pressed;
                let action = self
                    .seat
                    .get_keyboard()
                    .unwrap()
                    .input(
                        self,
                        keycode,
                        event.state(),
                        serial,
                        event.time(),
                        |state, modifiers, handle| {
                            if !pressed {
                                if !modifiers.logo {
                                    state.finish_switch();
                                }
                                return match state
                                    .suppressed_keys
                                    .iter()
                                    .position(|key| *key == keycode)
                                {
                                    Some(index) => {
                                        state.suppressed_keys.swap_remove(index);
                                        FilterResult::Intercept(None)
                                    }
                                    None => FilterResult::Forward,
                                };
                            }
                            let keysym = shortcut_keysym(&handle);
                            if state.app_switcher.held && !keysym.is_modifier_key() {
                                state.suppressed_keys.push(keycode);
                                let call = switcher_call(modifiers, keysym, keycode.raw());
                                return FilterResult::Intercept(call.map(KeyAction::SwitchApp));
                            }
                            let escape = keysym.raw() == keysyms::KEY_Escape;
                            let action = if escape && state.pick.is_some() {
                                Some(KeyAction::CancelPick)
                            } else if escape && state.selection.is_some() {
                                Some(KeyAction::CancelSelection)
                            } else if keysym.raw() == keysyms::KEY_space
                                && state.selection.is_some()
                            {
                                Some(KeyAction::ToggleWindowSelection)
                            } else if escape && state.dragging() {
                                Some(KeyAction::CancelDrag)
                            } else {
                                key_action(modifiers, keysym, keycode.raw(), state.expansion.open)
                                    .filter(|action| {
                                        !state.expansion.open
                                            || state.exclusive_layer().is_none()
                                            || matches!(
                                                action,
                                                KeyAction::ToggleSearch
                                                    | KeyAction::Quit
                                                    | KeyAction::SwitchVt(_)
                                                    | KeyAction::Screenshot { .. }
                                                    | KeyAction::SelectScreenshot { .. }
                                            )
                                    })
                                    .filter(|action| {
                                        !state.lock.locked()
                                            || matches!(action, KeyAction::SwitchVt(_))
                                    })
                                    .filter(|action| {
                                        !matches!(
                                            action,
                                            KeyAction::SwitchApp(_)
                                                | KeyAction::CycleWindows { .. }
                                        ) || state.may_switch_apps()
                                    })
                                    .filter(|action| {
                                        !matches!(action, KeyAction::AppMenu(_))
                                            || state.exclusive_layer().is_none()
                                    })
                                    .filter(|action| {
                                        !state.edit_space.editing
                                            || matches!(
                                                action,
                                                KeyAction::Quit
                                                    | KeyAction::SwitchVt(_)
                                                    | KeyAction::SystemMenu(_)
                                                    | KeyAction::Screenshot { .. }
                                                    | KeyAction::SelectScreenshot { .. }
                                            )
                                    })
                            };
                            match action {
                                Some(action) => {
                                    state.suppressed_keys.push(keycode);
                                    FilterResult::Intercept(Some(action))
                                }
                                None => FilterResult::Forward,
                            }
                        },
                    )
                    .flatten();
                if action.is_some() {
                    self.end_swipe(true, event.time());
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
                    Some(KeyAction::SwitchDesktop(_) | KeyAction::GoToDesktop(_))
                        if self.expansion.app.is_some() => {}
                    Some(KeyAction::SwitchDesktop(direction)) => {
                        self.switch_desktop(direction, event.time())
                    }
                    Some(KeyAction::GoToDesktop(number)) => {
                        if let Some(index) =
                            nth_desktop(number, self.desktops.len(), |index| self.is_desktop(index))
                        {
                            self.go_to_desktop(index, event.time());
                        }
                    }
                    Some(KeyAction::Tile(tile)) => self.tile(tile),
                    Some(KeyAction::TileTogether(tiles)) => self.tile_together(tiles),
                    Some(KeyAction::RestoreTiled) => self.restore_tiled(),
                    Some(KeyAction::Minimize) => {
                        if let Some(window) = self.top_window() {
                            self.minimize(&window);
                        }
                    }
                    Some(KeyAction::OpenExpansion) => self.open_expansion(None, event.time()),
                    Some(KeyAction::CloseExpansion) => self.close_expansion(None, event.time()),
                    Some(KeyAction::Preview) => self.toggle_preview(),
                    Some(KeyAction::OpenAppExpose) => {
                        if let Some(window) = self.top_window() {
                            self.open_expansion(Some(window), event.time());
                        }
                    }
                    Some(KeyAction::ToggleFullScreen) => self.toggle_full_screen(),
                    Some(KeyAction::Split(side)) => self.request_split(side),
                    Some(KeyAction::CancelDrag) => {
                        let pointer = self.seat.get_pointer().unwrap();
                        pointer.unset_grab(self, serial, event.time());
                    }
                    Some(KeyAction::CancelPick) => self.finish_pick(false),
                    Some(KeyAction::RevealDesktop) => self.toggle_reveal(),
                    Some(KeyAction::FocusDock) => _ = self.shell_calls.send(&FOCUS_DOCK),
                    Some(KeyAction::ToggleSearch) => _ = self.shell_calls.send(&TOGGLE_SEARCH),
                    Some(KeyAction::SwitchApp(call)) => self.call_switcher(call),
                    Some(KeyAction::CycleWindows { backwards }) => self.cycle_windows(backwards),
                    Some(KeyAction::SystemMenu(call) | KeyAction::AppMenu(call)) => {
                        _ = self.shell_calls.send(call)
                    }
                    Some(KeyAction::Screenshot { copy }) => {
                        self.take_screenshot(destination(copy), None)
                    }
                    Some(KeyAction::SelectScreenshot { copy }) => {
                        self.start_selection(destination(copy))
                    }
                    Some(KeyAction::CancelSelection) => self.finish_selection(None),
                    Some(KeyAction::ToggleWindowSelection) => self.toggle_window_selection(),
                    None => {}
                }
            }
            InputEvent::DeviceAdded { device } => {
                if let (Backend::Drm(drm), Some(device)) = (
                    &mut self.backend,
                    (&device as &dyn Any).downcast_ref::<InputDevice>(),
                ) {
                    drm.add_input_device(device.clone());
                }
            }
            InputEvent::DeviceRemoved { device } => {
                if let (Backend::Drm(drm), Some(device)) = (
                    &mut self.backend,
                    (&device as &dyn Any).downcast_ref::<InputDevice>(),
                ) {
                    drm.remove_input_device(device);
                }
            }
            InputEvent::PointerMotion { event, .. } => {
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
                if self.selection.is_some() {
                    let at = self.seat.get_pointer().unwrap().current_location();
                    match event.state() {
                        ButtonState::Pressed => self.press_selection(at),
                        ButtonState::Released => self.finish_selection(Some(at)),
                    }
                    return;
                }
                if let Some(pick) = &mut self.pick {
                    if event.state() == ButtonState::Pressed {
                        pick.pressed = true;
                        return;
                    }
                    if pick.pressed {
                        self.finish_pick(true);
                        return;
                    }
                }
                let pointer = self.seat.get_pointer().unwrap();
                if self.edit_space.editing
                    && event.state() == ButtonState::Pressed
                    && pointer.is_grabbed()
                    && pointer.current_focus().is_none()
                {
                    return;
                }
                let serial = SERIAL_COUNTER.next_serial();
                let state = event.state();
                let expansion_open = self.expansion.open;
                if state == ButtonState::Pressed
                    && !expansion_open
                    && !pointer.is_grabbed()
                    && !self.lock.locked()
                {
                    self.move_pointer(pointer.current_location(), event.time());
                    match self.shell_under(pointer.current_location()) {
                        Some((layer, ..))
                            if layer.cached_state().keyboard_interactivity
                                == KeyboardInteractivity::Exclusive =>
                        {
                            let keyboard = self.seat.get_keyboard().unwrap();
                            keyboard.set_focus(self, Some(layer.wl_surface().clone()), serial);
                        }
                        Some(_) => {}
                        None => match self.desktops[self.current_desktop]
                            .element_under(pointer.current_location())
                            .filter(|_| !self.expansion.revealed && !self.edit_space.editing)
                            .map(|(window, origin)| {
                                let point = pointer.current_location() - origin.to_f64();
                                (window.clone(), window.part_at(point, &self.button_layout))
                            }) {
                            Some((window, Some(part)))
                                if event.button() == Some(MouseButton::Left) =>
                            {
                                self.press_frame(
                                    &window,
                                    part,
                                    event.button_code(),
                                    event.time(),
                                    serial,
                                )
                            }
                            Some((window, _)) => {
                                if event.button() == Some(MouseButton::Left) {
                                    self.remember_app_press(event.time());
                                }
                                self.focus_window(&window, serial)
                            }
                            None if self.edit_space.editing => {}
                            None if self.is_desktop(self.current_desktop) => {
                                self.clear_focus(serial)
                            }
                            None if event.button() == Some(MouseButton::Left) => {
                                self.press_divider(event.button_code(), event.time(), serial)
                            }
                            None => {}
                        },
                    }
                }
                pointer.button(
                    self,
                    &ButtonEvent {
                        button: event.button_code(),
                        state,
                        serial,
                        time: event.time(),
                    },
                );
                pointer.frame(self);
                if state == ButtonState::Pressed {
                    self.pointer_press = pointer.current_focus().map(|focus| (serial, focus));
                }
                if event.button() == Some(MouseButton::Left) {
                    if state == ButtonState::Released {
                        self.release_lights();
                    }
                    let picking =
                        expansion_open && state == ButtonState::Released && self.expansion.pressed;
                    let on_overlay = self
                        .shell_under(pointer.current_location())
                        .is_some_and(|(layer, ..)| layer.layer() == Layer::Overlay);
                    self.expansion.pressed =
                        expansion_open && state == ButtonState::Pressed && !on_overlay;
                    self.needs_redraw |= expansion_open;
                    self.expansion.drag_origin =
                        self.expansion.pressed.then(|| pointer.current_location());
                    if picking {
                        self.pick_in_expansion(event.time());
                    }
                }
            }
            InputEvent::PointerAxis { event, .. } => {
                let source = event.source();
                let speed = f64::from(match source {
                    AxisSource::Finger => self.trackpad.scroll_speed,
                    _ => self.mouse.scroll_speed,
                });
                let mut frame = AxisFrame::new(event.time()).source(source);
                for axis in [Axis::Horizontal, Axis::Vertical] {
                    let v120 = event.amount_v120(axis);
                    let amount = event
                        .amount(axis)
                        .unwrap_or_else(|| v120.unwrap_or(0.0) * 15.0 / 120.0);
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
                self.swipe = (!self.edit_space.editing && !self.lock.locked())
                    .then(|| Swipe::with_fingers(event.fingers()));
            }
            InputEvent::GestureSwipeUpdate { event, .. } => {
                let delta = (&event as &dyn Any)
                    .downcast_ref::<LibinputSwipeUpdate>()
                    .map_or_else(
                        || event.delta(),
                        |event| (event.dx_unaccelerated(), event.dy_unaccelerated()).into(),
                    );
                self.update_swipe(delta, event.time());
            }
            InputEvent::GestureSwipeEnd { event, .. } => {
                self.end_swipe(event.cancelled(), event.time())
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
        if swipe.axis.is_none() {
            let Some((axis, along)) = swipe.lock(delta) else {
                self.swipe = Some(swipe);
                return;
            };
            self.start_swipe(&mut swipe, axis, along, time);
        }
        if let Some(axis) = swipe.axis.filter(|axis| self.swipe_held(*axis)) {
            let progress = swipe.follow(delta, time.micros());
            self.hold_swipe(axis, progress);
            self.swipe = Some(swipe);
        }
    }

    fn start_swipe(&mut self, swipe: &mut Swipe, axis: swipe::Axis, along: f64, time: InputTime) {
        let wanted = match axis {
            swipe::Axis::Horizontal => self.trackpad.swipe_between_desktops,
            swipe::Axis::Vertical => self.trackpad.mission_control,
        };
        if swipe.fingers != wanted.count() {
            return;
        }
        let now = self.start_time.elapsed();
        let (progress, cancel, last) = match axis {
            swipe::Axis::Vertical if along > 0.0 && !self.expansion.open => {
                let progress = self.expansion.at(now).0;
                self.open_expansion(None, time);
                (progress, 0.0, 1.0)
            }
            swipe::Axis::Vertical if along < 0.0 && self.expansion.open => {
                (self.expansion.at(now).0, 1.0, 1.0)
            }
            swipe::Axis::Horizontal
                if self.expansion.dragged.is_none()
                    && self.expansion.app.is_none()
                    && !self.seat.get_pointer().unwrap().is_grabbed() =>
            {
                self.wake_desktops();
                (
                    self.strip(now).0,
                    self.current_desktop as f64,
                    (self.desktops.len() - 1) as f64,
                )
            }
            _ => return,
        };
        swipe.track(axis, progress, cancel, last, time.micros());
        self.hold_swipe(axis, progress);
    }

    fn swipe_held(&self, axis: swipe::Axis) -> bool {
        match axis {
            swipe::Axis::Vertical => self.expansion.held,
            swipe::Axis::Horizontal => self.slide_held(),
        }
    }

    fn hold_swipe(&mut self, axis: swipe::Axis, progress: f64) {
        match axis {
            swipe::Axis::Vertical => self.hold_expansion(progress),
            swipe::Axis::Horizontal => self.hold_slide(progress),
        }
    }

    pub fn end_swipe(&mut self, cancelled: bool, time: InputTime) {
        let Some(swipe) = self.swipe.take() else {
            return;
        };
        let Some(axis) = swipe.axis.filter(|axis| self.swipe_held(*axis)) else {
            return;
        };
        let (target, velocity) = swipe.release(cancelled, time.micros());
        match axis {
            swipe::Axis::Vertical => self.release_expansion(target > 0.5, velocity, time),
            swipe::Axis::Horizontal => self.release_slide(target as usize, velocity, time),
        }
    }

    pub fn move_pointer(&mut self, location: Point<f64, Logical>, time: InputTime) {
        let under = self
            .surface_under(location)
            .filter(|_| self.pick.is_none() && self.selection.is_none());
        let pointer = self.seat.get_pointer().unwrap();
        pointer.motion(
            self,
            under,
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
        let panel = window.panel().unwrap_or(Panel::empty());
        let takes_focus = !panel.contains(Panel::KeyOnlyIfNeeded);
        if takes_focus {
            self.sync_hidden_panels(window.toplevel().unwrap().wl_surface().client());
        }
        let desktop = &mut self.desktops[self.current_desktop];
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
        let surface = self
            .exclusive_layer()
            .unwrap_or_else(|| focused.toplevel().unwrap().wl_surface().clone());
        self.seat
            .get_keyboard()
            .unwrap()
            .set_focus(self, Some(surface), serial);
        self.needs_redraw = true;
    }

    pub fn clear_focus(&mut self, serial: Serial) {
        for window in self.desktops[self.current_desktop].elements() {
            if window.set_activated(false) {
                send_changed_state(window);
            }
        }
        let layer = self.exclusive_layer().or_else(|| self.desktop_layer());
        self.sync_hidden_panels(layer.as_ref().and_then(Resource::client));
        let unfocused = layer.is_none();
        self.seat
            .get_keyboard()
            .unwrap()
            .set_focus(self, layer, serial);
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
        if self.expansion.open || self.edit_space.editing {
            return None;
        }
        if self.expansion.revealed {
            return self.desktop_under(location, WindowSurfaceType::ALL);
        }
        if let Some(popup) = self.desktop_under(location, WindowSurfaceType::POPUP) {
            return Some(popup);
        }
        let Some((window, window_location)) =
            self.desktops[self.current_desktop].element_under(location)
        else {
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
        window
            .surface_under(location - window_location.to_f64(), WindowSurfaceType::ALL)
            .map(|(surface, surface_location)| {
                (surface, (surface_location + window_location).to_f64())
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_alt_backspace_quits_but_backspace_alone_is_forwarded() {
        let ctrl_alt = ModifiersState {
            ctrl: true,
            alt: true,
            ..Default::default()
        };
        let backspace = Keysym::new(keysyms::KEY_BackSpace);
        assert_eq!(
            key_action(&ctrl_alt, backspace, 0, false),
            Some(KeyAction::Quit)
        );
        assert_eq!(
            key_action(&ModifiersState::default(), backspace, 0, false),
            None
        );
    }

    #[test]
    fn option_command_escape_control_command_q_shift_command_q_and_command_question_mark_reach_the_shell()
     {
        let held = |ctrl, alt, shift| ModifiersState {
            ctrl,
            alt,
            shift,
            logo: true,
            ..Default::default()
        };
        let action = |modifiers, keysym| key_action(&modifiers, Keysym::new(keysym), 0, false);
        let system_menu = |call| Some(KeyAction::SystemMenu(call));
        assert_eq!(
            action(held(false, true, false), keysyms::KEY_Escape),
            system_menu(&FORCE_QUIT)
        );
        assert_eq!(
            action(held(true, false, false), keysyms::KEY_q),
            system_menu(&LOCK_SCREEN)
        );
        assert_eq!(
            action(held(false, false, true), keysyms::KEY_Q),
            system_menu(&LOG_OUT)
        );
        assert_eq!(
            action(held(false, true, true), keysyms::KEY_Q),
            system_menu(&LOG_OUT_NOW)
        );
        assert_eq!(
            action(held(false, false, true), keysyms::KEY_question),
            system_menu(&SEARCH_HELP)
        );
        assert_eq!(action(held(true, true, false), keysyms::KEY_Escape), None);
    }

    #[test]
    fn command_h_option_command_h_and_command_q_reach_the_app_menu_but_not_over_expansion() {
        let command = ModifiersState {
            logo: true,
            ..Default::default()
        };
        let option_command = ModifiersState {
            alt: true,
            ..command
        };
        let action = |modifiers, keysym, expansion_open| {
            key_action(&modifiers, Keysym::new(keysym), 0, expansion_open)
        };
        let app_menu = |call| Some(KeyAction::AppMenu(call));
        assert_eq!(
            action(command, keysyms::KEY_h, false),
            app_menu(&HIDE_FRONT_APP)
        );
        assert_eq!(
            action(option_command, keysyms::KEY_h, false),
            app_menu(&HIDE_OTHER_APPS)
        );
        assert_eq!(
            action(command, keysyms::KEY_q, false),
            app_menu(&QUIT_FRONT_APP)
        );
        assert_eq!(action(command, keysyms::KEY_q, true), None);
        assert_eq!(action(option_command, keysyms::KEY_q, false), None);
        assert_eq!(
            action(ModifiersState::default(), keysyms::KEY_h, false),
            None
        );
    }

    #[test]
    fn ctrl_arrow_switches_desktop_but_ctrl_shift_arrow_is_forwarded() {
        let ctrl = ModifiersState {
            ctrl: true,
            ..Default::default()
        };
        let ctrl_shift = ModifiersState {
            shift: true,
            ..ctrl
        };
        let left = Keysym::new(keysyms::KEY_Left);
        let right = Keysym::new(keysyms::KEY_Right);
        assert_eq!(
            key_action(&ctrl, left, 0, false),
            Some(KeyAction::SwitchDesktop(Direction::Left))
        );
        assert_eq!(
            key_action(&ctrl, right, 0, false),
            Some(KeyAction::SwitchDesktop(Direction::Right))
        );
        assert_eq!(key_action(&ctrl_shift, left, 0, false), None);
        assert_eq!(key_action(&ctrl_shift, right, 0, false), None);
    }

    #[test]
    fn ctrl_super_keys_tile_also_with_caps_lock_and_ctrl_super_left_does_not_switch_desktop() {
        let ctrl_super = ModifiersState {
            ctrl: true,
            logo: true,
            ..Default::default()
        };
        let action = |keysym| key_action(&ctrl_super, Keysym::new(keysym), 0, false);
        assert_eq!(action(keysyms::KEY_f), Some(KeyAction::Tile(Tile::Fill)));
        assert_eq!(action(keysyms::KEY_F), Some(KeyAction::Tile(Tile::Fill)));
        let ctrl_alt = ModifiersState {
            ctrl: true,
            alt: true,
            ..Default::default()
        };
        assert_eq!(
            key_action(&ctrl_alt, Keysym::new(keysyms::KEY_f), 0, false),
            Some(KeyAction::ToggleFullScreen)
        );
        assert_eq!(action(keysyms::KEY_C), Some(KeyAction::Tile(Tile::Center)));
        assert_eq!(action(keysyms::KEY_R), Some(KeyAction::RestoreTiled));
        assert_eq!(action(keysyms::KEY_Left), Some(KeyAction::Tile(Tile::Left)));
        assert_eq!(
            action(keysyms::KEY_Down),
            Some(KeyAction::Tile(Tile::Bottom))
        );
        assert_eq!(
            key_action(
                &ModifiersState::default(),
                Keysym::new(keysyms::KEY_f),
                0,
                false
            ),
            None
        );
    }

    #[test]
    fn ctrl_up_opens_expansion_and_while_open_ctrl_up_ctrl_down_and_escape_close_it_ctrl_left_switches_desktop_and_tiling_keys_do_nothing()
     {
        let ctrl = ModifiersState {
            ctrl: true,
            ..Default::default()
        };
        let ctrl_super = ModifiersState { logo: true, ..ctrl };
        let up = Keysym::new(keysyms::KEY_Up);
        let down = Keysym::new(keysyms::KEY_Down);
        let escape = Keysym::new(keysyms::KEY_Escape);
        let left = Keysym::new(keysyms::KEY_Left);
        assert_eq!(
            key_action(&ctrl, up, 0, false),
            Some(KeyAction::OpenExpansion)
        );
        assert_eq!(
            key_action(&ctrl, up, 0, true),
            Some(KeyAction::CloseExpansion)
        );
        assert_eq!(
            key_action(&ctrl, down, 0, false),
            Some(KeyAction::OpenAppExpose)
        );
        assert_eq!(
            key_action(&ctrl, down, 0, true),
            Some(KeyAction::CloseExpansion)
        );
        assert_eq!(
            key_action(&ModifiersState::default(), escape, 0, true),
            Some(KeyAction::CloseExpansion)
        );
        assert_eq!(
            key_action(&ModifiersState::default(), escape, 0, false),
            None
        );
        assert_eq!(
            key_action(&ctrl_super, up, 0, false),
            Some(KeyAction::Tile(Tile::Top))
        );
        assert_eq!(key_action(&ctrl_super, up, 0, true), None);
        assert_eq!(
            key_action(&ctrl, left, 0, true),
            Some(KeyAction::SwitchDesktop(Direction::Left))
        );
    }

    #[test]
    fn the_mission_control_key_opens_expansion_with_ctrl_app_expose_and_with_alt_or_super_f11_shows_the_desktop_and_super_space_searches_over_it()
     {
        let ctrl = ModifiersState {
            ctrl: true,
            ..Default::default()
        };
        let mission_control = Keysym::new(keysyms::KEY_XF86LaunchA);
        let command_space = ModifiersState {
            logo: true,
            ..Default::default()
        };
        assert_eq!(
            key_action(&command_space, Keysym::new(keysyms::KEY_space), 0, true),
            Some(KeyAction::ToggleSearch)
        );
        let alt = ModifiersState {
            alt: true,
            ..Default::default()
        };
        let fn_key = ModifiersState {
            logo: true,
            ..Default::default()
        };
        assert_eq!(
            key_action(&alt, mission_control, 0, false),
            Some(KeyAction::RevealDesktop)
        );
        assert_eq!(
            key_action(&fn_key, Keysym::new(keysyms::KEY_F11), 0, false),
            Some(KeyAction::RevealDesktop)
        );
        assert_eq!(
            key_action(&ModifiersState::default(), mission_control, 0, false),
            Some(KeyAction::OpenExpansion)
        );
        assert_eq!(
            key_action(&ModifiersState::default(), mission_control, 0, true),
            Some(KeyAction::CloseExpansion)
        );
        assert_eq!(
            key_action(&ctrl, mission_control, 0, false),
            Some(KeyAction::OpenAppExpose)
        );
        assert_eq!(
            key_action(&ctrl, Keysym::new(keysyms::KEY_F3), 0, false),
            Some(KeyAction::FocusDock)
        );
    }

    #[test]
    fn ctrl_and_a_digit_row_key_while_expansion_is_open_go_to_that_desktop_whatever_the_layout_and_zero_is_the_tenth()
     {
        let ctrl = ModifiersState {
            ctrl: true,
            ..Default::default()
        };
        let ctrl_shift = ModifiersState {
            shift: true,
            ..ctrl
        };
        let one = Keysym::new(keysyms::KEY_1);
        let ampersand = Keysym::new(keysyms::KEY_ampersand);
        let zero = Keysym::new(keysyms::KEY_0);
        assert_eq!(
            key_action(&ctrl, one, 10, true),
            Some(KeyAction::GoToDesktop(1))
        );
        assert_eq!(
            key_action(&ctrl, ampersand, 10, true),
            Some(KeyAction::GoToDesktop(1))
        );
        assert_eq!(
            key_action(&ctrl, zero, 19, true),
            Some(KeyAction::GoToDesktop(10))
        );
        assert_eq!(key_action(&ctrl, one, 10, false), None);
        assert_eq!(key_action(&ctrl_shift, one, 10, true), None);
        assert_eq!(key_action(&ModifiersState::default(), one, 10, true), None);
    }

    #[test]
    fn shift_super_3_screenshots_by_the_key_whatever_the_layout_and_control_copies_it() {
        let shift_super = ModifiersState {
            shift: true,
            logo: true,
            ..Default::default()
        };
        let control_shift_super = ModifiersState {
            ctrl: true,
            ..shift_super
        };
        let middle_dot = Keysym::new(keysyms::KEY_periodcentered);
        assert_eq!(
            key_action(&shift_super, middle_dot, KEYCODE_3, false),
            Some(KeyAction::Screenshot { copy: false })
        );
        assert_eq!(
            key_action(&control_shift_super, middle_dot, KEYCODE_3, false),
            Some(KeyAction::Screenshot { copy: true })
        );
        assert_eq!(
            key_action(&ModifiersState::default(), middle_dot, KEYCODE_3, false),
            None
        );
    }

    #[test]
    fn command_tab_switches_apps_and_command_with_the_key_above_tab_cycles_windows_but_not_in_expansion()
     {
        let command = ModifiersState {
            logo: true,
            ..Default::default()
        };
        let command_shift = ModifiersState {
            shift: true,
            ..command
        };
        let tab = Keysym::new(keysyms::KEY_Tab);
        let back_tab = Keysym::new(keysyms::KEY_ISO_Left_Tab);
        let grave = Keysym::new(keysyms::KEY_grave);
        assert_eq!(
            key_action(&command, tab, 23, false),
            Some(KeyAction::SwitchApp(&NEXT_APP))
        );
        assert_eq!(
            key_action(&command_shift, back_tab, 23, false),
            Some(KeyAction::SwitchApp(&PREVIOUS_APP))
        );
        assert_eq!(
            key_action(&command, grave, KEYCODE_ABOVE_TAB, false),
            Some(KeyAction::CycleWindows { backwards: false })
        );
        assert_eq!(
            key_action(&command_shift, grave, KEYCODE_ABOVE_TAB, false),
            Some(KeyAction::CycleWindows { backwards: true })
        );
        assert_eq!(key_action(&command, tab, 23, true), None);
        assert_eq!(key_action(&ModifiersState::default(), tab, 23, false), None);
    }

    #[test]
    fn space_alone_previews_only_while_expansion_is_open() {
        let space = Keysym::new(keysyms::KEY_space);
        let ctrl = ModifiersState {
            ctrl: true,
            ..Default::default()
        };
        assert_eq!(
            key_action(&ModifiersState::default(), space, 0, true),
            Some(KeyAction::Preview)
        );
        assert_eq!(
            key_action(&ModifiersState::default(), space, 0, false),
            None
        );
        assert_eq!(key_action(&ctrl, space, 0, true), None);
    }

    #[test]
    fn xf86_switch_vt_n_switches_to_vt_n() {
        let modifiers = ModifiersState::default();
        assert_eq!(
            key_action(
                &modifiers,
                Keysym::new(keysyms::KEY_XF86Switch_VT_1),
                0,
                false
            ),
            Some(KeyAction::SwitchVt(1))
        );
        assert_eq!(
            key_action(
                &modifiers,
                Keysym::new(keysyms::KEY_XF86Switch_VT_12),
                0,
                false
            ),
            Some(KeyAction::SwitchVt(12))
        );
    }
}
