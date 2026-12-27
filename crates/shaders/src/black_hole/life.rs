pub const BORN: f32 = 7.2;
const BURSTS: f32 = 3.4;
const DIES: f32 = BURSTS / BORN;
const LONG_AGO: f32 = 99.0;
const SKY_SECONDS: f32 = 1.3;
const SPARK_SECONDS: f32 = 1.0;
const HOLE_LEAVES: f32 = 1.15;
const HOLE_ENTERS: f32 = 2.0;
const STAR_LEAVES: f32 = 2.4;
const LEAST_MASS: f32 = 0.0005;
const STAR: f32 = 5.2;
const TALLEST_STAR: f32 = 0.27;
const HOTTEST: f32 = 2.6;
const YOUNG: f32 = 3300.0;
const OLD: f32 = 2350.0;
const HOTTER: f32 = 6000.0;

pub fn smooth(part: f32) -> f32 {
    let part = part.clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

fn flash(seconds: f32, rise: f32, fade: f32) -> f32 {
    smooth(seconds / rise) * (-(seconds - rise).max(0.0) / fade).exp()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Life {
    pub part: f32,
    pub leaving: bool,
    pub again: bool,
    pub waits: f32,
    pub sky: f32,
    since_burst: f32,
    since_spark: f32,
}

pub struct Shape {
    pub gas: f32,
    pub mass: f32,
    pub widened: f32,
    pub falling: f32,
    pub star: [f32; 4],
    pub burst: [f32; 4],
}

impl Life {
    pub const UNBORN: Life = Life {
        part: 0.0,
        leaving: true,
        again: false,
        waits: 0.0,
        sky: 0.0,
        since_burst: LONG_AGO,
        since_spark: LONG_AGO,
    };

    pub fn gone(&self) -> bool {
        self.leaving && self.part == 0.0 && self.sky == 0.0 && self.since_spark > SPARK_SECONDS
    }

    pub fn changing(&self) -> bool {
        match self.leaving {
            true => !self.gone(),
            false => self.part < 1.0 || self.sky < 1.0,
        }
    }

    pub fn skip_star(&mut self) {
        self.part = DIES;
    }

    pub fn settle(&mut self) {
        let whole = match self.leaving && !self.again {
            true => 0.0,
            false => 1.0,
        };
        *self = Life {
            part: whole,
            sky: whole,
            leaving: whole == 0.0,
            ..Life::UNBORN
        };
    }

    pub fn advance(&mut self, delta: f32) {
        if self.waits > 0.0 {
            self.waits -= delta;
            return;
        }
        let star = self.part < DIES;
        self.since_burst += delta;
        self.since_spark += delta;
        if !self.leaving {
            let pace = match star || self.since_burst < LONG_AGO {
                true => 1.0,
                false => HOLE_ENTERS,
            };
            self.part = (self.part + delta / BORN * pace).min(1.0);
            if star && self.part >= DIES {
                self.since_burst = 0.0;
            }
        } else if self.part > 0.0 {
            let pace = if star { STAR_LEAVES } else { HOLE_LEAVES };
            self.part = (self.part - delta / BORN * pace).max(0.0);
            if !star && self.part <= DIES {
                self.part = 0.0;
                self.since_spark = 0.0;
            }
        }
        let step = match self.leaving && self.part < DIES + 0.14 {
            true => -delta,
            false => delta,
        };
        self.sky = (self.sky + step / SKY_SECONDS).clamp(0.0, 1.0);
        if self.again && self.part == 0.0 && self.sky == 0.0 {
            (self.again, self.leaving) = (false, false);
        }
    }

    pub fn shape(&self, scale: f32, [width, height]: [f32; 2]) -> Shape {
        let seconds = self.part * BORN;
        let gas = smooth((seconds - 4.0) / 3.1);
        let falling = 2.4 * (-self.since_burst / 1.2).exp();
        let mass = match seconds < BURSTS {
            true => LEAST_MASS,
            false => LEAST_MASS + (1.0 - LEAST_MASS) * smooth((seconds - BURSTS) / 1.1),
        };
        let star = match seconds < BURSTS {
            true => {
                let swollen = smooth((seconds - 0.4) / 2.5);
                let sinking = ((seconds - 2.95) / 0.45).max(0.0).powi(2);
                let largest = (STAR * scale).min(TALLEST_STAR * height);
                let grown = 0.13 * smooth(seconds / 0.6) + 0.87 * swollen;
                let beating = 1.0 + 0.025 * swollen * (seconds * 6.0).sin();
                [
                    largest * grown * beating * (1.0 - sinking),
                    YOUNG - (YOUNG - OLD) * smooth((seconds - 0.3) / 2.0) + HOTTER * sinking,
                    3.0 + 1.6 * (1.0 - swollen) + 4.0 * sinking,
                    seconds,
                ]
            }
            false => [0.0; 4],
        };
        let since = self.since_burst;
        let explosion = HOTTEST * flash(since, 0.22, 0.42);
        let spark = 0.75 * flash(self.since_spark, 0.12, 0.16);
        let light = explosion + spark;
        let wide = match light > 0.0 {
            true => (explosion * 0.30 + spark * 0.06) / light * height,
            false => 1.0,
        };
        let shell = 0.03 + 0.97 * (1.0 - (-since / 1.15).exp());
        let strength =
            2.2 * smooth(since / 0.15) * (-since / 0.95).exp() * smooth((4.6 - since) / 1.5);
        Shape {
            gas,
            mass,
            widened: 0.3 + 0.7 * gas,
            falling,
            star,
            burst: [shell * 0.66 * width, strength, light, wide],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f32 = 1.0 / 60.0;

    fn run(life: &mut Life, seconds: f32) {
        for _ in 0..(seconds / STEP) as usize {
            life.advance(STEP);
        }
    }

    #[test]
    fn a_star_becomes_a_whole_hole_and_a_hole_that_leaves_is_gone_after_its_last_spark() {
        let mut life = Life::UNBORN;
        assert!(life.gone());
        life.leaving = false;
        run(&mut life, BORN + 0.1);
        assert!(!life.changing());
        life.leaving = true;
        run(&mut life, 3.6);
        assert!(!life.gone());
        run(&mut life, 1.8);
        assert!(life.gone());
    }

    #[test]
    fn a_hole_without_its_star_is_whole_in_two_seconds_and_nothing_bursts() {
        let mut life = Life {
            leaving: false,
            ..Life::UNBORN
        };
        life.skip_star();
        for _ in 0..120 {
            life.advance(STEP);
            let shape = life.shape(50.0, [1600.0, 1000.0]);
            assert_eq!((shape.star[0], shape.burst[2]), (0.0, 0.0));
            assert!(shape.burst[1] < 0.001);
        }
        assert!(!life.changing());
    }

    #[test]
    fn turning_around_at_any_moment_never_jumps() {
        let screen = [1600.0, 1000.0];
        for turned in 1..80 {
            let mut life = Life {
                leaving: false,
                ..Life::UNBORN
            };
            run(&mut life, turned as f32 / 10.0);
            for _ in 0..3 {
                life.leaving = !life.leaving;
                let before = life.shape(50.0, screen);
                life.advance(STEP);
                let after = life.shape(50.0, screen);
                assert!((after.gas - before.gas).abs() < 0.05);
                assert!((after.mass - before.mass).abs() < 0.05);
                assert!((after.burst[2] - before.burst[2]).abs() < 0.5);
            }
        }
    }

    #[test]
    fn a_hole_born_again_goes_first_and_ends_whole() {
        let mut life = Life {
            leaving: false,
            ..Life::UNBORN
        };
        life.settle();
        (life.again, life.leaving) = (true, true);
        run(&mut life, 5.0);
        assert!(!life.leaving && life.part < 1.0);
        run(&mut life, BORN);
        assert!(!life.changing());
    }
}
