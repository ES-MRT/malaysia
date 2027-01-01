use std::any::Any;
use std::collections::HashMap;
use std::os::unix::process::CommandExt;
use std::time::Duration;

use config::{
    Action, ButtonAction, Chord, OwnCommand, SIDE_KEYS, Sideways, WHEEL_CODES, WhenDone, finished,
};
use smithay::backend::input::{Axis, ButtonState, InputTime, KeyState, MouseButton};
use smithay::input::keyboard::{FilterResult, KeyboardSource, Keycode, xkb};
use smithay::reexports::calloop::RegistrationToken;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::input::Device as InputDevice;
use smithay::utils::SERIAL_COUNTER;
use zbus::zvariant::Value;

use crate::effects::{app_id, with_text};
use crate::input::{KeyAction, NOTCH};
use crate::localize::tr;
use crate::mouse_feed;
use crate::shell_call::OPEN_APP;
use crate::state::State;
use crate::xwayland::start_afresh;

const FUSHI: &str = "org.malaysia.Fushi";
const SENT_KEYS: KeyboardSource = KeyboardSource::Auxiliary(u64::MAX);
const TABS: [&str; 2] = ["Control+Shift+Tab", "Control+Tab"];
const ZOOM: [&str; 2] = ["Control+minus", "Control+equal"];
const MODIFIER_KEYS: [u32; 4] = [29, 56, 42, 125];
const EVDEV_OFFSET: u32 = 8;
const STEP: f64 = 120.0;
const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";

type Key = (u16, u16, u32);

#[derive(Default)]
pub struct MouseButtons {
    side_keyboards: Vec<(InputDevice, u16, u16)>,
    held: Vec<(Key, Held)>,
    moving: Option<Moving>,
    sideways_rest: f64,
    notch_rest: [f64; 2],
}

enum Held {
    As(u32),
    Taken,
    Repeating(RegistrationToken),
}

struct Moving {
    key: Key,
    moved: (f64, f64),
}

enum Press {
    Pass,
    Click(u16),
    Move,
    Take,
    Shortcut(Action),
    Run(ButtonAction),
}

#[derive(Clone, Copy)]
pub struct Wheel {
    pub speed: f64,
    smooth: bool,
    invert: bool,
    sideways: Sideways,
    hears: bool,
}

pub fn model_of(device: &dyn Any) -> Option<(u16, u16)> {
    device
        .downcast_ref::<InputDevice>()
        .map(|device| (device.id_vendor() as u16, device.id_product() as u16))
}

pub fn mouse_button_of(code: u32) -> Option<MouseButton> {
    match code as u16 {
        config::BTN_LEFT => Some(MouseButton::Left),
        config::BTN_RIGHT => Some(MouseButton::Right),
        config::BTN_MIDDLE => Some(MouseButton::Middle),
        config::BTN_SIDE | config::BTN_BACK => Some(MouseButton::Back),
        config::BTN_EXTRA | config::BTN_FORWARD => Some(MouseButton::Forward),
        _ => None,
    }
}

fn press_of(action: &ButtonAction) -> Press {
    if let Some(click) = action.click() {
        return Press::Click(click);
    }
    if let Some(shortcut) = action.shortcut() {
        return Press::Shortcut(shortcut);
    }
    match action {
        ButtonAction::Default => Press::Pass,
        ButtonAction::HoldAndMove(_) => Press::Move,
        ButtonAction::Nothing => Press::Take,
        action => Press::Run(action.clone()),
    }
}

impl State {
    fn front_app<R>(&self, read: impl Fn(Option<&str>) -> R) -> R {
        self.top_window()
            .and_then(|window| {
                with_text(window.toplevel()?.wl_surface(), app_id, |app| {
                    read(Some(app))
                })
            })
            .unwrap_or_else(|| read(None))
    }

    fn settings_hears(&self) -> bool {
        mouse_feed::listening() && self.front_app(|app| app == Some(tools::SETTINGS_APP))
    }

    pub fn note_side_keys(&mut self, device: &InputDevice) {
        let found = config::mice(&config::input_devices());
        if let Some(mouse) = found
            .iter()
            .find(|mouse| mouse.side_keys.as_deref() == Some(device.sysname()))
        {
            self.mouse_buttons
                .side_keyboards
                .push((device.clone(), mouse.vendor, mouse.product));
        }
    }

