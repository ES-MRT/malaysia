use std::f64::consts::TAU;

use config::{SolarCamera, SolarEvent};

use super::camera::{FOCAL, ON_THE_MOON, Owner, WHOLE_SYSTEM, owner_of, point_of};
use super::capsule::Capsule;
use super::gaze::Gaze;
use super::heaven::Heaven;
use super::horror::Horror;
use super::incursion::Clash;
use super::math::{
    UP, Vector, cross, dot, eased, length, minus, mixed, plus, times, toward, way, wrapped,
};
use super::signals::{Channel, Drifter, with};
use super::stars::{CONSTELLATIONS, ORION};
use super::system::SUN;
use super::universe::{Universe, channel_of, faded};

pub enum Act {
    Comet {
        from: Vector,
        to: Vector,
    },
    Wormhole {
        at: Vector,
        distance: f64,
        radius: f64,
    },
    Eye(Box<Gaze>),
    Horror(Horror),
    Bethlehem {
        at: Vector,
    },
    Figure(Figure),
    Lady(Lady),
    Nova {
        at: Vector,
    },
    Lightning {
        next: f64,
    },
    Flare {
        angle: f64,
    },
    Drifting(Drifting),
    Capsule(Capsule),
    Incursion(Clash),
    Heaven(Heaven),
}

pub struct Happening {
    pub event: SolarEvent,
    pub act: Act,
    pub seconds: f64,
    pub place: usize,
    pub angle: f64,
    pub monitor: Option<usize>,
}

pub struct Figure {
    yaw: f64,
    pitch: f64,
    turns: bool,
    magi: bool,
}

pub struct Lady {
    outward: Vector,
    distance: f64,
    right: Vector,
    side: f64,
}

pub struct Drifting {
    model: f64,
    pub name: Option<&'static str>,
    from: Vector,
    to: Vector,
    radius: f64,
    spins: [f64; 3],
}

const MANHOLE_COVER: f64 = 1.0;
const MUG: f64 = 2.0;

#[rustfmt::skip]
const PROBES: [&[(f64, &str)]; 13] = [
    &[(5.0, "probe-voyager-1"), (5.0, "probe-voyager-2")],
    &[(9.0, "probe-parker")],
    &[(10.0, "probe-messenger")],
    &[(10.0, "probe-magellan")],
    &[(8.0, "craft-iss"), (4.0, "probe-hubble"), (3.0, "probe-sputnik")],
    &[(10.0, "probe-mro")],
    &[(6.0, "probe-juno"), (5.0, "probe-voyager-1")],
    &[(7.0, "probe-cassini"), (5.0, "probe-voyager-1")],
    &[(5.0, "probe-voyager-2")],
    &[(5.0, "probe-voyager-2")],
    &[(10.0, "probe-lro")],
    &[(10.0, "probe-lro")],
    &[(10.0, "probe-dawn")],
];

impl Happening {
    pub fn channel(&self) -> Channel {
        channel_of(self.event)
    }

    fn lasts(&self) -> f64 {
        match self.event {
            SolarEvent::Lightning => 14.0,
            SolarEvent::Nova => 18.0,
            SolarEvent::Flare => 22.0,
            SolarEvent::Constellation => 24.0,
            SolarEvent::Eye => 25.0,
            SolarEvent::Comet => 26.0,
            SolarEvent::ManholeCover | SolarEvent::Mug | SolarEvent::Probe => 28.0,
            SolarEvent::Wormhole => 30.0,
            SolarEvent::KryptonianShip | SolarEvent::SaiyanPod => 31.0,
            SolarEvent::CosmicHorror | SolarEvent::Magi => 36.0,
            SolarEvent::StarOfBethlehem => 38.0,
            SolarEvent::Incursion => 40.0,
            SolarEvent::LadyOfTheSun => 42.0,
            SolarEvent::MadeInHeaven => 134.0,
        }
    }

    pub fn ended(&self) -> bool {
        self.seconds >= self.lasts()
    }
}

