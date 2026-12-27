use std::f64::consts::TAU;

use super::camera::{EARTH_PLACE, ON_THE_MOON, Owner, WHOLE_SYSTEM};
use super::creatures::Rebirth;
use super::math::{dot, eased, minus, mixed, plus, tilted, times, toward, way, wrapped};
use super::signals::with;
use super::system::{EARTH, WORLD};
use super::universe::{SolarNotice, Universe, faded};

pub const CAPE_CANAVERAL: [f64; 2] = [28.4, -80.6];
const DARK_SECONDS: f64 = 12.0;
const HELD_AT: f64 = 11.5;
const LONGEST_HOLD: f64 = 12.0;

pub struct Heaven {
    from: usize,
    left_earth: bool,
    pub rebirth: Option<Box<Rebirth>>,
    noticed: usize,
    held: f64,
}

const NOTICES: [(f64, SolarNotice); 4] = [
    (5.5, SolarNotice::Destination),
    (13.4, SolarNotice::Boarded),
    (22.0, SolarNotice::Speeding),
    (120.0, SolarNotice::NewUniverse),
];

impl Heaven {
    pub fn seen_from(place: usize) -> Heaven {
        Heaven {
            from: place,
            left_earth: false,
            rebirth: None,
            noticed: 0,
            held: 0.0,
        }
    }

    pub fn counter(&self, whole: f64, rush: f64) -> Option<f64> {
        let seconds = whole - DARK_SECONDS;
        match &self.rebirth {
            None if seconds > 72.0 => Some(f64::INFINITY),
            None => (seconds >= 9.0).then_some(rush),
            Some(_) => (rush > 1.0).then_some(rush),
        }
    }

    pub fn whitens(&self, whole: f64) -> bool {
        (94.0..111.7).contains(&whole)
    }
}

impl Universe {
    pub(super) fn run_heaven(&mut self, heaven: &mut Heaven, whole: f64, delta: f64) -> f64 {
        while let Some((at, notice)) = NOTICES.get(heaven.noticed)
            && whole > *at
        {
            heaven.noticed += 1;
            self.held_by_notice = *notice == SolarNotice::Destination && self.options.notices;
            self.notify(*notice);
        }
        let mut whole = whole;
        if self.held_by_notice && whole > HELD_AT && heaven.held < LONGEST_HOLD {
            heaven.held += delta;
            whole = HELD_AT;
        }
        let seconds = whole - DARK_SECONDS;
        let up = |from: f64, to: f64| eased(seconds, from, to);
        let place = self.viewer.place;
        if seconds < 9.0 {
            self.turn_florida_to_the_night(seconds, delta);
        }
        if !heaven.left_earth && (9.0..27.0).contains(&seconds) {
            if place == ON_THE_MOON {
                self.viewer.pitch = 0.16 * up(9.0, 26.0);
                self.goal_zoom = -0.35 * up(9.0, 26.0);
            } else {
                self.viewer.yaw += up(9.0, 26.0) - eased(seconds - delta, 9.0, 26.0);
                self.goal_zoom = -0.95 * up(9.0, 26.0);
            }
        }
        self.light_the_cross(seconds, matches!(place, EARTH_PLACE | ON_THE_MOON));
        if heaven.rebirth.is_none() {
            self.rush = match seconds < 9.0 {
                true => 1.0,
                false => (15.0 * ((seconds - 9.0) / 49.0).powf(2.1)).exp(),
            };
        }
        if seconds > 52.0 && !heaven.left_earth {
            heaven.left_earth = true;
            self.viewer.place = WHOLE_SYSTEM;
            self.viewer.yaw = 0.0;
            self.viewer.pitch = 0.0;
            self.goal_zoom = 0.0;
            self.travel(true);
        }
        let running_out = 1.0 - up(81.0, 81.4);
        self.system.blur = up(55.0, 71.0) * running_out;
        if seconds > 70.0 && heaven.rebirth.is_none() {
            self.system.closeness = (1.0 - up(70.0, 80.0)).max(0.012);
        }
        let flood = if seconds < 78.0 {
            0.0
        } else if seconds < 99.0 {
            5.4 * up(78.0, 81.4).powi(2)
        } else {
            5.4 * (1.0 - up(99.0, 105.0)).powi(2)
        };
        let whiteness = match seconds < 81.4 {
            true => 0.0,
            false => 1.0 - up(100.0, 107.0),
        };
        self.signals.reset[0] = up(24.0, 56.0) * running_out;
        self.signals.reset[1] = flood;
        self.signals.reset[2] = whiteness;
        self.signals.birth_star = 1.3 * faded(seconds, [71.0, 80.0], [100.0, 108.0]);
        if seconds > 81.8 && heaven.rebirth.is_none() {
            heaven.rebirth = Some(Box::new(self.start_over(heaven.from)));
        }
        if let Some(rebirth) = &heaven.rebirth {
            self.rush = match seconds < 99.0 {
                true => 1.0,
                false => (22.0 * (1.0 - up(99.0, 117.0)).powf(1.6)).exp(),
            };
            self.signals.reset[0] = match seconds < 99.0 {
                true => 0.0,
                false => 0.45 * (1.0 - up(103.0, 113.0)),
            };
            self.run_rebirth(rebirth, seconds);
        }
        whole
    }

