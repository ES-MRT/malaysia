use std::time::Duration;

use malaysia_config::Accessibility;
use smithay::backend::input::{ButtonState, InputTime, MouseButton};
use smithay::input::keyboard::ModifiersState;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::utils::{Logical, Point};

use crate::state::State;

const MOVES: [([u32; 2], [f64; 2]); 8] = [
    ([79, 16], [-1.0, -1.0]),
    ([80, 17], [0.0, -1.0]),
    ([81, 18], [1.0, -1.0]),
    ([83, 30], [-1.0, 0.0]),
    ([85, 32], [1.0, 0.0]),
    ([87, 44], [-1.0, 1.0]),
    ([88, 45], [0.0, 1.0]),
    ([89, 46], [1.0, 1.0]),
];
const CLICK: [u32; 2] = [84, 31];
const HOLD: [u32; 2] = [90, 58];
const RELEASE: [u32; 2] = [91, 60];
const LEFT: (MouseButton, u32) = (MouseButton::Left, 0x110);
const RIGHT: (MouseButton, u32) = (MouseButton::Right, 0x111);
const TICK: Duration = Duration::from_millis(malaysia_design::MOUSE_KEYS_TICK_MS);
const SPEED_UP: Duration = Duration::from_millis(malaysia_design::MOUSE_KEYS_SPEED_UP_MS);

pub struct MouseKeys {
    pub on: bool,
    delay: Duration,
    speed: f64,
    held: Vec<u32>,
    since: Duration,
    ticked: Option<Duration>,
    button: Option<(MouseButton, u32)>,
}

impl MouseKeys {
    pub fn new(settings: &Accessibility) -> MouseKeys {
        let mut keys = MouseKeys {
            on: false,
            delay: Duration::ZERO,
            speed: 0.0,
            held: Vec::new(),
            since: Duration::ZERO,
            ticked: None,
            button: None,
        };
        keys.follow(settings);
        keys
    }

    fn follow(&mut self, settings: &Accessibility) {
        self.on = settings.mouse_keys;
        self.delay = Duration::from_secs_f32(settings.mouse_keys_delay);
        self.speed = settings.mouse_keys_speed.into();
    }

    fn direction(&self) -> Option<Point<f64, Logical>> {
        let (x, y) = MOVES
            .iter()
            .filter(|(codes, _)| codes.iter().any(|code| self.held.contains(code)))
            .fold((0.0, 0.0), |(x, y), (_, [dx, dy])| (x + dx, y + dy));
        let length = f64::hypot(x, y);
        (length > 0.0).then(|| Point::from((x / length, y / length)))
    }

    fn step(&self, held_for: Duration, elapsed: Duration) -> f64 {
        let moving_for = held_for.saturating_sub(self.delay);
        let ramp = moving_for.div_duration_f64(SPEED_UP).min(1.0);
        self.speed * ramp * elapsed.as_secs_f64()
    }
}

fn takes(code: u32, held: &ModifiersState) -> bool {
    let steers = [CLICK, HOLD, RELEASE]
        .iter()
        .chain(MOVES.iter().map(|(codes, _)| codes))
        .any(|codes| codes.contains(&code));
    steers && !(held.alt || held.logo) && (!held.ctrl || CLICK.contains(&code))
}

impl State {
    pub fn follow_mouse_keys(&mut self, settings: &Accessibility) {
        self.mouse_keys.follow(settings);
        if !settings.mouse_keys {
            self.forget_mouse_keys();
        }
    }

    pub fn forget_mouse_keys(&mut self) {
        self.mouse_keys.held.clear();
        self.let_go_of_button(InputTime::now());
    }