impl Universe {
    pub(super) fn can_show(&self, event: SolarEvent) -> bool {
        match event {
            SolarEvent::Magi => {
                self.viewer.camera != SolarCamera::Still
                    || self.sees_from_here(CONSTELLATIONS[ORION].middle())
            }
            SolarEvent::Constellation => CONSTELLATIONS
                .iter()
                .any(|figure| self.sees_from_here(figure.middle())),
            _ => true,
        }
    }

    fn sky_depth(&mut self) -> f64 {
        match self.viewer.place {
            WHOLE_SYSTEM => 55.0 + self.chance.part() * 50.0,
            _ => 14.0 + self.chance.part() * 24.0,
        }
    }

    pub(super) fn spot(&self, [x, y]: [f64; 2], distance: f64, sky: Option<Vector>) -> Vector {
        let direction = self.viewer.way_to(x, y, sky);
        minus(
            plus(times(direction, distance), self.viewer.shot.at),
            point_of(&self.system, self.viewer.place),
        )
    }

    fn random_spot(&mut self) -> [f64; 2] {
        let (x, y) = (self.chance.swing() * 1.4, self.chance.swing() * 0.85);
        self.viewer.strip.spread(x, y)
    }

    fn free_spot(&mut self, margin: f64, sky: Option<Vector>) -> [f64; 2] {
        let mut spot = self.random_spot();
        for _ in 0..60 {
            let direction = self.viewer.way_to(spot[0], spot[1], sky);
            let margin = margin / self.viewer.shot.focal;
            if self.viewer.clear_of_bodies(&self.system, direction, margin) {
                break;
            }
            spot = self.random_spot();
        }
        spot
    }

    pub(super) fn seen(&self, happening: &Happening, at: Vector) -> (Vector, f64) {
        let place = plus(
            self.carried(happening, at),
            point_of(&self.system, happening.place),
        );
        let offset = minus(place, self.viewer.shot.at);
        let distance = length(offset);
        (times(offset, 1.0 / distance), distance)
    }

    pub(super) fn begin(&mut self, event: SolarEvent, sky: Option<Vector>) -> Act {
        match event {
            SolarEvent::Comet => {
                let (mut from, mut to) = (self.random_spot(), self.random_spot());
                for _ in 0..60 {
                    if (from[0] - to[0]).hypot(from[1] - to[1]) >= 0.9 {
                        break;
                    }
                    (from, to) = (self.random_spot(), self.random_spot());
                }
                let depth = self.sky_depth() * 2.0;
                Act::Comet {
                    from: self.spot(from, depth, sky),
                    to: self.spot(to, depth, sky),
                }
            }
            SolarEvent::Wormhole => {
                let distance = self.sky_depth();
                let spot = self.free_spot(0.2, sky);
                Act::Wormhole {
                    at: self.spot(spot, distance, sky),
                    distance,
                    radius: 0.065 + self.chance.part() * 0.06,
                }
            }
            SolarEvent::Eye => Act::Eye(Box::new(self.open_eye())),
            SolarEvent::CosmicHorror => Act::Horror(self.wake_horror()),
            SolarEvent::StarOfBethlehem => {
                let x = (self.chance.part() - 0.3) * 1.2;
                let y = 0.62 + 0.12 * self.chance.part();
                Act::Bethlehem {
                    at: self.viewer.way_to(x, y, None),
                }
            }
            SolarEvent::Magi => Act::Figure(self.draw_figure(ORION, true)),
            SolarEvent::Constellation => {
                let figure = self.pick_figure();
                Act::Figure(self.draw_figure(figure, false))
            }
            SolarEvent::LadyOfTheSun => Act::Lady(Lady {
                outward: way(self.viewer.shot.at),
                distance: length(self.viewer.shot.at),
                right: self.viewer.axes()[0],
                side: self.chance.side(),
            }),
            SolarEvent::Nova => {
                let [x, y] = self.free_spot(0.08, sky);
                Act::Nova {
                    at: self.viewer.way_to(x, y, sky),
                }
            }
            SolarEvent::Lightning => {
                self.signals.bolt_world = match owner_of(self.viewer.place) {
                    Owner::World(world) => world,
                    _ => 5 + self.chance.below(4),
                };
                Act::Lightning { next: 0.0 }
            }
            SolarEvent::Flare => Act::Flare {
                angle: self.chance.part() * TAU,
            },
            SolarEvent::ManholeCover => {
                Act::Drifting(self.drift(MANHOLE_COVER, None, 0.065, 0.75, sky))
            }
            SolarEvent::Mug => Act::Drifting(self.drift(MUG, None, 0.065, 0.42, sky)),
            SolarEvent::Probe => {
                let probes = PROBES[self.viewer.place];
                let (model, name) = probes[self.chance.below(probes.len())];
                Act::Drifting(self.drift(model, Some(name), 0.08, 0.42, sky))
            }
            SolarEvent::KryptonianShip => Act::Capsule(self.launch_capsule(false)),
            SolarEvent::SaiyanPod => Act::Capsule(self.launch_capsule(true)),
            SolarEvent::Incursion => Act::Incursion(self.open_clash()),
            SolarEvent::MadeInHeaven => {
                self.viewer.yaw = -1.0;
                self.viewer.pitch = 0.0;
                self.goal_zoom = 0.0;
                self.travel(false);
                Act::Heaven(Heaven::default())
            }
        }
    }

