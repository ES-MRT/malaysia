use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::spring::REDUCED_MOTION;

const FADE: Duration = Duration::from_millis(ctdesign::DURATION_BASE);

pub struct FocusFade {
    from: f32,
    to: f32,
    started: Instant,
}

impl FocusFade {
    pub fn resting(main: bool, now: Instant) -> FocusFade {
        let focus = f32::from(u8::from(main));
        FocusFade {
            from: focus,
            to: focus,
            started: now,
        }
    }

    fn at(&self, now: Instant) -> f32 {
        let progress =
            (now.duration_since(self.started).as_secs_f32() / FADE.as_secs_f32()).min(1.0);
        let eased = ctdesign::ease_in_out(progress);
        self.from * (1.0 - eased) + self.to * eased
    }

    pub fn toward(&mut self, main: bool, now: Instant) -> f32 {
        let resting = FocusFade::resting(main, now);
        if REDUCED_MOTION.load(Ordering::Relaxed) {
            *self = resting;
        } else if self.to != resting.to {
            *self = FocusFade {
                from: self.at(now),
                ..resting
            };
        }
        self.at(now)
    }
}
