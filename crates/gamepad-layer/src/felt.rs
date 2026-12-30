use std::collections::HashMap;
use std::time::Duration;

use config::{Profile, Rumble};
use gamepads::Kind;
use gamepads::devices::Controller;
use gamepads::evdev::{Device, Effect};
use gamepads::remap::Remap;
use gamepads::uinput::Request;
use gamepads::xbox::{TriggerMotors, magnitude};

const PULSE: Duration = Duration::from_millis(150);
const PULSE_STRENGTH: f32 = 0.6;
const TAP: Duration = Duration::from_millis(50);
const TAP_STRENGTH: f32 = 0.3;
const TRIGGERS_EVERY: Duration = Duration::from_millis(50);

pub struct Felt {
    vibrates: bool,
    taps: bool,
    fresh: bool,
    pulse: Option<(i16, Duration)>,
    touched: [bool; 2],
    game: Game,
    triggers: Option<TriggerMotors>,
    sent: [u8; 2],
    sent_at: Duration,
}

impl Felt {
    pub fn new(controller: &Controller, fresh: bool) -> Felt {
        let triggers = TriggerMotors::reachable(&controller.main)
            .then(|| {
                let mut motors = TriggerMotors::open(&controller.main)?;
                motors.set([0; 2])?;
                std::io::Result::Ok(motors)
            })
            .and_then(|opened| {
                opened
                    .inspect_err(|error| {
                        eprintln!("{} keeps its triggers still: {error}", controller.name());
                    })
                    .ok()
            });
        Felt {
            vibrates: controller.main.vibrates && !controller.kind.is_rig(),
            taps: controller.kind == Kind::Steam2026,
            fresh,
            pulse: None,
            touched: [false; 2],
            game: Game::default(),
            triggers,
            sent: [0; 2],
            sent_at: Duration::ZERO,
        }
    }

    pub fn busy(&self, now: Duration) -> bool {
        self.pulse.is_some()
            || self.triggers.is_some() && (self.sent != [0; 2] || self.game.strength(now) > 0.0)
    }

    pub fn announce(
        &mut self,
        real: &Device,
        rumble: &Rumble,
        noticed: bool,
        gain: f32,
        now: Duration,
    ) {
        let connected = std::mem::take(&mut self.fresh);
        if gain > 0.0 && (connected && rumble.on_connect || noticed && rumble.with_notices) {
            self.pulse(real, [PULSE_STRENGTH; 2], PULSE, now);
        }
    }

    pub fn heard(&mut self, request: &Request, now: Duration) {
        if self.triggers.is_some() {
            self.game.heard(request, now);
        }
    }

    pub fn follow(
        &mut self,
        real: &Device,
        profile: &Profile,
        remap: &Remap,
        gain: f32,
        now: Duration,
    ) {
        if let Some((id, _)) = self.pulse.take_if(|(_, ends)| now >= *ends) {
            let _ = real.erase(id);
        }
        if self.taps && profile.pads.haptic_steps {
            let touched = remap.touched();
            let landed = landed(std::mem::replace(&mut self.touched, touched), touched);
            if gain > 0.0 && landed != [0.0; 2] {
                self.pulse(real, landed, TAP, now);
            }
        }
        let Some(motors) = &mut self.triggers else {
            return;
        };
        let strength = match profile.rumble.trigger_motors {
            true => self.game.strength(now) * gain,
            false => 0.0,
        };
        let wanted = remap.pulled().map(|pulled| magnitude(pulled * strength));
        if wanted == self.sent || now.saturating_sub(self.sent_at) < TRIGGERS_EVERY {
            return;
        }
        (self.sent, self.sent_at) = (wanted, now);
        if let Err(error) = motors.set(wanted) {
            eprintln!("the triggers stopped vibrating: {error}");
            self.triggers = None;
        }
    }

    pub fn end(&mut self) {
        if let Some(motors) = &mut self.triggers {
            let _ = motors.set([0; 2]);
        }
    }

