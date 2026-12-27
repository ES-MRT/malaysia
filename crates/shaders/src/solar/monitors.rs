use config::{SOLAR_VIEW, SolarCamera, SolarScenes, SolarSystem};

use super::camera::{
    Column, EARTH_PLACE, FOCAL, Fit, MOST_COLUMNS, ON_THE_MOON, Shot, Strip, Trip, Viewer,
    owner_of, straight_up,
};
use super::events::Act;
use super::math::{
    Vector, axes, blended, dot, length, minus, mixed, plus, smoothest, times, toward, way,
};
use super::signals::{Channel, Living, Signals};
use super::system::{EARTH, System};
use super::universe::{Universe, whole};

const MOVE_SECONDS: f64 = 3.2;
const SHARED_WIDTH: f64 = 0.5;

#[derive(PartialEq)]
pub struct SolarDisplay {
    pub id: u32,
    pub identity: String,
    pub main: bool,
    pub at: [f64; 2],
    pub size: [f64; 2],
}

#[derive(Clone, Copy, PartialEq)]
struct OwnView {
    place: usize,
    camera: SolarCamera,
    turn: f64,
    tilt: f64,
    zoom: f64,
}

impl OwnView {
    fn of(options: &SolarSystem) -> OwnView {
        OwnView {
            place: options.place as usize,
            camera: options.camera,
            turn: options.turn.into(),
            tilt: options.tilt.into(),
            zoom: options.zoom.into(),
        }
    }

    fn seen_from(self) -> (usize, SolarCamera) {
        (self.place, self.camera)
    }
}

pub struct Monitor {
    pub display: SolarDisplay,
    pub options: SolarSystem,
    own: Option<OwnView>,
    zoom: f64,
    since: f64,
    goal: Option<Option<(usize, SolarCamera)>>,
    from: Shot,
    moved: f64,
    dimmed: f64,
    angle: f64,
    shift: [f64; 2],
    pub shot: Shot,
}

pub struct View {
    pub system: System,
    pub shot: Shot,
    pub signals: Signals,
    pub place: usize,
    pub focus: Vector,
    pub focus_up: Vector,
    pub glow_width: f64,
    pub dimmed: f64,
    pub craft: bool,
}

struct Pillar {
    start: f64,
    end: f64,
    eye: f64,
    angle: f64,
}

impl Monitor {
    fn new(display: SolarDisplay, shot: Shot) -> Monitor {
        Monitor {
            display,
            options: SolarSystem::default(),
            own: None,
            zoom: 0.0,
            since: 0.0,
            goal: None,
            from: shot,
            moved: 1.0,
            dimmed: 0.0,
            angle: 0.0,
            shift: [0.0; 2],
            shot,
        }
    }

    pub fn stands_alone(&self) -> bool {
        !self.display.main && self.own.is_some()
    }

    fn center(&self) -> [f64; 2] {
        std::array::from_fn(|side| self.display.at[side] + self.display.size[side] / 2.0)
    }

    fn right(&self) -> f64 {
        self.display.at[0] + self.display.size[0]
    }
}

impl Universe {
    pub fn set_displays(&mut self, mut displays: Vec<SolarDisplay>) {
        let has_main = displays.iter().any(|display| display.main);
        let first = displays
            .iter_mut()
            .min_by(|one, other| one.identity.cmp(&other.identity));
        if let Some(first) = first {
            first.main |= !has_main;
        }
        if displays
            .iter()
            .eq(self.monitors.iter().map(|monitor| &monitor.display))
        {
            return;
        }
        self.happenings
            .retain(|happening| happening.monitor.is_none());
        self.pointer = None;
        self.monitors = displays
            .into_iter()
            .map(|display| Monitor::new(display, self.viewer.shot))
            .collect();
        if let Some(main) = self.monitors.iter().find(|monitor| monitor.display.main) {
            let [width, height] = main.display.size;
            self.viewer.fit = Fit::of(width, height);
        }
        self.place_monitors();
        self.move_monitors(0.0);
    }

    pub fn monitor(&self, id: u32) -> Option<usize> {
        self.monitors
            .iter()
            .position(|monitor| monitor.display.id == id)
    }

    pub fn is_main(&self, index: usize) -> bool {
        self.monitors[index].display.main
    }

