use config::{Pedals, Profile};

use super::Remap;
use crate::evdev::Event;
use crate::live::Axes;
use crate::shape::pedal;

pub const THROTTLE: usize = 0;
pub const BRAKE: usize = 1;
pub const CLUTCH: usize = 2;
const LIGHTEST_BRAKE: f32 = 0.05;
const BARELY_TOUCHED: f32 = 0.9;

impl Remap {
    pub fn axes(&self) -> Axes {
        self.axes
    }

    pub fn rests_high(&self, code: u16) -> bool {
        self.rests_high[usize::from(code)] == Some(true)
    }

    pub fn pressed(&self, pedals: &Pedals, which: usize) -> Option<f32> {
        let code = self.axes.pedals[which]?;
        Some(self.adjusted(pedals, which, self.seen_from_rest(code, self.level(code))))
    }

    pub fn value_when_pressed(&self, pedals: &Pedals, which: usize, part: f32) -> Option<i32> {
        let code = self.axes.pedals[which]?;
        let level = pedal(self.seen_from_rest(code, part), shape(pedals, which));
        Some(self.infos[usize::from(code)].of_level(level))
    }

    pub fn turned(&self, profile: &Profile) -> Option<f32> {
        self.axes
            .steering
            .map(|code| self.offset(code) - profile.wheel.center)
    }

    pub(super) fn note_rest(&mut self, event: Event) {
        let first = self.infos[usize::from(event.code)].level(event.value);
        self.rests_high[usize::from(event.code)].get_or_insert(first >= BARELY_TOUCHED);
    }

    pub(super) fn pedal(&self, pedals: &Pedals, which: usize, code: u16) -> f32 {
        let level = self.level(code);
        let pressed = self.seen_from_rest(code, level);
        let adjusted = self.adjusted(pedals, which, pressed);
        let level = match adjusted == pressed {
            true => level,
            false => self.seen_from_rest(code, adjusted),
        };
        pedal(level, shape(pedals, which))
    }

    fn seen_from_rest(&self, code: u16, level: f32) -> f32 {
        match self.rests_high(code) {
            true => 1.0 - level,
            false => level,
        }
    }

    fn adjusted(&self, pedals: &Pedals, which: usize, pressed: f32) -> f32 {
        match which {
            BRAKE => (pressed / pedals.brake_force.max(LIGHTEST_BRAKE)).min(1.0),
            CLUTCH => biting_halfway(pressed, pedals.bite_point.clamp(0.05, 0.95)),
            _ => pressed,
        }
    }
}

fn shape(pedals: &Pedals, which: usize) -> &config::Pedal {
    [&pedals.throttle, &pedals.brake, &pedals.clutch][which]
}

fn biting_halfway(pressed: f32, bite: f32) -> f32 {
    match pressed < bite {
        true => pressed / bite * 0.5,
        false => 0.5 + (pressed - bite) / (1.0 - bite) * 0.5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;
    use crate::codes::*;
    use crate::devices::Found;
    use crate::evdev::AbsInfo;

    const RANGE: AbsInfo = AbsInfo {
        value: 0,
        minimum: 0,
        maximum: 1000,
        fuzz: 0,
        flat: 0,
        resolution: 0,
    };

    fn pedals_resting_at(rest: i32) -> Remap {
        let found = Found {
            axes: vec![ABS_Y, ABS_Z, ABS_RZ],
            ..Found::default()
        };
        let mut remap = Remap::new(Kind::Pedals, &found, [RANGE; 0x40]);
        for code in [ABS_Y, ABS_Z, ABS_RZ] {
            move_to(&mut remap, code, rest);
        }
        remap
    }

    fn move_to(remap: &mut Remap, code: u16, value: i32) {
        remap.event(
            &config::GameControllers::default(),
            &Profile::default(),
            Event::new(crate::evdev::EV_ABS, code, value),
            std::time::Duration::ZERO,
            &mut Vec::new(),
        );
    }

    #[test]
    fn a_softer_full_brake_reaches_the_end_before_the_pedal_does() {
        let pedals = Pedals {
            brake_force: 0.5,
            ..Pedals::default()
        };
        let mut remap = pedals_resting_at(0);
        move_to(&mut remap, ABS_RZ, 250);
        assert_eq!(remap.pressed(&pedals, BRAKE), Some(0.5));
        move_to(&mut remap, ABS_RZ, 700);
        assert_eq!(remap.pressed(&pedals, BRAKE), Some(1.0));
    }

    #[test]
    fn the_clutch_is_half_way_exactly_at_its_bite_point_and_keeps_its_ends() {
        let pedals = Pedals {
            bite_point: 0.2,
            ..Pedals::default()
        };
        let mut remap = pedals_resting_at(0);
        for (value, expected) in [(0, 0.0), (200, 0.5), (1000, 1.0)] {
            move_to(&mut remap, ABS_Y, value);
            assert_eq!(remap.pressed(&pedals, CLUTCH), Some(expected));
        }
    }

    #[test]
    fn a_pedal_that_reports_its_maximum_at_rest_is_released_there_and_pressed_at_zero() {
        let pedals = Pedals::default();
        let mut remap = pedals_resting_at(1000);
        assert_eq!(remap.pressed(&pedals, CLUTCH), Some(0.0));
        assert_eq!(remap.value_when_pressed(&pedals, CLUTCH, 1.0), Some(0));
        assert_eq!(remap.value_when_pressed(&pedals, CLUTCH, 0.0), Some(1000));
        move_to(&mut remap, ABS_Y, 0);
        assert_eq!(remap.pressed(&pedals, CLUTCH), Some(1.0));
    }

    #[test]
    fn a_pedal_first_heard_half_way_down_rests_at_its_minimum_however_far_it_goes_next() {
        let mut remap = pedals_resting_at(600);
        move_to(&mut remap, ABS_Y, 1000);
        assert_eq!(remap.pressed(&Pedals::default(), CLUTCH), Some(1.0));
    }

    #[test]
    fn untouched_pedal_options_change_no_reading_whichever_way_the_pedal_rests() {
        let pedals = Pedals::default();
        for rest in [1, 1000] {
            let mut remap = pedals_resting_at(rest);
            for (which, code) in [(THROTTLE, ABS_Z), (BRAKE, ABS_RZ), (CLUTCH, ABS_Y)] {
                for value in (0..=1000).step_by(50) {
                    move_to(&mut remap, code, value);
                    let before = pedal(RANGE.level(value), shape(&pedals, which));
                    let now = remap.pedal(&pedals, which, code);
                    assert_eq!(RANGE.of_level(now), RANGE.of_level(before));
                }
            }
        }
    }
}
