use std::time::Duration;

use crate::spring::Spring;
use crate::state::State;

const SCALE: f64 = design::CURSOR_SHAKE_SCALE as f64;
const OMEGA: f64 = design::CURSOR_SHAKE_OMEGA as f64;
const DAMPING: f64 = design::CURSOR_SHAKE_DAMPING as f64;
const MIN_STEP: f64 = design::CURSOR_SHAKE_MIN_STEP as f64;
const MIN_SWING: f64 = design::CURSOR_SHAKE_MIN_SWING as f64;
const MAX_SWING: Duration = Duration::from_millis(design::CURSOR_SHAKE_MAX_SWING_MS);

pub struct Shake {
    pub enabled: bool,
    pub size: f64,
    direction: f64,
    swing: f64,
    reversals: u32,
    last_reversal: Duration,
    target: f64,
    growth: Spring,
}

impl Shake {
    pub fn new(enabled: bool, size: f64) -> Shake {
        Shake {
            enabled,
            size,
            direction: 0.0,
            swing: 0.0,
            reversals: 0,
            last_reversal: Duration::ZERO,
            target: 1.0,
            growth: Spring::resting(1.0),
        }
    }

    pub fn observe(&mut self, step: f64, now: Duration) {
        if !self.enabled || step.abs() < MIN_STEP {
            return;
        }
        let direction = step.signum();
        if direction == self.direction {
            self.swing += step.abs();
            return;
        }
        let quick = now.saturating_sub(self.last_reversal) <= MAX_SWING;
        self.reversals = match self.swing >= MIN_SWING && quick {
            true => self.reversals + 1,
            false => 0,
        };
        self.direction = direction;
        self.swing = step.abs();
        self.last_reversal = now;
    }

    fn shaking(&self, now: Duration) -> bool {
        self.reversals >= design::CURSOR_SHAKE_REVERSALS
            && now.saturating_sub(self.last_reversal) <= MAX_SWING
    }

    pub fn scale(&self) -> f64 {
        self.size * self.growth.value
    }

    pub fn detail(&self) -> f64 {
        self.size * self.growth.value.ceil()
    }
}

impl State {
    pub fn advance_shake(&mut self, now: Duration) {
        let shake = &mut self.shake;
        let target = match shake.shaking(now) {
            true => SCALE,
            false => 1.0,
        };
        if target != shake.target {
            shake.growth.retarget(OMEGA, DAMPING, shake.target, now);
            shake.target = target;
            if target == SCALE {
                tracing::info!("pointer enlarged: shake to locate");
            }
        }
        let stride = design::pointers::ARROW.size.1
            * shake.size
            * SCALE
            * self.output.current_scale().fractional_scale();
        let moving = shake.growth.advance(OMEGA, DAMPING, target, now, stride) == Some(true);
        self.needs_redraw |= moving || target == SCALE;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shaken(steps: &[f64], every: Duration) -> Shake {
        let mut shake = Shake::new(true, 1.0);
        for (index, step) in steps.iter().enumerate() {
            shake.observe(*step, every * index as u32);
        }
        shake
    }

    fn last(steps: &[f64], every: Duration) -> Duration {
        every * (steps.len() as u32 - 1)
    }

    const SIDE_TO_SIDE: [f64; 8] = [60.0, 60.0, -60.0, -60.0, 60.0, 60.0, -60.0, -60.0];

    #[test]
    fn three_quick_wide_reversals_are_a_shake_until_the_next_swing_is_late() {
        let every = Duration::from_millis(40);
        let shake = shaken(&SIDE_TO_SIDE, every);
        let end = last(&SIDE_TO_SIDE, every);
        assert!(shake.shaking(end));
        assert!(!shake.shaking(end + every * 2 + MAX_SWING));
    }

    #[test]
    fn slow_reversals_are_not_a_shake() {
        let every = Duration::from_millis(200);
        let shake = shaken(&SIDE_TO_SIDE, every);
        assert!(!shake.shaking(last(&SIDE_TO_SIDE, every)));
    }

    #[test]
    fn narrow_swings_and_jitter_are_not_a_shake() {
        let every = Duration::from_millis(10);
        let narrow = [5.0, -5.0, 5.0, -5.0, 5.0, -5.0, 5.0, -5.0];
        assert!(!shaken(&narrow, every).shaking(last(&narrow, every)));
        let jitter = [1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0];
        assert!(!shaken(&jitter, every).shaking(last(&jitter, every)));
    }

    #[test]
    fn a_long_stroke_before_the_reversals_does_not_count_as_a_swing() {
        let every = Duration::from_millis(40);
        let mut steps = vec![60.0; 20];
        steps.extend([-60.0, -60.0, 60.0, 60.0]);
        assert!(!shaken(&steps, every).shaking(last(&steps, every)));
    }

    #[test]
    fn a_disabled_shake_never_starts() {
        let every = Duration::from_millis(40);
        let mut shake = Shake::new(false, 1.0);
        for (index, step) in SIDE_TO_SIDE.iter().enumerate() {
            shake.observe(*step, every * index as u32);
        }
        assert!(!shake.shaking(last(&SIDE_TO_SIDE, every)));
    }
}