    pub fn forget_device(&mut self, device: &InputDevice) {
        let model = (device.id_vendor() as u16, device.id_product() as u16);
        let buttons = &mut self.mouse_buttons;
        let loop_handle = &self.loop_handle;
        buttons.side_keyboards.retain(|(kept, ..)| kept != device);
        buttons
            .moving
            .take_if(|moving| (moving.key.0, moving.key.1) == model);
        buttons.held.retain(|((vendor, product, _), held)| {
            let kept = (*vendor, *product) != model;
            if !kept && let Held::Repeating(token) = held {
                loop_handle.remove(*token);
            }
            kept
        });
    }

    pub fn side_key(
        &mut self,
        device: &dyn Any,
        keycode: Keycode,
        state: KeyState,
        time: InputTime,
    ) -> bool {
        let code = keycode.raw().saturating_sub(EVDEV_OFFSET);
        if !SIDE_KEYS.contains(&(code as u16)) {
            return false;
        }
        let Some(device) = device.downcast_ref::<InputDevice>() else {
            return false;
        };
        let Some(&(_, vendor, product)) = self
            .mouse_buttons
            .side_keyboards
            .iter()
            .find(|(kept, ..)| kept == device)
        else {
            return false;
        };
        let state = match state {
            KeyState::Pressed => ButtonState::Pressed,
            KeyState::Released => ButtonState::Released,
        };
        match self.mouse_button(Some((vendor, product)), code, state, time) {
            Some(same) if same == code => false,
            Some(click) => {
                self.press_button(mouse_button_of(click), click, state, time);
                true
            }
            None => true,
        }
    }

    pub fn mouse_button(
        &mut self,
        model: Option<(u16, u16)>,
        code: u32,
        state: ButtonState,
        time: InputTime,
    ) -> Option<u32> {
        let Some((vendor, product)) = model else {
            return Some(code);
        };
        let key = (vendor, product, code);
        if state == ButtonState::Released {
            return self.let_go(key, time);
        }
        if self.lock.locked() {
            return Some(code);
        }
        let hears = self.settings_hears();
        if hears {
            mouse_feed::hear(vendor, product, code as u16, 1);
        }
        let (press, repeats) =
            self.front_app(
                |app| match self.mouse.action(app, vendor, product, code as u16) {
                    ButtonAction::Default => (Press::Pass, false),
                    _ if hears => (Press::Take, false),
                    action => (
                        press_of(action),
                        action.repeats()
                            && self
                                .mouse
                                .model(vendor, product)
                                .is_none_or(|model| model.repeat),
                    ),
                },
            );
        let held = match press {
            Press::Pass => return Some(code),
            Press::Click(click) => Held::As(u32::from(click)),
            Press::Move if self.mouse_buttons.moving.is_none() => {
                self.mouse_buttons.moving = Some(Moving {
                    key,
                    moved: (0.0, 0.0),
                });
                return None;
            }
            Press::Shortcut(shortcut) if repeats => {
                self.run(Press::Shortcut(shortcut), time);
                match self.repeat(key, shortcut) {
                    Some(token) => Held::Repeating(token),
                    None => Held::Taken,
                }
            }
            press => {
                self.run(press, time);
                Held::Taken
            }
        };
        let passed = match held {
            Held::As(click) => Some(click),
            _ => None,
        };
        self.mouse_buttons.held.push((key, held));
        passed
    }

    fn let_go(&mut self, key: Key, time: InputTime) -> Option<u32> {
        if let Some(index) = self
            .mouse_buttons
            .held
            .iter()
            .position(|(held, _)| *held == key)
        {
            return match self.mouse_buttons.held.swap_remove(index).1 {
                Held::As(click) => Some(click),
                Held::Taken => None,
                Held::Repeating(token) => {
                    self.loop_handle.remove(token);
                    None
                }
            };
        }
        let Some(moving) = self
            .mouse_buttons
            .moving
            .take_if(|moving| moving.key == key)
        else {
            return Some(key.2);
        };
        let (vendor, product, code) = key;
        let press =
            self.front_app(
                |app| match self.mouse.action(app, vendor, product, code as u16) {
                    ButtonAction::HoldAndMove(gestures) => press_of(gestures.moved(moving.moved)),
                    _ => Press::Take,
                },
            );
        self.run(press, time);
        None
    }

