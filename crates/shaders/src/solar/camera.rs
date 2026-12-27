use std::f64::consts::{PI, TAU};

use config::SolarCamera;

use super::math::{
    UP, Vector, axes, blended, cross, dot, eased, length, minus, mixed, plus, smoothest, times, way,
};
use super::system::{
    CERES_RADIUS, EARTH, MOON_RADIUS, SATURN, SUN, System, WORLD, WORLDS, moon_of,
};

pub const WHOLE_SYSTEM: usize = 0;
pub const SUN_PLACE: usize = 1;
pub const EARTH_PLACE: usize = 4;
pub const MOON_PLACE: usize = 10;
pub const ON_THE_MOON: usize = 11;
pub const BELT: usize = 12;
pub const PLACE_COUNT: usize = BELT + 1;
pub const FOCAL: f64 = 1.7;
const WHOLE_DISTANCE: f64 = 208.0;
const SETTLING_SECONDS: f64 = 6.0;
const ORBIT_SECONDS: f64 = 150.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Owner {
    Nobody,
    World(usize),
    Ceres,
}

pub fn owner_of(place: usize) -> Owner {
    match place {
        WHOLE_SYSTEM => Owner::Nobody,
        MOON_PLACE | ON_THE_MOON => Owner::World(EARTH),
        BELT => Owner::Ceres,
        world => Owner::World(world - 1),
    }
}

pub fn point_of(system: &System, place: usize) -> Vector {
    match place {
        WHOLE_SYSTEM => [0.0; 3],
        MOON_PLACE | ON_THE_MOON => system.moon,
        BELT => system.ceres,
        world => system.places[world - 1],
    }
}

pub fn angle_of(system: &System, place: usize) -> f64 {
    match place {
        WHOLE_SYSTEM => 0.0,
        MOON_PLACE | ON_THE_MOON => system.angles[EARTH],
        BELT => system.ceres_angle,
        world => system.angles[world - 1],
    }
}

pub fn is_near_earth(place: usize) -> bool {
    matches!(place, EARTH_PLACE | MOON_PLACE | ON_THE_MOON)
}

#[derive(Clone, Copy)]
pub struct Shot {
    pub at: Vector,
    pub forward: Vector,
    pub above: Vector,
    pub focal: f64,
    pub arc: f64,
    pub shift: [f64; 2],
    pub owner: Owner,
    pub grown: f64,
}

#[derive(Clone, Copy)]
pub struct Strip {
    pub left: f64,
    pub right: f64,
    pub bottom: f64,
    pub top: f64,
}

#[derive(Clone, Copy)]
pub struct Fit {
    pub aside: f64,
    pub distance: f64,
    pub whole_distance: f64,
}

#[derive(Clone, Copy)]
pub struct Viewer {
    pub shot: Shot,
    pub place: usize,
    pub fit: Fit,
    pub strip: Strip,
    pub camera: SolarCamera,
    pub yaw: f64,
    pub pitch: f64,
    pub zoom: f64,
    pub flown: Vector,
    pub since: f64,
}

struct Framing {
    radius: f64,
    distance: f64,
    aside: f64,
    height: f64,
    heading: f64,
    lift: f64,
}

pub struct Near {
    pub distance: f64,
    pub toward: Vector,
    pub at: Vector,
    pub radius: f64,
    pub ringed: bool,
}

impl Shot {
    pub fn way_through(&self, [x, y]: [f64; 2]) -> Vector {
        let [right, upward] = axes(self.forward, self.above);
        let ahead = self.focal - self.arc * (x * x + y * y) / (4.0 * self.focal);
        way(plus(
            times(self.forward, ahead),
            plus(times(right, x), times(upward, y)),
        ))
    }

    pub fn scale_at(&self, offset: Vector) -> Option<f64> {
        let ahead = dot(offset, self.forward);
        let aside = (dot(offset, offset) - ahead * ahead).max(0.0);
        let depth = ahead + (ahead * ahead + self.arc * aside).sqrt();
        (depth > 1e-3 * length(offset)).then(|| 2.0 * self.focal / depth)
    }

    pub fn on_screen(&self, offset: Vector) -> Option<[f64; 2]> {
        let scale = self.scale_at(offset)?;
        Some(axes(self.forward, self.above).map(|side| scale * dot(offset, side)))
    }
}