    fn turn_florida_to_the_night(&mut self, seconds: f64, delta: f64) {
        let earth = self.system.places[EARTH];
        let turn =
            |angle: f64| wrapped(angle) * toward(1.1, delta) * (1.0 - eased(seconds, 7.0, 9.0));
        let toward_eye = way(minus(self.viewer.shot.at, earth));
        let night = way(plus(times(toward_eye, 0.75), times(way(earth), 0.45)));
        let level = tilted(night, -WORLD[EARTH].tilt);
        let left =
            -CAPE_CANAVERAL[1].to_radians() - level[2].atan2(level[0]) - self.system.spun(EARTH);
        self.system.offsets[EARTH] += turn(left);
        let phase = match self.viewer.place {
            ON_THE_MOON => 1.75,
            _ => 0.0,
        };
        let part = toward(1.1, delta) * (1.0 - eased(seconds, 7.0, 9.0));
        self.steering = self.trip.is_none().then_some((phase, part));
    }

    fn light_the_cross(&mut self, seconds: f64, near: bool) {
        let [latitude, longitude] = CAPE_CANAVERAL;
        let florida = self.system.on_world(EARTH, latitude, longitude);
        let place = plus(
            self.system.places[EARTH],
            times(florida, self.system.radii[EARTH] * 1.004),
        );
        let offset = minus(place, self.viewer.shot.at);
        let light = match dot(florida, offset) < 0.0 {
            true => faded(seconds, [0.0, 1.6], [8.5, 12.0]) * if near { 1.0 } else { 0.35 },
            false => 0.0,
        };
        self.signals.cross_light = with(way(offset), light);
    }

    fn start_over(&mut self, place: usize) -> Rebirth {
        let rebirth = self.deal_rebirth();
        self.most_rush = 1.0;
        self.rush = 1.0;
        self.system.turned = 0.0;
        self.system.belt_turned = 0.0;
        self.system.world_seconds = 40.0;
        self.system.month = 2.2;
        self.system.closeness = 1.0;
        self.signals.reset[3] = 1.0 + (self.chance.part() * 50.0).floor();
        for start in &mut self.system.starts {
            *start = self.chance.part() * TAU;
        }
        self.trip = None;
        self.viewer.place = place;
        self.viewer.shot.owner = Owner::World(EARTH);
        self.viewer.shot.grown = 0.0;
        self.system.grown = 0.0;
        self.viewer.yaw = 0.0;
        self.viewer.pitch = 0.0;
        self.viewer.zoom = 0.0;
        self.goal_zoom = 0.0;
        self.viewer.since = self.system.seconds;
        self.system.moon_away = f64::from(u8::from(place == ON_THE_MOON));
        self.system.settle();
        if place == ON_THE_MOON {
            self.system.land(true);
        }
        self.viewer.shot = self.pose();
        rebirth
    }

    fn run_rebirth(&mut self, rebirth: &Rebirth, seconds: f64) {
        self.signals.newborn_light = faded(seconds, [99.0, 104.0], [116.0, 121.0]);
        self.signals.newborn = std::array::from_fn(|index| {
            let [x, y, width] = rebirth.galaxies[index];
            let start = 99.0 + index as f64 * 0.8;
            let grown = eased(seconds, start, 107.0 + index as f64 * 1.5);
            let direction = self.viewer.spread_way(x * grown, 0.15 + (y - 0.15) * grown);
            with(direction, width * (0.25 + 0.75 * grown))
        });
        self.fill_with_life(rebirth, seconds);
    }

    pub(super) fn falling(
        &self,
        [x, y]: [f64; 2],
        part: f64,
        depth: f64,
        aside: f64,
    ) -> ([f64; 3], f64) {
        let eye = self.viewer.shot.at;
        let earth = self.system.places[EARTH];
        let radius = self.system.radii[EARTH];
        let from = times(self.viewer.way_to(x, y, None), depth);
        let sideways = times(self.viewer.axes()[0], aside * radius * 3.0);
        let facing = way(plus(minus(eye, earth), sideways));
        let ground = minus(plus(earth, times(facing, radius)), eye);
        let offset = mixed(from, ground, part);
        let distance = super::math::length(offset);
        (times(offset, 1.0 / distance), distance)
    }
}