    pub fn steer_pointer(&mut self, code: u32, pressed: bool, time: InputTime) -> bool {
        if !pressed {
            let held = &mut self.mouse_keys.held;
            let Some(index) = held.iter().position(|held| *held == code) else {
                return false;
            };
            held.swap_remove(index);
            if CLICK.contains(&code) {
                self.let_go_of_button(time);
            }
            return true;
        }
        if self.lock.locked() {
            self.forget_mouse_keys();
            return false;
        }
        let modifiers = self.seat.get_keyboard().unwrap().modifier_state();
        if !self.mouse_keys.on || !takes(code, &modifiers) {
            return false;
        }
        self.mouse_keys.held.push(code);
        if CLICK.contains(&code) {
            self.press_with_keys(if modifiers.ctrl { RIGHT } else { LEFT }, time);
        } else if HOLD.contains(&code) {
            self.press_with_keys(LEFT, time);
        } else if RELEASE.contains(&code) {
            self.let_go_of_button(time);
        } else {
            self.start_steering(time);
        }
        true
    }

    fn press_with_keys(&mut self, button: (MouseButton, u32), time: InputTime) {
        if self.mouse_keys.button.is_none() {
            self.mouse_keys.button = Some(button);
            self.press_button(Some(button.0), button.1, ButtonState::Pressed, time);
        }
    }

    fn let_go_of_button(&mut self, time: InputTime) {
        if let Some((button, code)) = self.mouse_keys.button.take() {
            self.press_button(Some(button), code, ButtonState::Released, time);
        }
    }

    fn start_steering(&mut self, time: InputTime) {
        self.steer(malaysia_design::MOUSE_KEYS_FIRST_STEP, time);
        if self.mouse_keys.ticked.is_some() {
            return;
        }
        let now = self.start_time.elapsed();
        self.mouse_keys.since = now;
        let ticks = self
            .loop_handle
            .insert_source(Timer::from_duration(TICK), |_, _, state| {
                let now = state.start_time.elapsed();
                let keys = &mut state.mouse_keys;
                let elapsed = now - keys.ticked.replace(now).unwrap_or(now);
                let distance = keys.step(now - keys.since, elapsed);
                if state.steer(distance, InputTime::now()) {
                    return TimeoutAction::ToDuration(TICK);
                }
                state.mouse_keys.ticked = None;
                TimeoutAction::Drop
            });
        match ticks {
            Ok(_) => self.mouse_keys.ticked = Some(now),
            Err(error) => tracing::warn!(%error, "the mouse keys do not repeat"),
        }
    }

    fn steer(&mut self, distance: f64, time: InputTime) -> bool {
        let Some(direction) = self.mouse_keys.direction() else {
            return false;
        };
        if distance > 0.0 {
            let delta = direction.upscale(distance);
            self.move_pointer_by(delta, delta, time);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> MouseKeys {
        MouseKeys::new(&Accessibility {
            mouse_keys: true,
            mouse_keys_delay: 0.5,
            mouse_keys_speed: 1000.0,
            ..Accessibility::default()
        })
    }

    #[test]
    fn a_held_key_waits_its_delay_then_speeds_up_to_the_maximum_and_no_more() {
        let keys = keys();
        let step = |ms| keys.step(Duration::from_millis(ms), TICK);
        let fastest = 1000.0 * TICK.as_secs_f64();
        assert_eq!(step(500), 0.0);
        assert!(step(600) > 0.0 && step(600) < step(900));
        assert_eq!(step(500 + malaysia_design::MOUSE_KEYS_SPEED_UP_MS), fastest);
        assert_eq!(step(60_000), fastest);
    }

    #[test]
    fn two_directions_add_up_at_the_same_speed_and_opposite_ones_cancel() {
        let mut keys = keys();
        keys.held = vec![80, 85];
        let direction = keys.direction().unwrap();
        assert!(direction.x > 0.0 && direction.y < 0.0);
        assert!((direction.x.hypot(direction.y) - 1.0).abs() < 1e-9);
        keys.held = vec![80, 88];
        assert_eq!(keys.direction(), None);
    }

    #[test]
    fn shortcuts_keep_their_keys_and_only_control_with_a_click_is_taken() {
        let control = ModifiersState {
            ctrl: true,
            ..ModifiersState::default()
        };
        let command = ModifiersState {
            logo: true,
            ..ModifiersState::default()
        };
        assert!(takes(CLICK[1], &control));
        assert!(!takes(MOVES[0].0[1], &control));
        assert!(!takes(HOLD[1], &command));
        assert!(!takes(38, &ModifiersState::default()));
    }
}
