use std::f64::consts::TAU;

use config::SolarEvent;

use super::camera::{BELT, EARTH_PLACE, MOON_PLACE, ON_THE_MOON, Owner, WHOLE_SYSTEM, point_of};
use super::events::Happening;
use super::math::{
    Vector, around, dot, eased, from_globe, length, minus, mixed, plus, tilted, times, toward, way,
    wrapped,
};
use super::signals::{Drifter, with};
use super::system::{CERES_YEAR, EARTH, MOON_MONTH, SATURN, System, WORLD};
use super::universe::{Universe, faded};

const FLIGHT: f64 = 26.0;
const LEAST_SEEN: f64 = 18.0;
const KRYPTONIAN: f64 = 12.0;
const KANSAS: [f64; 2] = [39.0, -96.0];
const MOUNTAINS: [f64; 2] = [31.0, 103.0];
const NAMES: [[&str; 4]; 2] = [
    [
        "krypton-enters",
        "krypton-baby",
        "krypton-heads",
        "krypton-landed",
    ],
    [
        "saiyan-enters",
        "saiyan-baby",
        "saiyan-heads",
        "saiyan-landed",
    ],
];

pub struct Capsule {
    saiyan: bool,
    radius: f64,
    watched_from: Vector,
    through: Vector,
    start: f64,
    seen_part: f64,
    lands_on_the_map: bool,
    turn_left: f64,
}

struct Line {
    beside: f64,
    foot: Vector,
    along: Vector,
}

impl Line {
    fn new(from: Vector, to: Vector, eye: Vector) -> Line {
        let along = way(minus(to, from));
        let foot = plus(from, times(along, dot(minus(eye, from), along)));
        Line {
            beside: length(minus(foot, eye)) + 1e-6,
            foot,
            along,
        }
    }

    fn at(&self, angle: f64) -> Vector {
        plus(self.foot, times(self.along, self.beside * angle.tan()))
    }

    fn angle(&self, point: Vector) -> f64 {
        (dot(minus(point, self.foot), self.along) / self.beside).atan()
    }
}

impl Capsule {
    pub fn name(&self, seconds: f64) -> &'static str {
        let step = match seconds {
            ..9.0 => 0,
            ..16.0 => 1,
            ..FLIGHT => 2,
            _ => 3,
        };
        NAMES[usize::from(self.saiyan)][step]
    }

    fn flown(&self, seconds: f64) -> f64 {
        let seconds = seconds.clamp(0.0, FLIGHT);
        let seen = self.seen_part;
        if seen > LEAST_SEEN / FLIGHT {
            seconds / FLIGHT
        } else if seconds < LEAST_SEEN {
            seen * seconds / LEAST_SEEN
        } else {
            seen + (1.0 - seen) * (seconds - LEAST_SEEN) / (FLIGHT - LEAST_SEEN)
        }
    }
}

fn kept_outside(system: &System, point: Vector) -> Vector {
    (0..WORLD.len()).fold(point, |point, world| {
        let offset = minus(point, system.places[world]);
        let margin = if world == EARTH { 1.003 } else { 1.1 };
        let least = system.radii[world] * margin;
        match length(offset) {
            away if away < least => plus(system.places[world], times(offset, least / away)),
            _ => point,
        }
    })
}

impl Universe {
    fn future_earth(&self, place: usize, seconds: f64) -> Vector {
        let earth = self.system.places[EARTH];
        let pace = self.year_pace() * seconds;
        let own_year = match place {
            EARTH_PLACE => return earth,
            MOON_PLACE | ON_THE_MOON => {
                let month_pace = match self.viewer.place {
                    ON_THE_MOON => 0.1,
                    MOON_PLACE => 0.35,
                    _ => 1.0,
                };
                let month = f64::from(self.options.speed) * TAU / MOON_MONTH * month_pace;
                let moon = self
                    .system
                    .moon_place(EARTH, self.system.month + month * seconds);
                let offset = around(minus(earth, moon), pace);
                return plus(offset, self.system.moon);
            }
            BELT => CERES_YEAR,
            WHOLE_SYSTEM | 1 => 0.0,
            world => 1.0 / WORLD[world - 1].year,
        };
        around(earth, pace * (own_year - 1.0))
    }