    fn pulse(&mut self, real: &Device, [strong, weak]: [f32; 2], length: Duration, now: Duration) {
        if !self.vibrates || self.pulse.is_some() {
            return;
        }
        let mut effect = Effect::rumble(strong, weak, length);
        if let Ok(id) = real.upload(&mut effect) {
            let _ = real.play(id, true);
            self.pulse = Some((id, now + length));
        }
    }
}

fn landed(before: [bool; 2], touched: [bool; 2]) -> [f32; 2] {
    [0, 1].map(|side| match touched[side] && !before[side] {
        true => TAP_STRENGTH,
        false => 0.0,
    })
}

struct Game {
    effects: HashMap<i16, Played>,
    level: f32,
}

#[derive(Default)]
struct Played {
    effect: Effect,
    since: Option<Duration>,
}

impl Default for Game {
    fn default() -> Game {
        Game {
            effects: HashMap::new(),
            level: 1.0,
        }
    }
}

impl Game {
    fn heard(&mut self, request: &Request, now: Duration) {
        match *request {
            Request::Upload(effect) => self.effects.entry(effect.id).or_default().effect = effect,
            Request::Erase(id) => {
                self.effects.remove(&id);
            }
            Request::Play(id, playing) => {
                if let Some(played) = self.effects.get_mut(&id) {
                    played.since = playing.then_some(now);
                }
            }
            Request::Gain(level) => self.level = level as f32 / f32::from(u16::MAX),
        }
    }

    fn strength(&self, now: Duration) -> f32 {
        let (strong, weak) = self
            .effects
            .values()
            .filter(|played| played.sounds(now))
            .map(|played| played.effect.strength())
            .fold((0.0, 0.0), |sum: (f32, f32), one| {
                (sum.0 + one.0, sum.1 + one.1)
            });
        strong.max(weak).min(1.0) * self.level
    }
}

impl Played {
    fn sounds(&self, now: Duration) -> bool {
        let millis = |value: u16| Duration::from_millis(u64::from(value));
        self.since.is_some_and(|since| {
            let starts = since + millis(self.effect.delay);
            now >= starts && (self.effect.length == 0 || now < starts + millis(self.effect.length))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    #[test]
    fn what_a_game_plays_counts_until_its_effect_ends_is_stopped_or_erased() {
        let mut game = Game::default();
        let mut effect = Effect::rumble(0.2, 1.0, at(300));
        effect.id = 4;
        game.heard(&Request::Upload(effect), at(0));
        assert_eq!(game.strength(at(0)), 0.0);
        game.heard(&Request::Play(4, true), at(100));
        assert_eq!(game.strength(at(399)), 1.0);
        assert_eq!(game.strength(at(400)), 0.0);
        game.heard(&Request::Play(4, true), at(500));
        game.heard(&Request::Play(4, false), at(600));
        assert_eq!(game.strength(at(600)), 0.0);
        game.heard(&Request::Play(4, true), at(700));
        game.heard(&Request::Erase(4), at(710));
        assert_eq!(game.strength(at(720)), 0.0);
    }

    #[test]
    fn an_endless_effect_counts_until_stopped_and_the_strength_the_game_asks_lowers_it() {
        let mut game = Game::default();
        game.heard(&Request::Upload(Effect::rumble(1.0, 0.0, at(0))), at(0));
        game.heard(&Request::Play(-1, true), at(0));
        assert_eq!(game.strength(at(90_000)), 1.0);
        game.heard(&Request::Gain(0), at(90_000));
        assert_eq!(game.strength(at(90_000)), 0.0);
    }

    #[test]
    fn a_tap_is_felt_once_on_the_side_a_finger_lands_on() {
        assert_eq!(landed([false; 2], [false, true]), [0.0, TAP_STRENGTH]);
        assert_eq!(landed([false, true], [false, true]), [0.0; 2]);
        assert_eq!(landed([false, true], [true, false]), [TAP_STRENGTH, 0.0]);
    }
}