    pub fn holds_pointer(&mut self, delta: (f64, f64)) -> bool {
        mouse_feed::moved(delta.0, delta.1);
        let Some(moving) = &mut self.mouse_buttons.moving else {
            return false;
        };
        moving.moved.0 += delta.0;
        moving.moved.1 += delta.1;
        true
    }

    fn repeat(&mut self, key: Key, shortcut: Action) -> Option<RegistrationToken> {
        let rate = u32::from(self.keyboard.repeat_rate);
        if rate == 0 {
            return None;
        }
        let every = Duration::from_secs(1) / rate;
        let delay = Duration::from_millis(self.keyboard.repeat_delay.into());
        self.loop_handle
            .insert_source(Timer::from_duration(delay), move |_, _, state| {
                if state.lock.locked() {
                    for (_, held) in state
                        .mouse_buttons
                        .held
                        .iter_mut()
                        .filter(|(own, _)| *own == key)
                    {
                        *held = Held::Taken;
                    }
                    return TimeoutAction::Drop;
                }
                state.run(Press::Shortcut(shortcut), InputTime::now());
                TimeoutAction::ToDuration(every)
            })
            .inspect_err(|error| tracing::warn!(%error, "the mouse button does not repeat"))
            .ok()
    }

    fn run(&mut self, press: Press, time: InputTime) {
        match press {
            Press::Shortcut(shortcut) => {
                if self.may_run(&KeyAction::Shortcut(shortcut, false)) {
                    self.run_shortcut(shortcut, false, time);
                }
            }
            _ if self.lock.locked() => {}
            Press::Run(ButtonAction::Fushi) => {
                let _ = self.shell_calls.send((&OPEN_APP, Some(FUSHI.to_owned())));
            }
            Press::Run(ButtonAction::App(id)) => {
                let _ = self.shell_calls.send((&OPEN_APP, Some(id)));
            }
            Press::Run(ButtonAction::Keys(keys)) => self.send_keys(&keys, time),
            Press::Run(ButtonAction::Command(command)) => self.run_command(command),
            _ => {}
        }
    }

    pub fn wheel(&self, model: Option<(u16, u16)>) -> Option<Wheel> {
        let (vendor, product) = model?;
        let own = self.mouse.model(vendor, product);
        Some(Wheel {
            speed: f64::from(self.mouse.scroll_speed_of(own)),
            smooth: own.is_none_or(|own| own.smooth_scrolling),
            invert: own.is_some_and(|own| own.invert_sideways),
            sideways: own.map_or_else(Sideways::default, |own| own.sideways),
            hears: !self.lock.locked() && self.settings_hears(),
        })
    }

    pub fn turn_wheel(
        &mut self,
        wheel: Wheel,
        model: (u16, u16),
        axis: Axis,
        amount: f64,
        v120: Option<f64>,
        time: InputTime,
    ) -> Option<(f64, Option<f64>)> {
        let sign = match axis == Axis::Horizontal && wheel.invert {
            true => -1.0,
            false => 1.0,
        };
        let (amount, v120) = (amount * sign, v120.map(|steps| steps * sign));
        if wheel.hears {
            let code = WHEEL_CODES[axis as usize];
            mouse_feed::hear(model.0, model.1, code, v120.unwrap_or(amount) as i32);
        }
        if axis == Axis::Horizontal {
            let sideways = self.front_app(|app| self.mouse.sideways(app, wheel.sideways));
            if sideways != Sideways::Scroll {
                let rest = &mut self.mouse_buttons.sideways_rest;
                *rest += v120.unwrap_or(amount / NOTCH * STEP);
                let steps = (*rest / STEP).trunc();
                *rest -= steps * STEP;
                for _ in 0..steps.abs() as usize {
                    self.turn_sideways(sideways, steps > 0.0, time);
                }
                return None;
            }
        }
        match (wheel.smooth, v120) {
            (false, Some(steps)) => {
                let rest = &mut self.mouse_buttons.notch_rest[axis as usize];
                *rest += steps;
                let whole = (*rest / STEP).trunc();
                *rest -= whole * STEP;
                Some((whole * NOTCH, Some(whole * STEP)))
            }
            _ => Some((amount, v120)),
        }
    }