    pub(super) fn launch_capsule(&mut self, event: SolarEvent) -> Capsule {
        let place = self.viewer.place;
        let base = point_of(&self.system, place);
        let eye = self.viewer.shot.at;
        let on_moon = place == ON_THE_MOON;
        let subject = if on_moon {
            self.system.places[EARTH]
        } else {
            base
        };
        let depth = length(minus(subject, eye)) * 0.45;
        let target = self.future_earth(place, FLIGHT * self.options.times_longer(event));
        let right = self.viewer.axes()[0];
        let side = match dot(minus(self.system.places[EARTH], eye), right) > 0.0 {
            true => -1.0,
            false => 1.0,
        };
        let size = if place == WHOLE_SYSTEM { 0.075 } else { 0.10 };
        let mut capsule = Capsule {
            saiyan: event == SolarEvent::SaiyanPod,
            radius: size * depth,
            watched_from: minus(eye, base),
            through: [0.0; 3],
            start: 0.0,
            seen_part: 1.0,
            lands_on_the_map: place == EARTH_PLACE,
            turn_left: 0.0,
        };
        let heights: &[f64] = if on_moon {
            &[0.55, 0.75]
        } else {
            &[0.30, 0.62, -0.35]
        };
        let mut best = -1.0;
        for height in heights {
            for side in [side, -side] {
                for aside in [0.72, 1.05] {
                    let through = self.spot([side * aside, *height], depth, None);
                    let line = Line::new(plus(through, base), target, eye);
                    let (start, seen, quality) = self.judged(&line, through, base, target, depth);
                    if quality > best {
                        best = quality;
                        capsule.through = through;
                        capsule.start = start;
                        capsule.seen_part = seen.max(0.05);
                    }
                }
            }
        }
        capsule
    }

    fn judged(
        &self,
        line: &Line,
        through: Vector,
        base: Vector,
        target: Vector,
        depth: f64,
    ) -> (f64, f64, f64) {
        let eye = self.viewer.shot.at;
        let off_screen = |angle: f64| {
            self.viewer
                .on_screen(minus(line.at(angle), eye))
                .is_none_or(|[x, y]| x.abs() > 1.75 || y.abs() > 1.15)
        };
        let mut start = line.angle(plus(through, base));
        let mut hidden = 0;
        while start > -1.535 && hidden < 3 {
            hidden += u32::from(off_screen(start));
            start -= 0.02;
        }
        let from = line.at(start);
        let path = minus(target, from);
        let whole = dot(path, path);
        let mut free = line.beside / (0.35 * depth);
        let moon = (self.viewer.shot.owner == Owner::World(EARTH))
            .then(|| (self.system.moon, self.system.moon_radius() * 1.35));
        let worlds = (0..WORLD.len())
            .filter(|world| *world != EARTH)
            .map(|world| {
                let margin = if world == SATURN { 2.4 } else { 1.35 };
                (self.system.places[world], self.system.radii[world] * margin)
            });
        for (at, radius) in worlds.chain(moon) {
            let offset = minus(at, from);
            let part = (dot(offset, path) / whole).clamp(0.0, 1.0);
            free = free.min(length(minus(offset, times(path, part))) / radius);
        }
        let end = line.angle(target);
        let (mut seen_part, mut seen) = (1.0, 0.0);
        for step in 0..40 {
            let part = f64::from(step) / 40.0;
            if !off_screen(start + (end - start) * part) {
                seen += 0.025;
                seen_part = part + 0.025;
            }
        }
        (start, seen_part, if free < 1.0 { free } else { 1.0 + seen })
    }