    fn drift(
        &mut self,
        model: f64,
        name: Option<&'static str>,
        size: f64,
        spin: f64,
        sky: Option<Vector>,
    ) -> Drifting {
        let heading = self.chance.part() * TAU;
        let aside = (self.chance.part() - 0.5) * 0.9;
        let (depth, scale) = match self.viewer.place {
            WHOLE_SYSTEM => (self.sky_depth(), 0.7),
            _ => (7.0 + self.chance.part() * 6.0, 1.0),
        };
        let (along, across) = heading.sin_cos();
        let end = |side: f64| {
            let x = side * 2.1 * across - aside * along;
            let y = side * 1.45 * along + aside * across;
            self.spot([x, y], depth, sky)
        };
        let (from, to) = (end(1.0), end(-1.0));
        Drifting {
            model,
            name,
            from,
            to,
            radius: size * scale * depth,
            spins: [self.chance.part() * 6.0, self.chance.part() * 6.0, spin],
        }
    }

    fn pick_figure(&mut self) -> usize {
        let seen = |universe: &Universe, index: usize| {
            universe.sees_from_here(CONSTELLATIONS[index].middle())
        };
        let lowest = if self.viewer.place == ON_THE_MOON {
            0.35
        } else {
            -1.1
        };
        let reachable = |universe: &Universe, index: usize| {
            let middle = CONSTELLATIONS[index].middle();
            let height = universe.viewer.sky_angles(&universe.system, middle)[1];
            height > lowest && height < 1.1
        };
        let any_seen = (0..CONSTELLATIONS.len()).any(|index| seen(self, index));
        let fits = |universe: &Universe, index: usize| match any_seen {
            true => seen(universe, index),
            false => reachable(universe, index),
        };
        let count = (0..CONSTELLATIONS.len())
            .filter(|index| fits(self, *index))
            .count();
        let chosen = self.chance.below(count.max(1));
        (0..CONSTELLATIONS.len())
            .filter(|index| fits(self, *index))
            .nth(chosen)
            .unwrap_or(ORION)
    }

    fn draw_figure(&mut self, figure: usize, magi: bool) -> Figure {
        self.signals.figure = Some(figure);
        Figure {
            yaw: self.viewer.yaw,
            pitch: self.viewer.pitch,
            turns: !self.sees_from_here(CONSTELLATIONS[figure].middle()),
            magi,
        }
    }

