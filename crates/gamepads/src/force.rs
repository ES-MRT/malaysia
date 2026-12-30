use std::time::Duration;

use config::Force;

use crate::evdev::{
    Effect, FF_CONSTANT, FF_DAMPER, FF_FRICTION, FF_INERTIA, FF_PERIODIC, FF_RAMP, FF_RUMBLE,
    FF_SPRING, unit,
};

pub const ROOM_PAST_THE_STOP: u16 = 40;
const HARD_AFTER: f32 = 15.0;
const EASED_A_SECOND: f32 = 1.0;
const FULL: f32 = i16::MAX as f32;

pub fn shaped(mut effect: Effect, force: &Force, strength: f32) -> Effect {
    let sign = if force.invert { -1.0 } else { 1.0 };
    let words = &mut effect.payload.0;
    let scale = |word: &mut u16, factor: f32| {
        *word = (f32::from(*word as i16) * factor).round() as i16 as u16;
    };
    let scale_unsigned = |word: &mut u16, factor: f32| {
        *word = (f32::from(*word) * factor).round() as u16;
    };
    match effect.kind {
        FF_CONSTANT => {
            words[0] = raised(words[0], force.minimum);
            scale(&mut words[0], sign * strength);
            scale(&mut words[2], strength);
            scale(&mut words[4], strength);
        }
        FF_RAMP => {
            scale(&mut words[0], sign * strength);
            scale(&mut words[1], sign * strength);
            scale(&mut words[3], strength);
            scale(&mut words[5], strength);
        }
        FF_PERIODIC => {
            let road = force.road * strength;
            scale(&mut words[2], sign * road);
            scale(&mut words[3], sign * road);
            scale(&mut words[6], road);
            scale(&mut words[8], road);
        }
        FF_RUMBLE => {
            scale_unsigned(&mut words[0], force.road * strength);
            scale_unsigned(&mut words[1], force.road * strength);
        }
        FF_SPRING | FF_DAMPER | FF_FRICTION | FF_INERTIA => {
            for axis in words[..12].chunks_mut(6) {
                scale_unsigned(&mut axis[0], strength);
                scale_unsigned(&mut axis[1], strength);
                scale(&mut axis[2], strength);
                scale(&mut axis[3], strength);
            }
        }
        _ => {}
    }
    effect
}

fn raised(level: u16, minimum: f32) -> u16 {
    let level = f32::from(level as i16);
    if level == 0.0 || minimum == 0.0 {
        return level as i16 as u16;
    }
    let share = (level.abs() / FULL).min(1.0);
    ((minimum + (1.0 - minimum) * share) * FULL * level.signum()) as i16 as u16
}

pub fn resisting(kind: u16, level: f32) -> Effect {
    let mut effect = Effect::condition(kind, level, Duration::ZERO);
    for axis in effect.payload.0[..12].chunks_mut(6) {
        axis[..2].fill(unit(level));
    }
    effect
}

pub fn towards_the_right(effect: &Effect) -> f32 {
    let angle = f32::from(effect.direction) / 65536.0 * std::f32::consts::TAU;
    match effect.kind {
        FF_CONSTANT => -f32::from(effect.payload.0[0] as i16) / FULL * angle.sin(),
        _ => 0.0,
    }
}

pub fn stop_at_the_end(turned: f32, driver_degrees: u16, rotation: u16) -> f32 {
    let past = (turned.abs() * f32::from(driver_degrees) - f32::from(rotation)) / 2.0;
    -turned.signum() * (past / HARD_AFTER).clamp(0.0, 1.0)
}

pub fn within_the_total(stop: f32, already: f32) -> f32 {
    match stop * already > 0.0 {
        true => stop.signum() * stop.abs().min((1.0 - already.abs()).max(0.0)),
        false => stop,
    }
}

pub fn share_left_by(own: &[f32]) -> f32 {
    1.0 / (1.0 + own.iter().sum::<f32>())
}

