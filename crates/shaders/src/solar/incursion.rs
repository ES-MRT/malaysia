use std::time::{Duration, SystemTime};

use super::camera::{EARTH_PLACE, ON_THE_MOON, is_near_earth};
use super::capsule::closest_approach;
use super::events::{Act, Happening};
use super::math::{
    Vector, cross, dot, eased, length, minus, mixed, plus, tilted, times, toward, way,
};
use super::signals::with;
use super::system::{EARTH, moon_lean};
use super::universe::{SolarNotice, Universe, faded};
use config::SolarEvent;

const EIGHT_HOURS: Duration = Duration::from_secs(8 * 3600);
const LAST_CALL: Duration = Duration::from_secs(600);
const ACCEPTED_SECONDS: f64 = 6.0;
const TURN: f64 = std::f64::consts::TAU;
const MOON_STEP: f64 = 0.05;
const MEETING_SECONDS: f64 = 22.5;

pub struct Countdown {
    ends: SystemTime,
    accepted: bool,
    last_called: bool,
}

pub struct Clash {
    from: Vector,
    to: Vector,
    sun: Vector,
    path: Option<[Vector; 2]>,
    near_earth: f64,
    watched: f64,
    noticed: [bool; 2],
}

impl Countdown {
    fn left(&self) -> Duration {
        self.ends
            .duration_since(SystemTime::now())
            .unwrap_or_default()
    }
}

impl Universe {
    pub(super) fn announce_incursion(&mut self) {
        if self.countdown.is_none() {
            self.countdown = Some(Countdown {
                ends: SystemTime::now() + EIGHT_HOURS,
                accepted: false,
                last_called: false,
            });
            self.notify(SolarNotice::OtherEarth);
        }
    }

    pub fn accept_incursion(&mut self) {
        if let Some(countdown) = &mut self.countdown {
            let hurried = Duration::from_secs_f64(ACCEPTED_SECONDS);
            countdown.ends = countdown.ends.min(SystemTime::now() + hurried);
            countdown.accepted = true;
        }
    }

    pub fn incursion_in(&self) -> Option<Duration> {
        self.countdown.as_ref().map(Countdown::left)
    }

    pub fn merged_part(&self) -> Option<f64> {
        let happening = self.takeover()?;
        matches!(happening.act, Act::Incursion(_)).then(|| (happening.seconds / 32.6).min(1.0))
    }

    pub(super) fn advance_countdown(&mut self, _delta: f64) {
        let Some(countdown) = &mut self.countdown else {
            return;
        };
        let left = countdown.left();
        if left <= LAST_CALL && !countdown.accepted && !countdown.last_called {
            countdown.last_called = true;
            self.notify(SolarNotice::OtherEarth);
        }
        if !left.is_zero() || self.taken_over() || self.trip.is_some() {
            return;
        }
        let accepted = self.countdown.take().is_some_and(|ended| ended.accepted);
        if !accepted && !is_near_earth(self.viewer.place) {
            return;
        }
        if accepted || self.happenings.is_empty() {
            self.launch(SolarEvent::Incursion);
        } else {
            self.awaiting = Some(SolarEvent::Incursion);
        }
    }

    pub(super) fn open_clash(&mut self) -> Clash {
        self.broken_craft = 0;
        let shot = self.viewer.shot;
        let [right, upward] = self.viewer.axes();
        let radius = self.system.radii[EARTH];
        let beside = |x: f64, y: f64, z: f64| {
            let across = plus(times(right, x), times(upward, y));
            times(plus(across, times(shot.forward, z)), radius)
        };
        let (from, to) = match self.viewer.place {
            ON_THE_MOON => (beside(-13.0, 12.0, 27.0), beside(-1.75, 0.95, 0.30)),
            _ => (beside(11.0, 8.0, 27.0), beside(1.83, 0.80, 0.30)),
        };
        let direction = way(minus(plus(from, self.system.places[EARTH]), shot.at));
        let aside = way(cross(direction, upward));
        Clash {
            from,
            to,
            sun: way(plus(
                direction,
                plus(times(aside, 0.075), times(upward, 0.035)),
            )),
            path: None,
            near_earth: 1.0,
            watched: 0.0,
            noticed: [false; 2],
        }
    }

