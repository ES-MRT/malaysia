use std::any::TypeId;
use std::time::Duration;

use config::Accessibility;
use smithay::backend::input::{InputBackend, InputTime, KeyState};
use smithay::backend::libei::EiInput;
use smithay::input::keyboard::{KeyboardSource, Keycode};
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::wayland::virtual_keyboard::VirtualKeyboardBackend;

use crate::state::State;

const SHIFT: [u32; 2] = [50, 62];
const OPTION: [u32; 2] = [64, 108];
const MODIFIERS: [u32; 8] = [SHIFT[0], SHIFT[1], 37, 105, OPTION[0], OPTION[1], 133, 134];
const TOGGLING: Taps = Taps::new(
    design::ACCESSIBILITY_TAPS_COUNT,
    design::ACCESSIBILITY_TAPS_GAP_MS,
);
const DICTATING: Taps = Taps::new(design::DICTATION_TAPS_COUNT, design::DICTATION_TAPS_GAP_MS);

pub struct AssistedKeys {
    slow: SlowKeys,
    sticky: StickyKeys,
    taps: Taps,
    dictation_taps: Taps,
    shift_toggles: bool,
    option_toggles: bool,
    displays: bool,
}

impl AssistedKeys {
    pub fn new(settings: &Accessibility) -> AssistedKeys {
        let mut keys = AssistedKeys {
            slow: SlowKeys::default(),
            sticky: StickyKeys::default(),
            taps: TOGGLING,
            dictation_taps: DICTATING,
            shift_toggles: false,
            option_toggles: false,
            displays: false,
        };
        keys.follow(settings);
        keys
    }

    fn follow(&mut self, settings: &Accessibility) {
        self.slow.delay = settings
            .slow_keys
            .then(|| Duration::from_secs_f32(settings.slow_keys_delay));
        self.sticky.on = settings.sticky_keys;
        self.shift_toggles = settings.sticky_keys_shortcut;
        self.option_toggles = settings.mouse_keys_shortcut;
        self.displays = settings.sticky_keys_display;
    }

    pub fn forget(&mut self) {
        self.slow.held.clear();
        self.sticky.keys = Default::default();
    }

    pub fn forget_taps(&mut self) {
        self.dictation_taps.count = 0;
    }

    pub fn displayed(&self) -> Option<[Hold; 4]> {
        let holds = self.sticky.holds();
        (self.displays && holds != [Hold::Off; 4]).then_some(holds)
    }
}

#[derive(Default)]
struct SlowKeys {
    delay: Option<Duration>,
    held: Vec<(Keycode, Duration)>,
}

impl SlowKeys {
    fn hold(&mut self, key: Keycode, now: Duration) -> Option<Duration> {
        let delay = self.delay?;
        self.held.push((key, now + delay));
        Some(delay)
    }

    fn let_go(&mut self, key: Keycode) -> bool {
        let held = self.held.len();
        self.held.retain(|(other, _)| *other != key);
        self.held.len() != held
    }