    pub(super) fn place_monitors(&mut self) {
        for monitor in &mut self.monitors {
            let display = &monitor.display;
            if display.main {
                monitor.options = self.options.clone();
                continue;
            }
            monitor.options = self.options.on(&display.identity);
            let owns = self.options.owns(&display.identity, &SOLAR_VIEW);
            let own = owns.then(|| OwnView::of(&monitor.options));
            if monitor.own.map(OwnView::seen_from) != own.map(OwnView::seen_from) {
                monitor.zoom = own.map_or(0.0, |own| own.zoom);
                monitor.since = self.system.seconds;
            }
            monitor.own = own;
        }
    }

    fn main_height(&self) -> f64 {
        self.monitors
            .iter()
            .find(|monitor| monitor.display.main)
            .map_or(1.0, |monitor| monitor.display.size[1])
    }

    pub(super) fn pixels_in_a_dot(&self, index: usize, width: u32) -> u32 {
        let logical = self.monitors[index].display.size[0];
        (f64::from(width) / logical).round().max(1.0) as u32
    }

    fn whitens(&self) -> bool {
        self.takeover()
            .is_some_and(|happening| match &happening.act {
                Act::Heaven(heaven) => heaven.whitens(happening.seconds),
                _ => false,
            })
    }

    fn in_strip(&self, monitor: &Monitor) -> bool {
        if monitor.display.main {
            return true;
        }
        let follows = monitor.own.is_none();
        match self.options.scenes {
            _ if !self.taken_over() => follows,
            SolarScenes::Everywhere => true,
            SolarScenes::FromEachPlace => follows || self.whitens(),
            SolarScenes::MainDisplay => false,
        }
    }

    fn lay_out_strip(&mut self) {
        let Some(main) = self
            .monitors
            .iter()
            .position(|monitor| monitor.display.main)
        else {
            return;
        };
        let [middle_x, middle_y] = self.monitors[main].center();
        let half = self.monitors[main].display.size[1] / 2.0;
        let focal = FOCAL * half;
        let mut pillars: Vec<Pillar> = Vec::with_capacity(self.monitors.len());
        let (mut bottom, mut top) = (0.0_f64, 0.0_f64);
        for monitor in self
            .monitors
            .iter()
            .filter(|monitor| self.in_strip(monitor))
        {
            let ([left, up], [width, height]) = (monitor.display.at, monitor.display.size);
            bottom = bottom.min((middle_y - up - height) / half);
            top = top.max((middle_y - up) / half);
            let shared = pillars.iter_mut().find(|pillar| {
                let common = pillar.end.min(left + width) - pillar.start.max(left);
                common > SHARED_WIDTH * width.min(pillar.end - pillar.start)
            });
            match shared {
                Some(pillar) => {
                    pillar.start = pillar.start.min(left);
                    pillar.end = pillar.end.max(left + width);
                }
                None => pillars.push(Pillar {
                    start: left,
                    end: left + width,
                    eye: left + width / 2.0,
                    angle: 0.0,
                }),
            }
        }
        pillars.sort_by(|one, other| one.start.total_cmp(&other.start));
        let holds = |pillar: &Pillar, x: f64| (pillar.start..=pillar.end).contains(&x);
        let center = pillars
            .iter()
            .position(|pillar| holds(pillar, middle_x))
            .unwrap_or_default();
        pillars[center].eye = middle_x;
        for index in center + 1..pillars.len() {
            let near = (pillars[index - 1].end - pillars[index - 1].eye) / focal;
            let half_width = (pillars[index].end - pillars[index].start) / 2.0 / focal;
            pillars[index].angle = pillars[index - 1].angle + near.atan() + half_width.atan();
        }
        for index in (0..center).rev() {
            let near = (pillars[index + 1].eye - pillars[index + 1].start) / focal;
            let half_width = (pillars[index].end - pillars[index].start) / 2.0 / focal;
            pillars[index].angle = pillars[index + 1].angle - near.atan() - half_width.atan();
        }
        let mut strip = Strip {
            columns: [Column::default(); MOST_COLUMNS],
            count: pillars.len().min(MOST_COLUMNS),
            bottom,
            top,
        };
        for (column, pillar) in strip.columns.iter_mut().zip(&pillars) {
            *column = Column {
                start: (pillar.start - middle_x) / half,
                end: (pillar.end - middle_x) / half,
                middle: (pillar.eye - middle_x) / half,
                angle: pillar.angle,
            };
        }
        let mut widest: f64 = 0.0;
        let mut spread = 0;
        for index in 0..self.monitors.len() {
            if !self.in_strip(&self.monitors[index]) {
                continue;
            }
            spread += 1;
            let monitor = &mut self.monitors[index];
            let [x, y] = monitor.center();
            let Some(pillar) = pillars.iter().find(|pillar| holds(pillar, x)) else {
                continue;
            };
            let height = monitor.display.size[1];
            monitor.angle = pillar.angle;
            monitor.shift = [
                (x - pillar.eye) / (height / 2.0),
                (middle_y - y) / (height / 2.0),
            ];
            let (along, across) = pillar.angle.sin_cos();
            for x in [
                monitor.display.at[0] - pillar.eye,
                monitor.right() - pillar.eye,
            ] {
                for y in [middle_y - y - height / 2.0, middle_y - y + height / 2.0] {
                    let far = (x * x + y * y + focal * focal).sqrt();
                    let ahead = (across * focal - along * x) / far;
                    widest = widest.max(ahead.clamp(-1.0, 1.0).acos());
                }
            }
        }
        self.viewer.strip = strip;
        self.glow_width = match spread {
            0 | 1 => 1.0,
            _ => (FOCAL * widest / 2.0).max(1.001),
        };
    }