    pub(super) fn run_clash(&mut self, clash: &mut Clash, happening: &Happening, delta: f64) {
        let whole = happening.seconds;
        let seconds = whole - 6.0;
        if whole > 0.3 && !std::mem::replace(&mut clash.noticed[0], true) {
            self.notify(SolarNotice::Merging);
        }
        if whole > 35.5 && !std::mem::replace(&mut clash.noticed[1], true) {
            self.notify(SolarNotice::Battleworld);
        }
        if self.viewer.place == ON_THE_MOON && whole < 5.0 {
            self.steering = Some((0.75, toward(1.4, delta)));
            let Clash { from, to, sun, .. } = self.open_clash();
            (clash.from, clash.to, clash.sun) = (from, to, sun);
        }
        let watched_here = matches!(self.viewer.place, EARTH_PLACE | ON_THE_MOON);
        let here = f64::from(u8::from(watched_here));
        clash.near_earth += (here - clash.near_earth) * toward(1.5, delta);
        let near = clash.near_earth;
        self.signals.omen = [
            eased(whole, 0.5, 8.0) * (1.0 - eased(seconds, 28.5, 34.0)) * near,
            faded(seconds, [26.6, 27.6], [27.8, 32.0]) * near,
            0.0,
            0.0,
        ];
        if seconds >= 27.6 {
            self.signals.twin = None;
            self.telephoto = 1.0;
            self.signals.crack[3] = 0.0;
            self.signals.clash[3] = 0.0;
            clash.path = None;
            return;
        }
        let shakes = 0.012 * eased(seconds, 20.0, 26.0);
        let earth = self.system.places[EARTH];
        let eye = self.viewer.shot.at;
        let travelled = mixed(clash.from, clash.to, eased(whole, 4.0, 30.0));
        let offset = self.carried(happening, travelled);
        clash.path = Some([offset, self.carried(happening, clash.to)]);
        let trembling = [0.0; 3].map(|_| self.chance.swing() * shakes);
        let twin = plus(plus(earth, offset), trembling);
        self.signals.twin = Some(twin);
        let earthward = way(minus(earth, eye));
        let to_twin = minus(twin, eye);
        let twinward = way(to_twin);
        let between = dot(earthward, twinward).clamp(-1.0, 1.0).acos();
        let outward = way(minus(twinward, times(earthward, between.cos())));
        let opened = eased(whole, 1.0, 6.0);
        let radius = (0.16 + 0.85 * eased(whole, 14.0, 30.0)) * opened;
        let twin_angle = (self.system.radii[EARTH] / length(to_twin)).min(1.0).asin();
        let margin = 0.07 * (1.0 - eased(whole, 24.0, 33.0));
        let center = between + (radius - twin_angle - margin) * opened;
        self.signals.crack = with(
            plus(times(earthward, center.cos()), times(outward, center.sin())),
            radius * near,
        );
        let sun = self.carried(happening, clash.sun);
        self.signals.other_sun = with(sun, 0.115);
        let watches = match watched_here && self.trip.is_none() {
            true => faded(whole, [2.0, 5.5], [13.5, 18.5]),
            false => 0.0,
        };
        clash.watched += (watches - clash.watched) * toward(1.6, delta);
        self.telephoto += (1.0 + 1.25 * clash.watched - self.telephoto) * toward(2.5, delta);
        if clash.watched > 0.001 && self.trip.is_none() {
            let watched = plus(times(twinward, 0.62), times(sun, 0.38));
            self.viewer.shot.forward = way(mixed(self.viewer.shot.forward, watched, clash.watched));
        }
        let touching = plus(earth, times(self.carried(happening, clash.to), 0.5));
        self.signals.clash = with(way(minus(touching, eye)), eased(seconds, 18.0, 27.0));
    }

    pub(super) fn moon_step(&self, step: f64, delta: f64) -> f64 {
        let delta = delta / self.options.times_longer(SolarEvent::Incursion);
        let Some((path, seconds)) = self.happenings.iter().find_map(|happening| {
            let Act::Incursion(clash) = &happening.act else {
                return None;
            };
            clash.path.map(|path| (path, happening.seconds))
        }) else {
            return step;
        };
        if !(12.0..=33.6).contains(&seconds) {
            return step;
        }
        let radius = self.system.radii[EARTH];
        let distance = self.system.moon_distance();
        let crosses = |ahead: f64| {
            let phase = self.system.month + ahead;
            let at = tilted([phase.cos(), 0.0, -phase.sin()], moon_lean(EARTH));
            closest_approach(path[0], path[1], times(at, distance)) < 1.3 * radius
        };
        let until = |mut ahead: f64, crossing: bool| {
            while ahead < TURN && crosses(ahead) != crossing {
                ahead += MOON_STEP;
            }
            ahead
        };
        let left = MEETING_SECONDS - seconds;
        if crosses(0.0) {
            return step.max(until(0.0, false) / left.max(0.4) * delta);
        }
        let ahead = until(0.0, true);
        if ahead >= TURN || step <= 0.0 || until(ahead, false) / step * delta < left {
            return step;
        }
        (step * (ahead / 0.6).min(1.0)).min((ahead - 2.0 * MOON_STEP).max(0.0))
    }
}