pub fn eased(now: f32, target: f32, elapsed: Duration) -> f32 {
    let step = EASED_A_SECOND * elapsed.as_secs_f32();
    now + (target - now).clamp(-step, step)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evdev::Payload;

    fn effect(kind: u16, words: &[u16]) -> Effect {
        let mut payload = Payload::default();
        payload.0[..words.len()].copy_from_slice(words);
        Effect {
            kind,
            direction: 0x4000,
            payload,
            ..Effect::default()
        }
    }

    fn signed(level: i16) -> u16 {
        level as u16
    }

    #[test]
    fn untouched_forces_leave_every_effect_of_a_game_bit_for_bit() {
        let words = [
            signed(-32768),
            7,
            signed(-9),
            4,
            65535,
            6,
            7,
            signed(-32767),
            9,
            10,
            11,
            12,
        ];
        for kind in FF_RUMBLE..=FF_RAMP {
            let asked = effect(kind, &words);
            assert_eq!(shaped(asked, &Force::default(), 1.0), asked, "{kind:x}");
        }
    }

    #[test]
    fn a_minimum_force_lifts_the_softest_push_keeps_the_hardest_and_leaves_rest_at_rest() {
        let force = Force {
            minimum: 0.1,
            ..Force::default()
        };
        let level = |asked| {
            shaped(effect(FF_CONSTANT, &[signed(asked)]), &force, 1.0)
                .payload
                .0[0]
        };
        assert_eq!(level(0) as i16, 0);
        assert!((3276..=3280).contains(&(level(1) as i16)));
        assert!((-3280..=-3276).contains(&(level(-1) as i16)));
        assert_eq!(level(32767) as i16, 32767);
        assert!((level(-32768) as i16) <= -32766);
    }

    #[test]
    fn an_inverted_force_turns_pushes_round_but_never_a_spring_that_would_flee_the_centre() {
        let force = Force {
            invert: true,
            ..Force::default()
        };
        let constant = shaped(effect(FF_CONSTANT, &[signed(900)]), &force, 1.0);
        assert_eq!(constant.payload.0[0] as i16, -900);
        let spring = effect(FF_SPRING, &[500, 500, signed(300), signed(300)]);
        assert_eq!(shaped(spring, &force, 1.0), spring);
    }

    #[test]
    fn road_effects_soften_vibrations_and_not_the_steady_pull() {
        let force = Force {
            road: 0.5,
            ..Force::default()
        };
        let sine = shaped(effect(FF_PERIODIC, &[0x5a, 60, 1000, 200]), &force, 1.0);
        assert_eq!(sine.payload.0[..4], [0x5a, 60, 500, 100]);
        let rumble = shaped(effect(FF_RUMBLE, &[40000, 20000]), &force, 1.0);
        assert_eq!(rumble.payload.0[..2], [20000, 10000]);
        let constant = effect(FF_CONSTANT, &[1000]);
        assert_eq!(shaped(constant, &force, 1.0), constant);
    }

    #[test]
    fn a_driver_without_its_own_strength_gets_every_effect_already_scaled() {
        let force = Force::default();
        let constant = shaped(effect(FF_CONSTANT, &[1000]), &force, 0.5);
        assert_eq!(constant.payload.0[0], 500);
        let damper = shaped(effect(FF_DAMPER, &[1000, 1000, 600, 600]), &force, 0.5);
        assert_eq!(damper.payload.0[..4], [500, 500, 300, 300]);
    }

    #[test]
    fn the_soft_stop_pushes_back_only_past_the_chosen_rotation_and_harder_further_out() {
        assert_eq!(stop_at_the_end(500.0 / 580.0, 580, 540), 0.0);
        let right = stop_at_the_end(555.0 / 580.0, 580, 540);
        assert!((right + 0.5).abs() < 0.01);
        assert!((stop_at_the_end(-555.0 / 580.0, 580, 540) - 0.5).abs() < 0.01);
        assert_eq!(stop_at_the_end(1.0, 580, 540), -1.0);
        assert_eq!(stop_at_the_end(1.0, 540, 540), 0.0);
    }

    #[test]
    fn a_push_of_ours_and_the_games_push_the_same_way_stay_inside_the_total() {
        assert_eq!(within_the_total(-1.0, -0.75), -0.25);
        assert_eq!(within_the_total(-1.0, -1.5).abs(), 0.0);
        assert_eq!(within_the_total(-1.0, 0.75), -1.0);
        let own = [0.3, 0.2, 0.0];
        let left = share_left_by(&own);
        assert!((left * (1.0 + 0.3 + 0.2) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_push_is_read_by_where_it_points() {
        let left = effect(FF_CONSTANT, &[signed(32767)]);
        assert!((towards_the_right(&left) + 1.0).abs() < 1e-3);
        let right = Effect {
            direction: 0xc000,
            ..left
        };
        assert!((towards_the_right(&right) - 1.0).abs() < 1e-3);
        let ours = Effect::constant(0.5, Duration::ZERO);
        assert!((towards_the_right(&ours) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn a_force_of_ours_takes_a_second_to_reach_full_and_as_long_to_go() {
        let quarter = Duration::from_millis(250);
        assert_eq!(eased(0.0, 1.0, quarter), 0.25);
        assert_eq!(eased(0.9, 1.0, quarter), 1.0);
        assert_eq!(eased(0.5, 0.0, quarter), 0.25);
    }
}