impl Fit {
    pub fn of(width: f64, height: f64) -> Fit {
        let aspect = width / height;
        Fit {
            aside: (aspect / 1.6).min(1.0),
            distance: (0.9 / aspect).max(1.0),
            whole_distance: (1.45 / aspect).max(1.0),
        }
    }
}

impl Strip {
    pub fn single(aspect: f64) -> Strip {
        Strip {
            left: -aspect,
            right: aspect,
            bottom: -1.0,
            top: 1.0,
        }
    }

    pub fn spread(&self, x: f64, y: f64) -> [f64; 2] {
        let across = if x < 0.0 { self.left } else { self.right };
        let upward = if y < 0.0 { self.bottom } else { self.top };
        [x * across.abs() / 1.6, y * upward.abs()]
    }
}

fn framing(system: &System, place: usize) -> Framing {
    let of_world = |world: usize| {
        let world = &WORLD[world];
        Framing {
            radius: world.radius,
            distance: world.radius * FOCAL / world.share,
            aside: world.aside,
            height: world.height,
            heading: angle_of(system, place) - world.phase,
            lift: -0.12,
        }
    };
    let of_rock = |radius: f64, share: f64, aside: f64, height: f64, phase: f64| Framing {
        radius,
        distance: radius * FOCAL / share,
        aside,
        height,
        heading: angle_of(system, place) - phase,
        lift: -0.12,
    };
    match place {
        WHOLE_SYSTEM => Framing {
            radius: 8.0,
            distance: WHOLE_DISTANCE,
            aside: 0.0,
            height: 0.15,
            heading: 0.95,
            lift: -0.70,
        },
        SUN_PLACE => Framing {
            heading: 0.69,
            lift: -0.22,
            ..of_world(SUN)
        },
        MOON_PLACE | ON_THE_MOON => of_rock(MOON_RADIUS, 0.62, 0.42, -0.12, 0.85),
        BELT => Framing {
            lift: -0.34,
            ..of_rock(CERES_RADIUS, 0.42, 0.62, 0.10, 0.75)
        },
        world if world - 1 == SATURN => Framing {
            lift: -0.40,
            ..of_world(SATURN)
        },
        world => of_world(world - 1),
    }
}

fn looking(heading: f64, lift: f64) -> Vector {
    [
        lift.cos() * heading.cos(),
        lift.sin(),
        lift.cos() * heading.sin(),
    ]
}

fn aim(framing: &Framing, [yaw, pitch]: [f64; 2]) -> Vector {
    looking(
        framing.heading + yaw,
        (framing.lift + pitch).clamp(-1.45, 1.2),
    )
}

fn flight_axes(framing: &Framing) -> ([Vector; 3], f64) {
    let ahead = looking(framing.heading, 0.0);
    let [right, upward] = axes(ahead, UP);
    ([right, upward, ahead], framing.distance)
}

impl Viewer {
    pub fn new() -> Viewer {
        Viewer {
            shot: Shot {
                at: [0.0, 100.0, 180.0],
                forward: [0.0, 0.0, -1.0],
                above: UP,
                focal: FOCAL,
                arc: 0.0,
                shift: [0.0; 2],
                owner: Owner::Nobody,
                grown: 1.0,
            },
            place: WHOLE_SYSTEM,
            fit: Fit::of(1.6, 1.0),
            strip: Strip::single(1.6),
            camera: SolarCamera::Drift,
            yaw: 0.0,
            pitch: 0.0,
            zoom: 0.0,
            flown: [0.0; 3],
            since: 0.0,
        }
    }