    fn landing_spot(&mut self, capsule: &mut Capsule, facing: Vector, delta: f64) -> Vector {
        let tilt = WORLD[EARTH].tilt;
        let [latitude, longitude] = if capsule.saiyan { MOUNTAINS } else { KANSAS };
        if delta > 0.0 {
            let level = tilted(facing, -tilt);
            let left = wrapped(
                -longitude.to_radians() - level[2].atan2(level[0]) - self.system.spun(EARTH),
            );
            let turn = match self.viewer.place {
                EARTH_PLACE => (left * toward(0.8, delta)).clamp(-0.16 * delta, 0.16 * delta),
                _ => 0.0,
            };
            self.system.offsets[EARTH] += turn;
            capsule.turn_left = left - turn;
        }
        from_globe(
            latitude,
            longitude,
            self.system.spun(EARTH) + capsule.turn_left,
            tilt,
        )
    }

    pub(super) fn run_capsule(&mut self, capsule: &mut Capsule, happening: &Happening, delta: f64) {
        let seconds = happening.seconds;
        let eye = self.viewer.shot.at;
        let base = point_of(&self.system, happening.place);
        let left = (FLIGHT - seconds).max(0.0) * self.options.times_longer(happening.event);
        let earth = self.future_earth(happening.place, left);
        let toward_eye = way(minus(eye, earth));
        let facing = way(minus(times(toward_eye, 0.75), times(way(earth), 0.6)));
        let flying = seconds < FLIGHT;
        let ground = match capsule.lands_on_the_map {
            true => {
                let turned = if flying { delta } else { 0.0 };
                self.landing_spot(capsule, facing, turned)
            }
            false => facing,
        };
        let target = plus(earth, times(ground, self.system.radii[EARTH] * 1.004));
        let carried = |point: Vector| plus(self.carried(happening, point), base);
        let line = Line::new(
            carried(capsule.through),
            target,
            carried(capsule.watched_from),
        );
        let end = line.angle(target);
        let place = |seconds: f64| {
            let part = capsule.flown(seconds);
            kept_outside(
                &self.system,
                line.at(capsule.start + (end - capsule.start) * part),
            )
        };
        let part = capsule.flown(seconds);
        let (now, before) = (place(seconds), place(seconds - 0.45));
        let offset = minus(now, eye);
        let distance = length(offset);
        let direction = times(offset, 1.0 / distance);
        let velocity = minus(now, before);
        let radius = (capsule.radius / distance).min(0.16) * (1.0 - 0.7 * eased(part, 0.6, 1.0));
        let tail = minus(way(minus(before, eye)), direction);
        let tail_length = length(tail).max(1e-6);
        let stretched = (2.6 * radius / tail_length).max(1.0);
        let kind = f64::from(u8::from(capsule.saiyan));
        let width = 0.0045 + 0.16 * radius + 0.007 * eased(part, 0.6, 0.95);
        let landed = minus(target, eye);
        let bright = match dot(ground, landed) < 0.0 {
            true => faded(seconds, [25.9, 26.15], [26.3, 30.0]),
            false => 0.0,
        };
        self.signals.drifter = Drifter {
            place: with(direction, if flying { KRYPTONIAN + kind } else { 0.0 }),
            turns: [
                velocity[2].atan2(velocity[0]),
                -velocity[1].atan2(velocity[0].hypot(velocity[2])),
                radius,
                distance,
            ],
        };
        let trail = if flying {
            width * eased(seconds, 0.0, 1.2)
        } else {
            0.0
        };
        self.signals.trail_from = with(direction, trail);
        self.signals.trail_to = with(
            way(plus(direction, times(tail, stretched))),
            kind + 0.98 * eased(part, 0.72, 0.98),
        );
        self.signals.landing = with(way(landed), bright);
    }
}

pub fn closest_approach(from: Vector, to: Vector, point: Vector) -> f64 {
    let path = minus(to, from);
    let part = (dot(minus(point, from), path) / dot(path, path).max(1e-9)).clamp(0.0, 1.0);
    length(minus(point, mixed(from, to, part)))
}
