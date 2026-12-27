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
#[cfg(test)]
pub const PLACE_COUNT: usize = BELT + 1;
pub const FOCAL: f64 = 1.7;
pub const MOST_COLUMNS: usize = 8;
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

#[derive(Clone, Copy)]
pub struct Shot {
    pub at: Vector,
    pub forward: Vector,
    pub above: Vector,
    pub focal: f64,
    pub shift: [f64; 2],
    pub owner: Owner,
    pub grown: f64,
}

#[derive(Clone, Copy, Default)]
pub struct Column {
    pub start: f64,
    pub end: f64,
    pub middle: f64,
    pub angle: f64,
}

#[derive(Clone, Copy)]
pub struct Strip {
    pub columns: [Column; MOST_COLUMNS],
    pub count: usize,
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
        let mut columns = [Column::default(); MOST_COLUMNS];
        columns[0] = Column {
            start: -aspect,
            end: aspect,
            ..Column::default()
        };
        Strip {
            columns,
            count: 1,
            bottom: -1.0,
            top: 1.0,
        }
    }

    fn column(&self, x: f64) -> Column {
        let columns = &self.columns[..self.count];
        *columns
            .iter()
            .find(|column| x <= column.end)
            .unwrap_or(&columns[self.count - 1])
    }

    pub fn spread(&self, x: f64, y: f64) -> [f64; 2] {
        let across = if x < 0.0 {
            self.columns[0].start
        } else {
            self.columns[self.count - 1].end
        };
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

impl Viewer {
    pub fn new() -> Viewer {
        Viewer {
            shot: Shot {
                at: [0.0, 100.0, 180.0],
                forward: [0.0, 0.0, -1.0],
                above: UP,
                focal: FOCAL,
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
        let forward = looking(
            framing.heading + yaw,
            (framing.lift + pitch).clamp(-1.45, 1.2),
        );
        let [right, upward] = axes(forward, UP);
        let magnified = self.zoom.exp2();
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
        Shot {
            at: minus(point_of(system, self.place), times(away, distance)),
            forward,
            ..shot
        }
    }

    pub fn axes(&self) -> [Vector; 2] {
        axes(self.shot.forward, self.shot.above)
    }

    pub fn way_to(&self, x: f64, y: f64, sky: Option<Vector>) -> Vector {
        let (mut x, mut forward) = (x, sky.unwrap_or(self.shot.forward));
        let above = if sky.is_some() { UP } else { self.shot.above };
        let [mut right, upward] = axes(forward, above);
        if sky.is_none() {
            let column = self.strip.column(x);
            let (along, across) = column.angle.sin_cos();
            (forward, right) = (
                plus(times(forward, across), times(right, along)),
                minus(times(right, across), times(forward, along)),
            );
            x -= column.middle;
        }
        way(plus(
            times(forward, self.shot.focal),
            plus(times(right, x), times(upward, y)),
        ))
    }

    pub fn spread_way(&self, x: f64, y: f64) -> Vector {
        let [x, y] = self.strip.spread(x, y);
        self.way_to(x, y, None)
    }

    pub fn on_screen(&self, direction: Vector) -> Option<[f64; 2]> {
        let depth = dot(direction, self.shot.forward);
        let [right, upward] = self.axes();
        (depth > 0.0)
            .then(|| [right, upward].map(|side| self.shot.focal * dot(direction, side) / depth))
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
    length: f64,
    seconds: f64,
    part: f64,
}

impl Trip {
    pub fn new(from: Shot, to: &Shot, long: bool) -> Trip {
        let length = length(minus(to.at, from.at));
        Trip {
            from,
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
        let at = plus(mixed(self.from.at, to.at, part), [0.0, rise, 0.0]);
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