    fn own_viewer(&self, index: usize) -> Option<Viewer> {
        let monitor = &self.monitors[index];
        let OwnView {
            place,
            camera,
            turn,
            tilt,
            ..
        } = monitor.own?;
        let [width, height] = monitor.display.size;
        let mut viewer = Viewer {
            shot: Shot {
                focal: match place {
                    ON_THE_MOON => (FOCAL * monitor.zoom.exp2()).max(1.0),
                    _ => FOCAL,
                },
                shift: [0.0; 2],
                owner: owner_of(place),
                grown: whole(place),
                ..monitor.shot
            },
            place,
            fit: Fit::of(width, height),
            strip: Strip::single(width / height),
            camera,
            yaw: turn,
            pitch: tilt,
            zoom: monitor.zoom,
            since: monitor.since,
        };
        let mut system = self.system;
        system.grown = viewer.shot.grown;
        system.settle();
        viewer.shot = viewer.pose(&system, self.still);
        Some(viewer)
    }

    pub(super) fn on_monitor<T>(
        &mut self,
        monitor: Option<usize>,
        act: impl FnOnce(&mut Universe) -> T,
    ) -> T {
        let Some(viewer) = monitor.and_then(|index| self.own_viewer(index)) else {
            return act(self);
        };
        let trip: Option<Trip> = self.trip.take();
        let grown = std::mem::replace(&mut self.system.grown, viewer.shot.grown);
        let before = std::mem::replace(&mut self.viewer, viewer);
        self.viewer.camera = SolarCamera::Still;
        self.system.settle();
        let result = act(self);
        (self.viewer, self.trip, self.system.grown) = (before, trip, grown);
        self.system.settle();
        result
    }

    fn goal_shot(&self, index: usize) -> Shot {
        let monitor = &self.monitors[index];
        if !self.in_strip(monitor)
            && let Some(viewer) = self.own_viewer(index)
        {
            return viewer.shot;
        }
        let shot = self.viewer.shot;
        let [right, upward] = self.viewer.axes();
        let (along, across) = monitor.angle.sin_cos();
        Shot {
            forward: way(plus(times(shot.forward, across), times(right, along))),
            above: upward,
            focal: shot.focal * self.main_height() / monitor.display.size[1],
            shift: monitor.shift,
            ..shot
        }
    }

    pub(super) fn move_monitors(&mut self, delta: f64) {
        self.lay_out_strip();
        let hides = self.taken_over() && self.options.scenes == SolarScenes::MainDisplay;
        let returns = self.taken_over() && self.options.scenes == SolarScenes::FromEachPlace;
        for index in 0..self.monitors.len() {
            let monitor = &mut self.monitors[index];
            if let Some(own) = monitor.own {
                let part = if self.still { 1.0 } else { toward(8.0, delta) };
                monitor.zoom += (own.zoom - monitor.zoom) * part;
            }
            let goal = self.goal_shot(index);
            let strip = self.in_strip(&self.monitors[index]);
            let jumps = self.still || self.whitens();
            let monitor = &mut self.monitors[index];
            let own = monitor.own.map(OwnView::seen_from);
            let wanted = own.filter(|_| !strip);
            if monitor.display.main || monitor.goal.is_none() {
                monitor.moved = 1.0;
                monitor.goal = Some(wanted);
            } else if monitor.goal != Some(wanted) {
                monitor.from = monitor.shot;
                let back = wanted.is_none() && returns && monitor.own.is_some();
                monitor.moved = if jumps || back { 1.0 } else { 0.0 };
                monitor.goal = Some(wanted);
            }
            monitor.shot = if monitor.moved < 1.0 {
                monitor.moved = (monitor.moved + delta / MOVE_SECONDS).min(1.0);
                between(&monitor.from, &goal, smoothest(monitor.moved))
            } else {
                goal
            };
            let dimmed = f64::from(u8::from(hides && !monitor.display.main));
            monitor.dimmed += (dimmed - monitor.dimmed) * toward(1.5, delta);
        }
    }