    pub(super) fn run(&mut self, happening: &mut Happening, delta: f64) {
        let seconds = happening.seconds;
        let lasts = happening.lasts();
        let mut act = std::mem::replace(&mut happening.act, Act::Lightning { next: 0.0 });
        match &mut act {
            Act::Comet { from, to } => {
                let (direction, _) = self.seen(happening, mixed(*from, *to, seconds / lasts));
                let light = faded(seconds, [0.0, 3.0], [lasts - 4.0, lasts]);
                self.signals.comet = with(direction, light);
            }
            Act::Wormhole {
                at,
                distance,
                radius,
            } => {
                let (direction, away) = self.seen(happening, *at);
                let grown = faded(seconds, [0.0, 5.0], [lasts - 5.0, lasts]);
                self.signals.lens = with(direction, (*radius * *distance / away).min(0.5) * grown);
            }
            Act::Eye(gaze) => self.run_eye(gaze, happening, delta),
            Act::Horror(horror) => self.run_horror(horror, happening),
            Act::Bethlehem { at } => {
                let light = faded(seconds, [0.0, 5.0], [31.0, 38.0]);
                self.signals.bethlehem = with(self.carried(happening, *at), light);
            }
            Act::Figure(figure) => self.run_figure(figure, happening, delta),
            Act::Lady(lady) => self.run_lady(lady, seconds),
            Act::Nova { at } => {
                let burst = (-(seconds - 2.0).max(0.0) * 0.22).exp();
                let light = faded(seconds, [0.0, 0.8], [lasts - 3.0, lasts]) * burst;
                self.signals.nova = with(self.carried(happening, *at), light);
            }
            Act::Lightning { next } => self.run_lightning(next, seconds, delta),
            Act::Flare { angle } => {
                let light = faded(seconds, [0.0, 3.0], [lasts - 7.0, lasts]);
                let height = 0.07 + 0.30 * eased(seconds, 0.0, lasts * 0.8);
                self.signals.flare = [*angle, height, light, 0.0];
            }
            Act::Drifting(drifting) => self.run_drifting(drifting, happening, lasts),
            Act::Capsule(capsule) => self.run_capsule(capsule, happening, delta),
            Act::Incursion(clash) => self.run_clash(clash, happening, delta),
            Act::Heaven(heaven) => {
                happening.seconds = self.run_heaven(heaven, seconds, delta);
            }
        }
        happening.act = act;
    }

    fn run_figure(&mut self, figure: &Figure, happening: &Happening, delta: f64) {
        let Some(drawn) = self.signals.figure.map(|index| &CONSTELLATIONS[index]) else {
            return;
        };
        let (seconds, lasts) = (happening.seconds, happening.lasts());
        let count = drawn.lines.len() as f64;
        self.signals.strokes = eased(seconds, 3.0, 3.0 + count * 0.7) * count + 0.001;
        self.signals.figure_light = faded(seconds, [0.0, 3.0], [lasts - 4.0, lasts]);
        if figure.turns && seconds > lasts - 3.0 {
            let back = toward(2.0, delta);
            self.viewer.yaw += (figure.yaw - self.viewer.yaw) * back;
            self.viewer.pitch += (figure.pitch - self.viewer.pitch) * back;
        }
        if figure.turns && seconds < 6.0 && self.trip.is_none() {
            let [heading, height] = self.viewer.sky_angles(&self.system, drawn.middle());
            let [heading_now, height_now] = self
                .viewer
                .sky_angles(&self.system, self.viewer.shot.forward);
            let side: f64 = if self.framed_right() { -0.68 } else { 0.62 };
            let turn = toward(1.4, delta);
            self.viewer.yaw += wrapped(heading - (side / FOCAL).atan() - heading_now) * turn;
            self.viewer.pitch += (height - 0.12 - height_now) * turn;
        }
        if figure.magi {
            self.signals.strokes = 14.0;
            self.signals.figure_light = 0.30 * faded(seconds, [1.0, 4.0], [30.0, 35.0]);
            self.signals.magi_light = std::array::from_fn(|index| {
                let start = 3.0 + index as f64 * 1.6;
                faded(seconds, [start, start + 2.0], [28.0, 33.0])
            });
        }
    }

