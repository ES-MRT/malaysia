use std::f32::consts::TAU;

use config::{SnowChanges, SnowWeather};

use crate::snow::random;

const SPELLS: usize = 5;
const CLEAR: usize = 0;
const FLURRIES: usize = 1;
const SNOWFALL: usize = 2;
const STORM: usize = 4;

const SECONDS: [[f32; 2]; SPELLS] = [
    [60.0, 240.0],
    [120.0, 420.0],
    [180.0, 540.0],
    [90.0, 300.0],
    [60.0, 200.0],
];
const NEXT: [[f32; SPELLS]; SPELLS] = [
    [0.0, 0.7, 0.3, 0.0, 0.0],
    [0.3, 0.0, 0.5, 0.15, 0.05],
    [0.05, 0.3, 0.0, 0.4, 0.25],
    [0.0, 0.1, 0.4, 0.0, 0.5],
    [0.1, 0.3, 0.3, 0.3, 0.0],
];
const STRONGEST: f32 = 5.0;
const EASING_SECONDS: f32 = 18.0;
const GUST_WIDTH: f32 = 700.0;
const WIND_PERIOD: f32 = 100.0 * TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Air {
    pub flakes: f32,
    pub wind: f32,
    pub gusts: f32,
    pub fall: f32,
    pub size: f32,
    pub haze: f32,
}

const AIRS: [Air; SPELLS] = [
    Air {
        flakes: 0.0,
        wind: 10.0,
        gusts: 8.0,
        fall: 0.8,
        size: 1.0,
        haze: 0.0,
    },
    Air {
        flakes: 0.3,
        wind: 14.0,
        gusts: 14.0,
        fall: 0.8,
        size: 1.15,
        haze: 0.0,
    },
    Air {
        flakes: 0.8,
        wind: 30.0,
        gusts: 26.0,
        fall: 1.0,
        size: 1.0,
        haze: 0.0,
    },
    Air {
        flakes: 2.0,
        wind: 50.0,
        gusts: 40.0,
        fall: 1.15,
        size: 1.2,
        haze: 0.03,
    },
    Air {
        flakes: 4.0,
        wind: 280.0,
        gusts: 220.0,
        fall: 1.8,
        size: 0.95,
        haze: 0.1,
    },
];

impl Air {
    fn eased(self, target: Air, part: f32) -> Air {
        let mix = |from: f32, to: f32| from + (to - from) * part;
        Air {
            flakes: mix(self.flakes, target.flakes),
            wind: mix(self.wind, target.wind),
            gusts: mix(self.gusts, target.gusts),
            fall: mix(self.fall, target.fall),
            size: mix(self.size, target.size),
            haze: mix(self.haze, target.haze),
        }
    }
}

fn next_spell(kind: SnowWeather, spell: usize, chance: f32) -> usize {
    match kind {
        SnowWeather::Flurries => FLURRIES,
        SnowWeather::Snowfall => SNOWFALL,
        SnowWeather::Storm => STORM,
        SnowWeather::Changing => {
            let mut left = chance;
            let next = NEXT[spell].iter().position(|weight| {
                left -= weight;
                left < 0.0
            });
            next.or_else(|| NEXT[spell].iter().rposition(|weight| *weight > 0.0))
                .unwrap_or(spell)
        }
    }
}

pub(crate) struct Weather {
    kind: SnowWeather,
    spell: usize,
    left: f32,
    target: Air,
    pub air: Air,
    time: f32,
}

impl Weather {
    pub fn new(kind: SnowWeather, chance: &mut u64) -> Weather {
        let mut weather = Weather {
            kind,
            spell: FLURRIES,
            left: 0.0,
            target: AIRS[CLEAR],
            air: AIRS[CLEAR],
            time: random(chance) * 1000.0,
        };
        weather.begin(next_spell(kind, FLURRIES, 0.5), chance);
        weather.air = weather.target;
        weather
    }

    fn begin(&mut self, spell: usize, chance: &mut u64) {
        let [shortest, longest] = SECONDS[spell];
        let air = AIRS[spell];
        let side = if random(chance) < 0.5 { -1.0 } else { 1.0 };
        self.spell = spell;
        self.left = shortest + (longest - shortest) * random(chance);
        self.target = Air {
            flakes: air.flakes * (0.75 + 0.5 * random(chance)),
            wind: air.wind * side * (0.7 + 0.6 * random(chance)),
            gusts: air.gusts * (0.7 + 0.6 * random(chance)),
            ..air
        };
    }

    pub fn strength(&self) -> f32 {
        self.air.flakes / STRONGEST
    }

    pub fn advance(
        &mut self,
        kind: SnowWeather,
        changes: SnowChanges,
        delta: f32,
        pace: f32,
        chance: &mut u64,
    ) {
        let hurry = match changes {
            SnowChanges::Calm => 0.4,
            SnowChanges::Normal => 1.0,
            SnowChanges::Quick => 4.0,
        };
        self.time = (self.time + delta) % WIND_PERIOD;
        self.left -= delta * pace * hurry;
        if self.kind != kind || self.left <= 0.0 {
            self.kind = kind;
            self.begin(next_spell(kind, self.spell, random(chance)), chance);
        }
        let part = 1.0 - (-delta * pace / EASING_SECONDS).exp();
        self.air = self.air.eased(self.target, part);
    }

    pub fn wind(&self, x: f32, y: f32) -> f32 {
        let front = self.time - x / GUST_WIDTH * self.air.wind.signum();
        let gust = 0.5 * (front * 0.7).sin()
            + 0.3 * (front * 1.63 + 1.3).sin()
            + 0.2 * (front * 3.1 + 4.2).sin();
        let eddy = (self.time * 1.1 + y * 0.012 + x * 0.005).sin();
        self.air.wind + self.air.gusts * (gust * self.air.wind.signum() + 0.3 * eddy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_spell_leads_to_another_and_its_chances_add_up_to_one() {
        for (spell, weights) in NEXT.iter().enumerate() {
            assert_eq!(weights[spell], 0.0);
            assert!((weights.iter().sum::<f32>() - 1.0).abs() < 1e-5);
            for step in 0..=1000 {
                let next = next_spell(SnowWeather::Changing, spell, step as f32 / 1000.0);
                assert!(next != spell && next < SPELLS);
            }
        }
    }

    #[test]
    fn the_wind_goes_on_without_a_jump_when_its_clock_starts_again() {
        let mut weather = Weather::new(SnowWeather::Storm, &mut 7);
        weather.time = WIND_PERIOD - 1.0;
        let before = weather.wind(300.0, 200.0);
        weather.time -= WIND_PERIOD;
        assert!((weather.wind(300.0, 200.0) - before).abs() < 0.1);
    }

    #[test]
    fn a_changing_weather_goes_through_every_spell_in_a_few_hours_and_a_fixed_one_stays() {
        let mut chance = 7;
        let mut changing = Weather::new(SnowWeather::Changing, &mut chance);
        let mut storm = Weather::new(SnowWeather::Storm, &mut chance);
        let mut seen = [false; SPELLS];
        for _ in 0..6 * 3600 {
            for (weather, kind) in [
                (&mut changing, SnowWeather::Changing),
                (&mut storm, SnowWeather::Storm),
            ] {
                weather.advance(kind, SnowChanges::Normal, 1.0, 1.0, &mut chance);
            }
            seen[changing.spell] = true;
            assert_eq!(storm.spell, STORM);
            assert!(changing.air.flakes <= STRONGEST && storm.air.flakes <= STRONGEST);
        }
        assert_eq!(seen, [true; SPELLS]);
    }
}