    pub(super) fn view(&self, index: usize) -> View {
        let monitor = &self.monitors[index];
        let strip = self.in_strip(monitor);
        let mut signals = self.signals;
        let mut system = self.system;
        for happening in &self.happenings {
            let channel = happening.channel();
            let elsewhere = match happening.monitor {
                None => !strip,
                Some(shown) => shown != index,
            };
            if elsewhere && !channel.takes_over() {
                signals.clear(channel);
            }
        }
        let shot = monitor.shot;
        let mut focus = self.viewer.shot.forward;
        let mut focus_up = self.viewer.axes()[1];
        let mut glow_width = self.glow_width;
        if !strip && self.is_happening(Channel::Incursion) {
            signals.clear(Channel::Incursion);
        }
        if !strip && self.is_happening(Channel::Heaven) {
            let reset = signals.reset;
            signals.clear(Channel::Heaven);
            if self.options.scenes == SolarScenes::MainDisplay {
                system.blur = 0.0;
            } else {
                signals.reset = reset;
            }
            focus = way(minus(system.places[EARTH], shot.at));
            focus_up = straight_up(focus);
            glow_width = FOCAL * std::f64::consts::FRAC_PI_2;
        }
        system.grown = shot.grown;
        system.settle();
        View {
            system,
            shot,
            signals,
            place: if strip {
                self.viewer.place
            } else {
                monitor.own.map_or(EARTH_PLACE, |own| own.place)
            },
            focus,
            focus_up,
            glow_width,
            dimmed: monitor.dimmed,
            craft: monitor.options.craft,
        }
    }

    pub(super) fn living_on(&self, index: usize, shot: &Shot) -> impl Iterator<Item = &Living> {
        let monitor = &self.monitors[index];
        let [width, height] = monitor.display.size;
        let across = width / height + shot.shift[0].abs();
        let half = (across.hypot(1.0 + shot.shift[1].abs()) / shot.focal).atan();
        let edge = (half + 0.12).min(3.1).cos();
        let forward = shot.forward;
        let shown = self.in_strip(monitor);
        self.living.iter().filter(move |living| {
            let [x, y, z, _] = living.drawn.place;
            shown && dot([x, y, z], forward) > edge
        })
    }

    pub(super) fn pointed_way(&self, monitor: Option<usize>) -> Option<Vector> {
        let (index, [x, y]) = self.pointer?;
        let pointed = self.monitors.get(index)?;
        let place = (!self.in_strip(pointed)).then_some(index);
        if place != monitor {
            return None;
        }
        let [width, height] = pointed.display.size;
        let shot = pointed.shot;
        let [right, upward] = axes(shot.forward, shot.above);
        let across = (2.0 * x - width) / height + shot.shift[0];
        let up = 1.0 - 2.0 * y / height + shot.shift[1];
        Some(way(plus(
            times(shot.forward, shot.focal),
            plus(times(right, across), times(upward, up)),
        )))
    }
}

fn between(from: &Shot, to: &Shot, part: f64) -> Shot {
    let mix = |a: f64, b: f64| a + (b - a) * part;
    let above = mixed(from.above, to.above, part);
    Shot {
        at: mixed(from.at, to.at, part),
        forward: blended(from.forward, to.forward, part),
        above: if length(above) > 0.01 {
            way(above)
        } else {
            to.above
        },
        focal: mix(from.focal, to.focal),
        shift: std::array::from_fn(|side| mix(from.shift[side], to.shift[side])),
        owner: if part > 0.5 { to.owner } else { from.owner },
        grown: mix(from.grown, to.grown),
    }
}