    fn turn_sideways(&mut self, sideways: Sideways, right: bool, time: InputTime) {
        let pair =
            |left: Action, right_one: Action| Press::Shortcut(if right { right_one } else { left });
        match sideways {
            Sideways::Volume => self.run(pair(Action::VolumeDown, Action::VolumeUp), time),
            Sideways::Brightness => {
                self.run(pair(Action::BrightnessDown, Action::BrightnessUp), time)
            }
            Sideways::Spaces => self.run(pair(Action::PreviousSpace, Action::NextSpace), time),
            Sideways::Tabs | Sideways::Zoom if self.lock.locked() => {}
            Sideways::Tabs => self.send_keys(TABS[usize::from(right)], time),
            Sideways::Zoom => self.send_keys(ZOOM[usize::from(right)], time),
            Sideways::Scroll | Sideways::Nothing => {}
        }
    }

    fn send_keys(&mut self, keys: &str, time: InputTime) {
        let Some(chord) = Chord::parse(keys) else {
            return;
        };
        let keysym = keysym_named(chord.key);
        let keyboard = self.seat.get_keyboard().unwrap();
        let found = keyboard.with_xkb_state(self, |context| {
            let xkb = context.xkb().lock().unwrap();
            let layout = xkb.active_layout().0;
            let keymap = unsafe { xkb.keymap() };
            let mut found = None;
            keymap.key_for_each(|keymap, code| {
                for level in 0..2 {
                    if found.is_none()
                        && keymap
                            .key_get_syms_by_level(code, layout, level)
                            .contains(&keysym)
                    {
                        found = Some((code.raw(), level == 1));
                    }
                }
            });
            found
        });
        let Some((key, shifted)) = found else {
            tracing::warn!(keys, "no key of the layout makes this shortcut");
            return;
        };
        let held = chord.held;
        let downs = [
            held.control,
            held.option,
            held.shift || shifted,
            held.command,
        ];
        let modifiers = MODIFIER_KEYS.map(|code| code + EVDEV_OFFSET);
        let modifiers = || downs.into_iter().zip(modifiers).filter(|(down, _)| *down);
        let send = |state: &mut State, code: u32, pressed: KeyState| {
            keyboard.input_from_source::<(), _>(
                SENT_KEYS,
                state,
                Keycode::new(code),
                pressed,
                SERIAL_COUNTER.next_serial(),
                time,
                |_, _, _| FilterResult::Forward,
            );
        };
        for (_, code) in modifiers() {
            send(self, code, KeyState::Pressed);
        }
        send(self, key, KeyState::Pressed);
        send(self, key, KeyState::Released);
        for (_, code) in modifiers().rev() {
            send(self, code, KeyState::Released);
        }
    }

    fn run_command(&self, command: OwnCommand) {
        let socket = self.lock.socket.clone();
        std::thread::spawn(move || {
            let mut program = command.process();
            program.env("WAYLAND_DISPLAY", socket).env_remove("DISPLAY");
            unsafe { program.pre_exec(start_afresh) };
            let outcome = program
                .spawn()
                .map_err(|error| error.to_string())
                .and_then(finished);
            if command.when_done == WhenDone::Notice {
                let (summary, body) = match outcome {
                    Ok(()) => (
                        tr!("command-done", name = command.name.clone()),
                        String::new(),
                    ),
                    Err(reason) => (tr!("command-failed", name = command.name.clone()), reason),
                };
                if let Err(error) = notify(&summary, &body) {
                    tracing::warn!(%error, "the notice of a mouse button command was not shown");
                }
            }
        });
    }
}

fn keysym_named(key: &str) -> xkb::Keysym {
    let mut characters = key.chars();
    match (characters.next(), characters.next()) {
        (Some(character), None) => xkb::utf32_to_keysym(character as u32),
        _ => xkb::keysym_from_name(key, xkb::KEYSYM_CASE_INSENSITIVE),
    }
}

fn notify(summary: &str, body: &str) -> zbus::Result<()> {
    zbus::blocking::Connection::session()?
        .call_method(
            Some(NOTIFICATIONS),
            NOTIFICATIONS_PATH,
            Some(NOTIFICATIONS),
            "Notify",
            &(
                tr!("mouse"),
                0u32,
                "input-mouse",
                summary,
                body,
                Vec::<&str>::new(),
                HashMap::<&str, Value>::new(),
                -1i32,
            ),
        )
        .map(drop)
}
