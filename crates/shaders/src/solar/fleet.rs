use std::f64::consts::TAU;

use config::SolarNames;

use super::camera::{EARTH_PLACE, ON_THE_MOON, Owner, WHOLE_SYSTEM, near_bodies};
use super::events::Act;
use super::heaven::CAPE_CANAVERAL;
use super::math::{Vector, axes, dot, from_globe, length, minus, plus, times, way};
use super::monitors::View;
use super::signals::{Channel, Drifter, with};
use super::stars::{CONSTELLATIONS, on_sky};
use super::system::{CERES_RADIUS, EARTH, System, WORLD, moon_lean};
use super::universe::Universe;

#[derive(Clone, Copy, PartialEq)]
enum Host {
    World(usize),
    Moon,
    Ceres,
}

struct Craft {
    host: Host,
    model: f64,
    name: &'static str,
    orbit: f64,
    lean: f64,
    seconds: f64,
}

#[rustfmt::skip]
const CRAFT: [Craft; 11] = [
    Craft { host: Host::World(3), model: 8.0, name: "craft-iss", orbit: 1.24, lean: 51.6, seconds: 26.0 },
    Craft { host: Host::World(3), model: 4.0, name: "craft-hubble", orbit: 1.45, lean: 28.5, seconds: 36.0 },
    Craft { host: Host::World(3), model: 11.0, name: "craft-webb", orbit: 6.0, lean: 0.0, seconds: 0.0 },
    Craft { host: Host::Moon, model: 10.0, name: "craft-lro", orbit: 1.5, lean: 88.0, seconds: 22.0 },
    Craft { host: Host::World(0), model: 9.0, name: "craft-parker", orbit: 1.6, lean: 3.4, seconds: 48.0 },
    Craft { host: Host::World(1), model: 10.0, name: "craft-messenger", orbit: 1.55, lean: 82.0, seconds: 30.0 },
    Craft { host: Host::World(2), model: 10.0, name: "craft-magellan", orbit: 1.45, lean: 86.0, seconds: 32.0 },
    Craft { host: Host::World(4), model: 10.0, name: "craft-mro", orbit: 1.4, lean: 87.0, seconds: 28.0 },
    Craft { host: Host::World(5), model: 6.0, name: "craft-juno", orbit: 1.35, lean: 80.0, seconds: 40.0 },
    Craft { host: Host::World(6), model: 7.0, name: "craft-cassini", orbit: 2.6, lean: 24.0, seconds: 70.0 },
    Craft { host: Host::Ceres, model: 10.0, name: "craft-dawn", orbit: 1.7, lean: 85.0, seconds: 30.0 },
];

struct Landmark {
    host: Host,
    at: [f64; 2],
    name: &'static str,
}