    pub fn pose(&self, system: &System, still: bool) -> Shot {
        let since = system.seconds - self.since;
        let settled = (since / SETTLING_SECONDS).min(1.0);
        let (mut yaw, mut pitch) = (self.yaw, self.pitch);
        match self.camera {
            SolarCamera::Drift if !still => {
                yaw += settled * (0.085 * (since * 0.105).sin() + 0.03 * (since * 0.23).sin());
                pitch += settled * 0.04 * (since * 0.077).sin();
            }
            SolarCamera::Orbit if !still => {
                let started = SETTLING_SECONDS * (1.0 - (-since / SETTLING_SECONDS).exp());
                yaw += (since - started) * TAU / ORBIT_SECONDS;
            }
            _ => {}
        }
        let shot = Shot {
            above: UP,
            ..self.shot
        };
        if self.place == ON_THE_MOON {
            let [ahead, beside, upward] = system.lunar_axes();
            let lift = (0.13 + pitch).clamp(-1.2, 1.3);
            let level = plus(times(ahead, yaw.cos()), times(beside, yaw.sin()));
            return Shot {
                at: plus(system.moon, times(upward, system.moon_radius() * 1.015)),
                forward: plus(times(level, lift.cos()), times(upward, lift.sin())),
                above: upward,
                ..shot
            };
        }
        let framing = framing(system, self.place);
        let (at, forward) = match self.flies() {
            true => {
                let (axes, reach) = flight_axes(&framing);
                let start = self.framed(system, &framing, [0.0; 2], 0.0).0;
                let flown = |at, (axis, by)| plus(at, times(axis, by * reach));
                let at = axes.into_iter().zip(self.flown).fold(start, flown);
                (at, aim(&framing, [yaw, pitch]))
            }
            false => self.framed(system, &framing, [yaw, pitch], self.zoom),
        };
        Shot {
            at,
            forward,
            ..shot
        }
    }

    pub fn flies(&self) -> bool {
        self.camera == SolarCamera::Free && self.place != ON_THE_MOON
    }

    pub fn lens(&self) -> Option<f64> {
        let zooms = self.flies() || self.place == ON_THE_MOON;
        zooms.then(|| (FOCAL * self.zoom.exp2()).max(1.0))
    }

    pub fn aimed(&self, system: &System, forward: Vector) -> [f64; 2] {
        let framing = framing(system, self.place);
        let turn = forward[2].atan2(forward[0]) - framing.heading;
        [
            (turn + PI).rem_euclid(TAU) - PI,
            forward[1].clamp(-1.0, 1.0).asin() - framing.lift,
        ]
    }

    pub fn flown_to(&self, system: &System, at: Vector) -> Vector {
        let framing = framing(system, self.place);
        let (axes, reach) = flight_axes(&framing);
        let offset = minus(at, self.framed(system, &framing, [0.0; 2], 0.0).0);
        axes.map(|axis| dot(offset, axis) / reach)
    }

    fn framed(
        &self,
        system: &System,
        framing: &Framing,
        turned: [f64; 2],
        zoom: f64,
    ) -> (Vector, Vector) {
        let forward = aim(framing, turned);
        let [right, upward] = axes(forward, UP);
        let magnified = zoom.exp2();
        let centred = FOCAL * magnified.max(1.0);
        let fitted = if self.place == WHOLE_SYSTEM {
            self.fit.whole_distance
        } else {
            self.fit.distance
        };
        let distance = (framing.radius + (framing.distance - framing.radius) / magnified) * fitted;
        let away = plus(
            forward,
            plus(
                times(right, framing.aside * self.fit.aside / centred),
                times(upward, framing.height / centred),
            ),
        );
        let at = minus(point_of(system, self.place), times(away, distance));
        (at, forward)
    }

    pub fn axes(&self) -> [Vector; 2] {
        axes(self.shot.forward, self.shot.above)
    }

    pub fn way_to(&self, x: f64, y: f64, sky: Option<Vector>) -> Vector {
        match sky {
            Some(forward) => Shot {
                forward,
                above: UP,
                arc: 0.0,
                ..self.shot
            }
            .way_through([x, y]),
            None => self.shot.way_through([x, y]),
        }
    }

    pub fn spread_way(&self, x: f64, y: f64) -> Vector {
        let [x, y] = self.strip.spread(x, y);
        self.way_to(x, y, None)
    }

    pub fn on_screen(&self, direction: Vector) -> Option<[f64; 2]> {
        self.shot.on_screen(direction)
    }

    pub fn near(&self, system: &System) -> impl Iterator<Item = Near> {
        near_bodies(system, self.shot.at, self.shot.owner)
    }

    pub fn clear_of_bodies(&self, system: &System, direction: Vector, margin: f64) -> bool {
        self.near(system).all(|body| {
            let ringed = if body.ringed { 1.7 } else { 1.0 };
            let half = (body.radius * ringed / body.distance).min(1.0).asin();
            dot(direction, body.toward).clamp(-1.0, 1.0).acos() > half + margin
        })
    }