    fn accepts(&mut self, key: Keycode, now: Duration) -> bool {
        let ripe = |(other, at): &(Keycode, Duration)| *other == key && *at <= now;
        let accepted = self.held.iter().position(ripe);
        accepted.map(|index| self.held.swap_remove(index)).is_some()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Hold {
    #[default]
    Off,
    Once,
    Always,
}

#[derive(Clone, Copy, Default)]
struct StickyKey {
    hold: Hold,
    pressed: bool,
    alone: bool,
}

#[derive(Default)]
struct StickyKeys {
    on: bool,
    used: bool,
    keys: [StickyKey; MODIFIERS.len()],
}

#[derive(Debug, Default, PartialEq)]
struct Passed {
    let_go: [Option<u32>; MODIFIERS.len()],
    forwards: bool,
}

impl StickyKeys {
    fn holds(&self) -> [Hold; 4] {
        std::array::from_fn(|pair| self.keys[2 * pair].hold.max(self.keys[2 * pair + 1].hold))
    }

    fn key(&mut self, code: u32, pressed: bool) -> Passed {
        let forwarded = Passed {
            forwards: true,
            ..Passed::default()
        };
        if !self.on {
            return forwarded;
        }
        let Some(index) = MODIFIERS.iter().position(|modifier| *modifier == code) else {
            let let_go = match self.used || !pressed {
                true => self.let_go_once(),
                false => Default::default(),
            };
            self.used = pressed;
            for key in &mut self.keys {
                key.alone = false;
            }
            return Passed {
                let_go,
                ..forwarded
            };
        };
        let key = &mut self.keys[index];
        key.pressed = pressed;
        if pressed {
            key.alone = true;
            return Passed {
                forwards: key.hold == Hold::Off,
                ..Passed::default()
            };
        }
        key.hold = match key.hold {
            Hold::Off if key.alone => Hold::Once,
            Hold::Once if key.alone => Hold::Always,
            _ => Hold::Off,
        };
        Passed {
            forwards: key.hold == Hold::Off,
            ..Passed::default()
        }
    }

    fn let_go_once(&mut self) -> [Option<u32>; MODIFIERS.len()] {
        self.let_go(|key| key.hold == Hold::Once && !key.pressed)
    }

    fn let_go(&mut self, ends: impl Fn(&StickyKey) -> bool) -> [Option<u32>; MODIFIERS.len()] {
        std::array::from_fn(|index| {
            let key = &mut self.keys[index];
            ends(key).then(|| {
                key.hold = Hold::Off;
                MODIFIERS[index]
            })
        })
    }
}

struct Taps {
    wanted: u32,
    gap: Duration,
    code: u32,
    count: u32,
    last: Duration,
}

impl Taps {
    const fn new(wanted: u32, gap_ms: u64) -> Taps {
        Taps {
            wanted,
            gap: Duration::from_millis(gap_ms),
            code: 0,
            count: 0,
            last: Duration::ZERO,
        }
    }

    fn complete(&mut self, code: u32, pressed: bool, now: Duration) -> bool {
        if pressed {
            let again = self.code == code && now.saturating_sub(self.last) <= self.gap;
            self.count = if again { self.count + 1 } else { 1 };
            self.code = code;
            self.last = now;
            return false;
        }
        let complete = self.code == code && self.count == self.wanted;
        if complete {
            self.count = 0;
        }
        complete
    }
}

pub fn typed_by_hand<I: InputBackend + 'static>() -> bool {
    ![
        TypeId::of::<VirtualKeyboardBackend>(),
        TypeId::of::<EiInput>(),
    ]
    .contains(&TypeId::of::<I>())
}

impl State {
    pub fn assist_keys(&mut self, settings: &Accessibility) {
        self.assisted_keys.follow(settings);
        if !settings.sticky_keys {
            let let_go = self
                .assisted_keys
                .sticky
                .let_go(|key| key.hold != Hold::Off);
            self.lift(let_go, InputTime::now());
        }
    }

    pub fn hear_key(&mut self, keycode: Keycode, state: KeyState, time: InputTime) {
        let slow = &mut self.assisted_keys.slow;
        if state == KeyState::Released {
            if !slow.let_go(keycode) {
                self.accept_key(keycode, state, time);
            }
            return;
        }
        let Some(delay) = slow.hold(keycode, self.start_time.elapsed()) else {
            return self.accept_key(keycode, state, time);
        };
        let waited =
            self.loop_handle
                .insert_source(Timer::from_duration(delay), move |_, _, state| {
                    let now = state.start_time.elapsed();
                    if state.assisted_keys.slow.accepts(keycode, now) {
                        state.accept_key(keycode, KeyState::Pressed, InputTime::now());
                    }
                    TimeoutAction::Drop
                });
        if let Err(error) = waited {
            tracing::warn!(%error, "a slow key was not awaited");
        }
    }

    fn accept_key(&mut self, keycode: Keycode, state: KeyState, time: InputTime) {
        let (code, pressed) = (keycode.raw(), state == KeyState::Pressed);
        if self.steer_pointer(code, pressed, time) {
            return;
        }
        let passed = self.assisted_keys.sticky.key(code, pressed);
        self.lift(passed.let_go, time);
        if passed.forwards {
            self.press_key(KeyboardSource::MAIN, keycode, state, time);
        }
        self.needs_redraw |= self.assisted_keys.sticky.on;
        let now = self.start_time.elapsed();
        if self.assisted_keys.taps.complete(code, pressed, now) && !self.lock.locked() {
            self.toggle_by_taps(code);
        }
        let twice = self
            .assisted_keys
            .dictation_taps
            .complete(code, pressed, now);
        if twice && !self.assisted_keys.sticky.on {
            self.dictate_by_taps(code);
        }
    }

    pub fn lift_sticky_keys(&mut self, time: InputTime) {
        let sticky = &mut self.assisted_keys.sticky;
        sticky.keys.iter_mut().for_each(|key| key.alone = false);
        let let_go = sticky.let_go_once();
        self.lift(let_go, time);
    }

    fn lift(&mut self, let_go: [Option<u32>; MODIFIERS.len()], time: InputTime) {
        for code in let_go.into_iter().flatten() {
            let keycode = Keycode::new(code);
            self.press_key(KeyboardSource::MAIN, keycode, KeyState::Released, time);
            self.needs_redraw = true;
        }
    }