    fn framed_right(&self) -> bool {
        let target = minus(
            point_of(&self.system, self.viewer.place),
            self.viewer.shot.at,
        );
        dot(target, self.viewer.axes()[0]) > 1e-6
    }

    fn run_lady(&mut self, lady: &mut Lady, seconds: f64) {
        let radius = self.system.radii[SUN];
        let peeks = seconds > 23.0;
        let (place, shown, stare, size, side) = if peeks {
            let outward = way(self.viewer.shot.at);
            let right = self.viewer.axes()[0];
            let lean = faded(seconds, [24.0, 30.0], [36.0, 41.0]);
            let shown = faded(seconds, [23.5, 25.0], [40.0, 42.0]);
            let blinks = if seconds % 4.0 < 0.15 { 0.0 } else { 1.0 };
            let aside = lady.side * radius * (0.93 + 0.42 * lean);
            (
                plus(
                    plus(times(outward, -radius * 0.55), times(right, aside)),
                    times(UP, 0.30 * radius),
                ),
                shown,
                faded(seconds, [29.0, 30.5], [36.0, 37.0]) * blinks,
                0.36,
                -lady.side,
            )
        } else {
            let blinks = if seconds % 5.0 < 0.15 { 0.0 } else { 1.0 };
            (
                plus(
                    plus(
                        times(lady.outward, lady.distance * 1.45),
                        times(lady.right, lady.side * 1.05 * radius),
                    ),
                    times(UP, -0.42 * radius),
                ),
                faded(seconds, [0.0, 4.0], [20.0, 23.0]),
                eased(seconds, 4.0, 6.0) * blinks,
                0.52,
                lady.side,
            )
        };
        let offset = minus(place, self.viewer.shot.at);
        let distance = length(offset);
        self.signals.lady = with(times(offset, 1.0 / distance), size * radius / distance);
        self.signals.lady_light = [distance, shown, stare * shown, side];
    }

    fn run_lightning(&mut self, next: &mut f64, seconds: f64, delta: f64) {
        let world = self.signals.bolt_world;
        let place = self.system.places[world];
        if seconds >= *next {
            *next = seconds + 0.3 + self.chance.part() * 0.9;
            let sunward = way(times(place, -1.0));
            let viewed = way(minus(self.viewer.shot.at, place));
            for _ in 0..300 {
                let point = way([
                    self.chance.swing(),
                    self.chance.swing(),
                    self.chance.swing(),
                ]);
                if dot(point, sunward) < -0.12 && dot(point, viewed) > 0.55 {
                    self.signals.bolt = with(point, 0.5 + self.chance.part() * 0.7);
                    break;
                }
            }
        }
        let light = self.signals.bolt[3] * (-delta * 7.0).exp();
        self.signals.bolt[3] = if light < 0.03 { 0.0 } else { light };
    }

    fn run_drifting(&mut self, drifting: &Drifting, happening: &Happening, lasts: f64) {
        let seconds = happening.seconds;
        let part = seconds / lasts;
        let (direction, distance) = self.seen(happening, mixed(drifting.from, drifting.to, part));
        let radius = (drifting.radius / distance).min(0.5);
        let facing = direction[0].atan2(direction[2]);
        let [first, second, spin] = drifting.spins;
        let turns = if drifting.model == MANHOLE_COVER {
            [first + seconds * spin * 0.6, second + seconds * spin]
        } else {
            let (reach, rate) = if drifting.model == MUG {
                (0.35, 0.4)
            } else {
                (0.9, 0.22)
            };
            [
                -facing - 0.6 + reach * (seconds * rate + first).sin(),
                0.55 + 0.35 * (seconds * 0.3 + second).sin(),
            ]
        };
        self.signals.drifter = Drifter {
            place: with(direction, drifting.model),
            turns: [turns[0], turns[1], radius, distance],
        };
    }
}

pub fn beside(direction: Vector) -> [Vector; 2] {
    let right = way(cross(direction, UP));
    [right, cross(right, direction)]
}