    pub fn sky_angles(&self, system: &System, direction: Vector) -> [f64; 2] {
        if self.place == ON_THE_MOON {
            let [ahead, beside, upward] = system.lunar_axes();
            return [
                dot(direction, beside).atan2(dot(direction, ahead)),
                dot(direction, upward).clamp(-1.0, 1.0).asin(),
            ];
        }
        [
            direction[2].atan2(direction[0]),
            direction[1].clamp(-1.0, 1.0).asin(),
        ]
    }

    pub fn sees(&self, system: &System, direction: Vector) -> bool {
        let centred = dot(direction, self.shot.forward) > 0.3
            && self
                .on_screen(direction)
                .is_some_and(|[x, y]| x.abs() < 1.15 && y.abs() < 0.6);
        centred
            && (self.place != ON_THE_MOON || self.sky_angles(system, direction)[1] > 0.2)
            && self.clear_of_bodies(system, direction, 0.12)
    }
}

pub fn near_bodies(system: &System, from: Vector, owner: Owner) -> impl Iterator<Item = Near> {
    let rock = match owner {
        Owner::World(EARTH) => Some((system.moon, system.moon_radius())),
        Owner::Ceres => Some((system.ceres, CERES_RADIUS)),
        _ => None,
    };
    let worlds = std::array::from_fn::<_, WORLDS, _>(|world| {
        (system.places[world], system.radii[world], world == SATURN)
    });
    worlds
        .into_iter()
        .chain(rock.map(|(at, radius)| (at, radius, false)))
        .map(move |(at, radius, ringed)| {
            let offset = minus(at, from);
            let distance = length(offset);
            Near {
                distance,
                toward: times(offset, 1.0 / distance.max(1e-9)),
                at,
                radius,
                ringed,
            }
        })
}

pub fn companion(system: &System, owner: Owner) -> (Vector, f64, [f32; 3]) {
    const GREY: [f32; 3] = [0.80, 0.74, 0.67];
    let nothing = ([0.0, -999.0, 0.0], CERES_RADIUS, GREY);
    match owner {
        Owner::Ceres => (system.ceres, CERES_RADIUS, GREY),
        Owner::Nobody => nothing,
        Owner::World(world) => moon_of(world).map_or(nothing, |moon| {
            let at = system.moon_place(world, system.moon_phase(world));
            (at, moon.size * system.radii[world], moon.tone)
        }),
    }
}

pub struct Trip {
    from: Shot,
    left: Vector,
    length: f64,
    seconds: f64,
    part: f64,
}

impl Trip {
    pub fn new(from: Shot, to: &Shot, target: Vector, long: bool) -> Trip {
        let length = length(minus(to.at, from.at));
        Trip {
            from,
            left: target,
            length: if long { length } else { 0.0 },
            seconds: if long {
                2.6 + (length / 70.0).min(1.4)
            } else {
                1.6
            },
            part: 0.0,
        }
    }

    pub fn advance(&mut self, delta: f64) {
        self.part = (self.part + delta / self.seconds).min(1.0);
    }

    pub fn ended(&self) -> bool {
        self.part >= 1.0
    }

    pub fn halfway(&self) -> bool {
        self.part > 0.5
    }

    pub fn grown(&self, place: usize) -> f64 {
        let to = if place == WHOLE_SYSTEM { 1.0 } else { 0.0 };
        self.from.grown + (to - self.from.grown) * eased(self.part, 0.0, 1.0)
    }

    pub fn shot(&self, to: &Shot, target: Vector) -> Shot {
        let part = smoothest(self.part);
        let rise = (PI * part).sin() * self.length * 0.16;
        let from = match self.length > 0.0 {
            true => self.from.at,
            false => plus(self.from.at, minus(target, self.left)),
        };
        let at = plus(mixed(from, to.at, part), [0.0, rise, 0.0]);
        let forward = blended(self.from.forward, to.forward, part);
        let watched = if self.length > 1.0 {
            (PI * self.part).sin().powi(2)
        } else {
            0.0
        };
        Shot {
            at,
            forward: way(mixed(forward, way(minus(target, at)), watched)),
            above: way(mixed(self.from.above, to.above, part)),
            ..*to
        }
    }
}

pub fn straight_up(direction: Vector) -> Vector {
    let side = cross(direction, UP);
    if length(side) < 0.2 {
        [1.0, 0.0, 0.0]
    } else {
        UP
    }
}