    fn toggle_by_taps(&self, code: u32) {
        let keys = &self.assisted_keys;
        let (key, on) = if keys.shift_toggles && SHIFT.contains(&code) {
            ("sticky-keys", !keys.sticky.on)
        } else if keys.option_toggles && OPTION.contains(&code) {
            ("mouse-keys", !self.mouse_keys.on)
        } else {
            return;
        };
        std::thread::spawn(move || {
            if let Err(error) = config::store("accessibility", key, on) {
                tracing::warn!(%error, key, "the setting was not stored");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT_SHIFT: u32 = SHIFT[0];
    const CONTROL: u32 = 37;
    const A: u32 = 38;
    const B: u32 = 56;

    fn sticky() -> StickyKeys {
        StickyKeys {
            on: true,
            ..StickyKeys::default()
        }
    }

    fn tap(keys: &mut StickyKeys, code: u32) -> (Passed, Passed) {
        (keys.key(code, true), keys.key(code, false))
    }

    fn let_go(passed: &Passed) -> Vec<u32> {
        passed.let_go.into_iter().flatten().collect()
    }

    #[test]
    fn a_tapped_modifier_stays_down_through_one_key_and_goes_up_with_it() {
        let mut keys = sticky();
        let (down, up) = tap(&mut keys, LEFT_SHIFT);
        assert!(down.forwards && !up.forwards);
        assert_eq!(keys.holds(), [Hold::Once, Hold::Off, Hold::Off, Hold::Off]);
        tap(&mut keys, CONTROL);
        let (down, up) = tap(&mut keys, A);
        assert_eq!(let_go(&down), [0; 0]);
        assert_eq!(let_go(&up), [LEFT_SHIFT, CONTROL]);
        assert_eq!(keys.holds(), [Hold::Off; 4]);
    }

    #[test]
    fn a_second_key_pressed_before_the_first_goes_up_has_no_modifier() {
        let mut keys = sticky();
        tap(&mut keys, LEFT_SHIFT);
        assert_eq!(let_go(&keys.key(A, true)), [0; 0]);
        assert_eq!(let_go(&keys.key(B, true)), [LEFT_SHIFT]);
        assert_eq!(let_go(&keys.key(A, false)), [0; 0]);
    }

    #[test]
    fn two_taps_lock_a_modifier_until_the_third() {
        let mut keys = sticky();
        tap(&mut keys, LEFT_SHIFT);
        let (down, up) = tap(&mut keys, LEFT_SHIFT);
        assert!(!down.forwards && !up.forwards);
        assert_eq!(let_go(&tap(&mut keys, A).1), [0; 0]);
        assert_eq!(keys.holds()[0], Hold::Always);
        let (down, up) = tap(&mut keys, LEFT_SHIFT);
        assert!(!down.forwards && up.forwards);
        assert_eq!(keys.holds()[0], Hold::Off);
    }

    #[test]
    fn a_modifier_held_while_another_key_is_pressed_works_as_usual() {
        let mut keys = sticky();
        assert!(keys.key(LEFT_SHIFT, true).forwards);
        tap(&mut keys, A);
        assert!(keys.key(LEFT_SHIFT, false).forwards);
        assert_eq!(keys.holds(), [Hold::Off; 4]);
    }

    #[test]
    fn with_sticky_keys_off_every_key_passes_and_none_stays() {
        let mut keys = StickyKeys::default();
        let (down, up) = tap(&mut keys, LEFT_SHIFT);
        assert!(down.forwards && up.forwards);
        assert_eq!(keys.holds(), [Hold::Off; 4]);
    }

    #[test]
    fn a_slow_key_counts_after_its_delay_and_never_when_it_goes_up_before() {
        let ms = Duration::from_millis;
        let key = Keycode::new(A);
        let mut slow = SlowKeys::default();
        assert_eq!(slow.hold(key, ms(0)), None);
        assert!(!slow.let_go(key));
        slow.delay = Some(ms(250));
        slow.hold(key, ms(0));
        assert!(slow.let_go(key));
        slow.hold(key, ms(100));
        assert!(!slow.accepts(key, ms(250)));
        assert!(slow.accepts(key, ms(350)));
        assert!(!slow.accepts(key, ms(400)));
        assert!(!slow.let_go(key));
    }

    #[test]
    fn five_quick_taps_of_one_key_complete_and_a_pause_or_another_key_starts_over() {
        let mut taps = TOGGLING;
        let mut tap = |code, at| {
            let at = Duration::from_millis(at);
            taps.complete(code, true, at) || taps.complete(code, false, at)
        };
        let quick: Vec<bool> = (0..5).map(|n| tap(LEFT_SHIFT, n * 200)).collect();
        assert_eq!(quick, [false, false, false, false, true]);
        assert!(!(5..9).any(|n| tap(LEFT_SHIFT, n * 200)));
        assert!(!tap(A, 1900));
        assert!(!(10..14).any(|n| tap(LEFT_SHIFT, n * 200)));
        assert!(!tap(LEFT_SHIFT, 9000));
    }
}