#[rustfmt::skip]
const LANDMARKS: [Landmark; 18] = [
    Landmark { host: Host::World(3), at: CAPE_CANAVERAL, name: "place-cape-canaveral" },
    Landmark { host: Host::World(3), at: [45.92, 63.34], name: "place-baikonur" },
    Landmark { host: Host::World(3), at: [37.05, -116.03], name: "place-nevada" },
    Landmark { host: Host::World(3), at: [5.24, -52.77], name: "place-kourou" },
    Landmark { host: Host::Moon, at: [0.67, 23.47], name: "place-apollo-11" },
    Landmark { host: Host::Moon, at: [-3.01, -23.42], name: "place-apollo-12" },
    Landmark { host: Host::Moon, at: [26.13, 3.63], name: "place-apollo-15" },
    Landmark { host: Host::Moon, at: [20.19, 30.77], name: "place-apollo-17" },
    Landmark { host: Host::World(4), at: [18.44, 77.45], name: "place-perseverance" },
    Landmark { host: Host::World(4), at: [-4.59, 137.44], name: "place-curiosity" },
    Landmark { host: Host::World(4), at: [22.48, -47.97], name: "place-viking-1" },
    Landmark { host: Host::World(4), at: [-1.95, -5.53], name: "place-opportunity" },
    Landmark { host: Host::World(4), at: [18.65, -133.8], name: "place-olympus-mons" },
    Landmark { host: Host::World(2), at: [-7.5, -57.0], name: "place-venera-13" },
    Landmark { host: Host::World(2), at: [-5.0, -9.0], name: "place-venera-7" },
    Landmark { host: Host::World(1), at: [54.4, -149.9], name: "place-messenger" },
    Landmark { host: Host::World(5), at: [6.5, -4.9], name: "place-galileo" },
    Landmark { host: Host::World(6), at: [9.4, -53.0], name: "place-cassini" },
];
const VOYAGERS: [([f64; 2], &str); 2] = [
    ([17.2, 12.0], "sky-voyager-1"),
    ([20.0, -59.0], "sky-voyager-2"),
];
const VOYAGER_DISTANCE: f64 = 190.0;
const STARS_DISTANCE: f64 = 900.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SolarName {
    Named(&'static str),
    OwnEarth,
}

#[derive(Clone, Copy)]
pub struct SolarLabel {
    pub name: SolarName,
    pub at: [f32; 2],
    pub ringed: bool,
    pub named: bool,
}

struct Mark {
    name: SolarName,
    at: Vector,
    host: Option<Vector>,
    ringed: bool,
    reach: f64,
    disc: f64,
}

impl Host {
    fn seen_by(self, owner: Owner) -> bool {
        match self {
            Host::World(world) => owner == Owner::World(world),
            Host::Moon => owner == Owner::World(EARTH),
            Host::Ceres => owner == Owner::Ceres,
        }
    }

    fn body(self, system: &System) -> (Vector, f64, f64) {
        match self {
            Host::World(world) => (
                system.places[world],
                system.radii[world],
                WORLD[world].share,
            ),
            Host::Moon => (system.moon, system.moon_radius(), 0.62),
            Host::Ceres => (system.ceres, CERES_RADIUS, 0.42),
        }
    }
}

fn place_of(craft: &Craft, index: usize, system: &System) -> Vector {
    let (host, radius, _) = craft.host.body(system);
    if craft.seconds == 0.0 {
        return times(host, 1.0 + craft.orbit * radius / length(host));
    }
    let angle = system.world_seconds * TAU / craft.seconds + index as f64 * 1.7;
    let (rise, level) = craft.lean.to_radians().sin_cos();
    let way = [angle.cos(), angle.sin() * rise, -angle.sin() * level];
    plus(host, times(way, craft.orbit * radius))
}

pub fn hit_by(system: &System, twin: Vector) -> u16 {
    let near = |(index, craft): (usize, &Craft)| {
        let away = length(minus(place_of(craft, index, system), twin));
        u16::from(away < system.radii[EARTH] * 1.03) << index
    };
    CRAFT.iter().enumerate().map(near).sum()
}

impl Universe {
    fn flying<'a>(
        &'a self,
        view: &'a View,
    ) -> impl Iterator<Item = (usize, &'static Craft, Vector)> + 'a {
        let hidden = self.hides_craft(view);
        CRAFT
            .iter()
            .enumerate()
            .filter(move |(index, craft)| {
                !hidden
                    && craft.host.seen_by(view.shot.owner)
                    && self.broken_craft & (1 << index) == 0
            })
            .map(|(index, craft)| (index, craft, place_of(craft, index, &view.system)))
    }

    pub(super) fn craft_on<'a>(&'a self, view: &'a View) -> impl Iterator<Item = Drifter> + 'a {
        self.flying(view).map(|(index, craft, place)| {
            let offset = minus(place, view.shot.at);
            let distance = length(offset);
            let direction = times(offset, 1.0 / distance);
            let (_, radius, share) = craft.host.body(&view.system);
            let size = if craft.seconds == 0.0 { 1.5 } else { 1.0 };
            let (seconds, number) = (view.system.seconds, index as f64);
            Drifter {
                place: with(direction, craft.model),
                turns: [
                    0.5 * (seconds * 0.12 + number).sin() - direction[0].atan2(direction[2]) - 0.6,
                    0.5 + 0.3 * (seconds * 0.09 + number * 2.0).sin(),
                    (0.05 * radius / share * size / distance).min(0.5),
                    distance,
                ],
            }
        })
    }

    pub fn labels(&self, index: usize, labels: &mut Vec<SolarLabel>) {
        labels.clear();
        let names = self.monitors[index].options.names;
        if names == SolarNames::Hidden {
            return;
        }
        let view = self.view(index);
        if view.signals.reset[1] >= 1.0 {
            return;
        }
        let [width, height] = self.monitors[index].display.size;
        let pointer = self
            .pointer
            .and_then(|(shown, at)| (shown == index).then_some(at));
        let axes = axes(view.shot.forward, view.shot.above);
        self.each_mark(&view, |mark| {
            let offset = minus(mark.at, view.shot.at);
            let depth = dot(offset, view.shot.forward);
            if depth <= 0.0 || hidden_behind(&view, offset, mark.host) {
                return;
            }
            let [x, y] = std::array::from_fn(|side| {
                view.shot.focal * dot(offset, axes[side]) / depth - view.shot.shift[side]
            });
            if x.abs() >= width / height || y.abs() >= 1.0 {
                return;
            }
            let at = [(width + x * height) / 2.0, (1.0 - y) * height / 2.0];
            let disc = mark.disc * view.shot.focal / depth * height / 2.0;
            let pointed = pointer.is_some_and(|[pointed_x, pointed_y]| {
                (pointed_x - at[0]).hypot(pointed_y - at[1] - disc) < mark.reach.max(disc)
            });
            labels.push(SolarLabel {
                name: mark.name,
                at: at.map(|part| part as f32),
                ringed: mark.ringed,
                named: names == SolarNames::Always || pointed,
            });
        });
    }

    fn each_mark(&self, view: &View, mut show: impl FnMut(Mark)) {
        let free = |name, at, reach| Mark {
            name: SolarName::Named(name),
            at,
            host: None,
            ringed: false,
            reach,
            disc: 0.0,
        };
        let eye = view.shot.at;
        if let Some(figure) = view.signals.figure
            && view.signals.figure_light > 0.5
        {
            let figure = &CONSTELLATIONS[figure];
            let at = plus(eye, times(figure.middle(), STARS_DISTANCE));
            show(free(figure.name, at, 110.0));
        }
        if let Some(name) = self.drifter_name()
            && view.signals.drifter.place[3] > 0.0
        {
            let [x, y, z, _] = view.signals.drifter.place;
            let at = plus(eye, times([x, y, z], view.signals.drifter.turns[3]));
            show(free(name, at, 60.0));
        }
        for (_, craft, place) in self.flying(view) {
            show(free(craft.name, place, 26.0));
        }
        let rushes = self.rush > 1.0;
        for landmark in &LANDMARKS {
            let florida = landmark.at == CAPE_CANAVERAL;
            if (!rushes || florida)
                && let Some(at) = self.landmark_place(view, landmark, florida)
            {
                show(Mark {
                    host: Some(landmark.host.body(&view.system).0),
                    ringed: true,
                    ..free(landmark.name, at, 16.0)
                });
            }
        }
        if rushes {
            return;
        }
        let earth = view.system.places[EARTH];
        let radius = view.system.radii[EARTH];
        let upward = axes(view.shot.forward, view.shot.above)[1];
        show(Mark {
            name: SolarName::OwnEarth,
            host: Some(earth),
            disc: radius,
            ..free("", plus(earth, times(upward, radius * 1.04)), 16.0)
        });
        if view.place == WHOLE_SYSTEM && self.viewer.zoom < -0.25 {
            for ([hours, degrees], name) in VOYAGERS {
                let at = times(on_sky(hours, degrees), VOYAGER_DISTANCE);
                show(Mark {
                    ringed: true,
                    ..free(name, at, 16.0)
                });
            }
        }
    }

    fn drifter_name(&self) -> Option<&'static str> {
        self.happenings
            .iter()
            .find_map(|happening| match &happening.act {
                Act::Drifting(drifting) => drifting.name,
                Act::Capsule(capsule) => Some(capsule.name(happening.seconds)),
                _ => None,
            })
    }

    fn landmark_place(&self, view: &View, landmark: &Landmark, florida: bool) -> Option<Vector> {
        let [latitude, longitude] = landmark.at;
        let system = &view.system;
        let (center, radius, _) = landmark.host.body(system);
        let (ground, least) = match landmark.host {
            Host::World(world) => (system.on_world(world, latitude, longitude), 0.74),
            _ => {
                let turned = system.month;
                let lean = moon_lean(EARTH);
                (from_globe(latitude, 180.0 + longitude, turned, lean), 0.55)
            }
        };
        if landmark.host == Host::Moon
            && (view.place == ON_THE_MOON || view.shot.owner != Owner::World(EARTH))
        {
            return None;
        }
        let lit = florida && view.place == EARTH_PLACE && self.is_happening(Channel::Heaven);
        let distance = length(minus(center, view.shot.at));
        let at = plus(center, times(ground, radius * 1.003));
        let seen = radius * view.shot.focal / distance >= least || lit;
        let faces = dot(ground, minus(at, view.shot.at)) <= -0.12 * radius;
        (seen && faces).then_some(at)
    }
}

fn hidden_behind(view: &View, offset: Vector, host: Option<Vector>) -> bool {
    let away = length(offset);
    let direction = way(offset);
    near_bodies(&view.system, view.shot.at, view.shot.owner)
        .filter(|body| host != Some(body.at))
        .any(|body| {
            let toward = body.distance * dot(body.toward, direction);
            let beside = body.distance * body.distance - toward * toward;
            toward >= 0.0 && toward <= away && beside <= body.radius * body.radius
        })
}
