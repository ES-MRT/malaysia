use config::{
    Behind, BlackHole as Options, HOLE_LIGHT, HoleEvent, HoleLook, HoleScene, HoleSpread,
    MOST_HOLES, OneHole,
};

use super::layout::{Area, Layout, SPAN, largeness};
use super::life::{Life, Shape, smooth};
use super::trip::Trip;
use crate::snow::random;
use crate::solar::SolarDisplay;

pub const HOLE_VALUES: usize = 32;
pub const PERIOD: f64 = 896.0;
const DISTANCE: f32 = 37.0;
const STEEPEST: f32 = 85.0;
const INNERMOST_EDGE: f32 = 5.0;
const WIDEST_DISC: f32 = 11.0;
const NO_DISC: f32 = 3.0;
const DIMMEST: f32 = 0.2;
const BRIGHTEST: f32 = 3.2;
const DARKEST_LIGHT: f32 = 0.05;
const STRONGEST_BEND: f32 = 1.4;
const CONFINED_REACH: f32 = 16.0;
const STAGGER: f32 = 0.45;
const LONGEST_STAGGER: f32 = 6.0;
const GATHERING: f32 = 1.6;
const SEEDS: f32 = 50.0;
const SEED_STEP: f32 = 7.3;
const BURST_EVERY: f64 = 5.5;

#[derive(Clone, Debug)]
struct Hole {
    shown: OneHole,
    lives: Vec<Life>,
    at: [f32; 2],
    trip: Trip,
    going: bool,
}

#[derive(Clone, Debug)]
struct Swarm {
    scene: HoleScene,
    layout: Layout,
    holes: Vec<Hole>,
    fitted: f32,
    confined: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoleSpot {
    pub id: u32,
    pub at: [f32; 2],
    pub ring: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Zone {
    pub from: [u32; 2],
    pub size: [u32; 2],
}

#[derive(Debug, Default)]
pub struct Sky {
    pub behind: Behind,
    pub part: f32,
    pub glow: f32,
    pub aura: [f32; 2],
}

pub struct Swarms {
    options: Options,
    displays: Vec<SolarDisplay>,
    swarms: Vec<Swarm>,
    seconds: f64,
    seed: f32,
    chance: u64,
    whole: bool,
    wallpaper_light: [u8; 3],
}

struct Light {
    unstable: f32,
    widened: f32,
    shine: f32,
    wave: [f32; 2],
    bend: f32,
    tilt: f32,
}

fn steady(value: i64, seed: f32) -> f32 {
    let mut chance = (value.unsigned_abs() + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    chance ^= u64::from(seed.to_bits()) << 16;
    random(&mut chance);
    random(&mut chance)
}

fn drift(at: f64, seed: f32) -> f32 {
    let cell = at.floor();
    let part = smooth((at - cell) as f32);
    let [before, after] = [0, 1].map(|next| steady(cell as i64 + next, seed));
    (before + (after - before) * part) * 2.0 - 1.0
}

impl Light {
    const STEADY: Light = Light {
        unstable: 0.0,
        widened: 1.0,
        shine: 1.0,
        wave: [NO_DISC, 0.0],
        bend: 1.0,
        tilt: 0.0,
    };

    fn at(seconds: f64, unstable: f32, seed: f32) -> Light {
        if unstable <= 0.0 {
            return Light::STEADY;
        }
        let turn = (seconds / BURST_EVERY).floor();
        let since = (seconds - turn * BURST_EVERY) as f32 - 1.5 * steady(turn as i64, seed);
        let burst = match since > 0.0 {
            true => (since / 0.25).min(1.0) * (-(since - 0.25).max(0.0) / 0.9).exp(),
            false => 0.0,
        };
        let dip = |at: f32| (1.0 - (since - at).abs() / 0.2).max(0.0);
        let failing = match steady(turn as i64 + 40, seed) > 0.35 {
            true => dip(-0.55) + 0.7 * dip(-0.05),
            false => 0.0,
        };
        let calm = 1.0 - (failing + burst).min(1.0);
        let flicker = 0.5 * drift(seconds * 2.2, seed) * calm
            + 0.03 * drift(seconds * 9.0 + 50.0, seed)
            + 1.3 * burst
            - 1.05 * failing;
        Light {
            unstable,
            widened: 1.0 + unstable * (0.16 * drift(seconds * 0.5, seed) + 0.45 * burst),
            shine: (1.0 + unstable * flicker).max(0.12),
            wave: [NO_DISC + since.max(0.0) * 5.5, unstable * 1.5 * burst],
            bend: 1.0 + unstable * 0.35 * burst,
            tilt: unstable * 0.012 * drift(seconds * 0.6 + 20.0, seed),
        }
    }
}

impl Hole {
    fn new(shown: OneHole, layout: &Layout, look: &HoleLook, displays: usize) -> Hole {
        let mut chance = u64::from(shown.id) + 1;
        chance = chance.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        Hole {
            at: layout.space.point(shown.place),
            trip: Trip::new(shown.own.as_ref().unwrap_or(look), &mut chance),
            lives: vec![Life::UNBORN; displays],
            going: false,
            shown,
        }
    }

    fn look<'a>(&'a self, scene: &'a HoleScene) -> &'a HoleLook {
        self.shown.own.as_ref().unwrap_or(&scene.look)
    }

    fn gone(&self) -> bool {
        self.lives.iter().all(Life::gone)
    }
}

impl Swarm {
    fn new(scene: &HoleScene, layout: Layout) -> Swarm {
        Swarm {
            scene: scene.clone(),
            fitted: layout.fitted(scene),
            confined: f32::from(u8::from(scene.holes.len() > 1)),
            holes: Vec::new(),
            layout,
        }
    }

    fn follow(&mut self, scene: &HoleScene, layout: Layout, displays: usize) {
        let moved = self.layout != layout;
        for hole in &mut self.holes {
            if moved {
                let part = self.layout.space.part(hole.at);
                hole.at = layout.space.point(part);
            }
            hole.going = true;
        }
        for shown in scene.shown() {
            let known = self.holes.iter_mut().find(|hole| hole.shown.id == shown.id);
            match known {
                Some(hole) => {
                    if hole.shown.place != shown.place {
                        hole.at = layout.space.point(shown.place);
                    }
                    (hole.going, hole.shown) = (false, shown);
                }
                None => self
                    .holes
                    .push(Hole::new(shown, &layout, &scene.look, displays)),
            }
        }
        self.scene.clone_from(scene);
        self.layout = layout;
    }

    fn advance(&mut self, delta: f32, chance: &mut u64) {
        let part = (GATHERING * delta).min(1.0);
        let several = f32::from(u8::from(self.scene.holes.len() > 1));
        self.fitted += (self.layout.fitted(&self.scene) - self.fitted) * part;
        self.confined += (several - self.confined) * part;
        let (scene, layout, fitted) = (&self.scene, &self.layout, self.fitted);
        for hole in self.holes.iter_mut().filter(|hole| !hole.going) {
            let look = *hole.shown.own.as_ref().unwrap_or(&scene.look);
            let trip = &mut hole.trip;
            trip.advance(&look, layout, fitted, &mut hole.at, delta, chance);
        }
    }

    fn place_again(&mut self) {
        for hole in &mut self.holes {
            hole.at = self.layout.space.point(hole.shown.place);
        }
    }

    fn sweep(&mut self) {
        let others_stay = self.holes.len() > 1;
        let mut first = true;
        self.holes.retain(|hole| {
            let carries_the_sky = std::mem::take(&mut first) && others_stay;
            !hole.going || carries_the_sky || !hole.gone()
        });
    }

    fn place(&self, hole: &Hole, look: &HoleLook, display: Area, spread: HoleSpread) -> [f32; 2] {
        let place = match spread {
            HoleSpread::Together => return display.part(hole.at),
            _ => self.layout.space.part(hole.at),
        };
        if spread == HoleSpread::Own || display == self.layout.reference {
            return place;
        }
        let trip = &hole.trip;
        let frame = |area: Area, axis: usize| {
            let alone = Layout {
                space: area,
                reference: area,
                areas: vec![area],
            };
            let beyond = -[15.0, 9.0][axis] * alone.scale(look, self.fitted);
            let ring = alone.ring(look, self.fitted);
            (ring + (beyond - ring) * trip.beyond) / area.size[axis]
        };
        [0, 1].map(|axis| {
            let (own, other) = (frame(self.layout.reference, axis), frame(display, axis));
            let part = (place[axis] - own) / (1.0 - 2.0 * own);
            let mapped = other + part * (1.0 - 2.0 * other);
            place[axis] + (mapped - place[axis]) * trip.mapped
        })
    }
}

impl Swarms {
    pub fn new(options: &Options, seed: u64) -> Swarms {
        let mut chance = seed | 1;
        let mut swarms = Swarms {
            options: options.clone(),
            displays: Vec::new(),
            swarms: Vec::new(),
            seconds: 8.0,
            seed: random(&mut chance) * SEEDS,
            chance,
            whole: false,
            wallpaper_light: HOLE_LIGHT,
        };
        swarms.follow(options);
        swarms
    }

    pub fn set_displays(&mut self, displays: Vec<SolarDisplay>) {
        if self.displays == displays {
            return;
        }
        let known: Vec<Option<usize>> = displays
            .iter()
            .map(|display| self.displays.iter().position(|old| old.id == display.id))
            .collect();
        let first = self.displays.is_empty();
        if self.options.spread == HoleSpread::Own && !first {
            let swarms = known
                .iter()
                .map(|old| self.swarms[old.unwrap_or(0)].clone());
            self.swarms = swarms.collect();
        }
        for hole in self.swarms.iter_mut().flat_map(|swarm| &mut swarm.holes) {
            let lives = known.iter().map(|old| {
                let shared = hole.lives.first().copied().unwrap_or(Life::UNBORN);
                old.and_then(|old| hole.lives.get(old).copied())
                    .unwrap_or(shared)
            });
            hole.lives = lives.collect();
        }
        self.displays = displays;
        self.arrange();
        if first {
            for swarm in &mut self.swarms {
                swarm.place_again();
            }
            if self.whole {
                self.settle();
            }
        }
    }

    pub fn follow(&mut self, options: &Options) {
        let spread = self.options.spread;
        self.options.clone_from(options);
        let main = self
            .displays
            .iter()
            .position(|display| display.main)
            .unwrap_or(0);
        match (spread == HoleSpread::Own, options.spread == HoleSpread::Own) {
            (false, true) => {
                let shared = self.swarms.first().cloned();
                let swarms = shared.iter().cycle().take(self.displays.len().max(1));
                self.swarms = swarms.cloned().collect();
            }
            (true, false) => {
                self.swarms.swap(0, main);
                self.swarms.truncate(1);
            }
            _ => {}
        }
        self.arrange();
        if options.now == Some(HoleEvent::Birth) {
            self.birth();
        }
    }

    pub fn set_wallpaper_light(&mut self, light: [u8; 3]) -> bool {
        let changed = std::mem::replace(&mut self.wallpaper_light, light) != light;
        if changed {
            self.arrange();
        }
        changed
    }

    fn arrange(&mut self) {
        let own = self.options.spread == HoleSpread::Own;
        let count = if own { self.displays.len().max(1) } else { 1 };
        let lives = self.displays.len().max(1);
        for index in 0..count {
            let layout = Layout::new(&self.options, &self.displays, index);
            let identity = self.displays.get(index).map(|display| &display.identity);
            let scene = identity
                .filter(|_| own)
                .map_or(&self.options.scene, |it| self.options.on(it))
                .lit(self.wallpaper_light);
            if index == self.swarms.len() {
                self.swarms.push(Swarm::new(&scene, layout.clone()));
            }
            self.swarms[index].follow(&scene, layout, lives);
        }
    }

    pub fn birth(&mut self) {
        let holes = self.swarms.iter_mut().flat_map(|swarm| &mut swarm.holes);
        for hole in holes.filter(|hole| !hole.going) {
            for life in &mut hole.lives {
                (life.leaving, life.again) = (true, true);
            }
        }
    }

    pub fn settle(&mut self) {
        self.whole = true;
        self.keep_lives(false);
        for swarm in &mut self.swarms {
            swarm.fitted = swarm.layout.fitted(&swarm.scene);
            swarm.confined = f32::from(u8::from(swarm.scene.holes.len() > 1));
            for hole in &mut swarm.holes {
                hole.lives.iter_mut().for_each(Life::settle);
                if hole.trip.mass < 1.0 || !swarm.layout.holds(hole.at) {
                    hole.at = swarm.layout.space.point(hole.shown.place);
                }
                hole.trip = Trip::new(hole.look(&swarm.scene), &mut self.chance);
            }
            swarm.sweep();
        }
    }

    fn keep_lives(&mut self, leaving: bool) {
        for swarm in &mut self.swarms {
            let gap = STAGGER.min(LONGEST_STAGGER / swarm.holes.len().max(1) as f32);
            for (index, display) in self.displays.iter().enumerate() {
                let hidden = self.options.hidden_on.contains(&display.identity);
                let mut born = 0;
                for hole in &mut swarm.holes {
                    let life = &mut hole.lives[index];
                    let leaves = leaving || hole.going || hidden;
                    if leaves {
                        life.again = false;
                    }
                    if leaves == life.leaving || life.again {
                        continue;
                    }
                    life.leaving = leaves;
                    life.waits = 0.0;
                    if !leaves && life.part == 0.0 {
                        life.waits = gap * born as f32;
                        born += 1;
                        if !self.options.cinematic {
                            life.skip_star();
                        }
                    }
                }
            }
        }
    }

    pub fn advance(&mut self, delta: f32, leaving: bool) {
        self.seconds += f64::from(delta);
        self.keep_lives(leaving);
        for swarm in &mut self.swarms {
            swarm.advance(delta, &mut self.chance);
            for hole in &mut swarm.holes {
                hole.lives.iter_mut().for_each(|life| life.advance(delta));
            }
            swarm.sweep();
        }
    }

    fn lives(&self) -> impl Iterator<Item = &Life> {
        let swarms = self.swarms.iter().enumerate();
        let own = self.options.spread == HoleSpread::Own;
        swarms.flat_map(move |(index, swarm)| {
            swarm.holes.iter().flat_map(move |hole| {
                let lives = hole.lives.iter().enumerate();
                lives
                    .filter(move |(display, _)| !own || *display == index)
                    .map(|(_, life)| life)
            })
        })
    }

    pub fn gone(&self) -> bool {
        !self.displays.is_empty() && self.lives().all(Life::gone)
    }

    pub fn changing(&self) -> bool {
        self.lives().any(Life::changing)
    }

    pub fn travels(&self) -> bool {
        let mut swarms = self.swarms.iter();
        swarms.any(|swarm| {
            let mut holes = swarm.holes.iter();
            holes.any(|hole| hole.look(&swarm.scene).path != config::HolePath::Still)
        })
    }

    pub fn covers(&self) -> bool {
        let mut displays = 0..self.displays.len();
        !self.displays.is_empty()
            && displays.all(|display| {
                let swarm = self.swarm(display);
                swarm.scene.behind != Behind::Wallpaper && self.sky_part(display) == 1.0
            })
    }

    fn swarm(&self, display: usize) -> &Swarm {
        match self.options.spread {
            HoleSpread::Own => &self.swarms[display],
            _ => &self.swarms[0],
        }
    }

    pub fn shown_on(&self, output: u32) -> Option<usize> {
        let mut displays = self.displays.iter();
        let display = displays.position(|display| display.id == output)?;
        let mut holes = self.swarm(display).holes.iter();
        holes
            .any(|hole| !hole.lives[display].gone())
            .then_some(display)
    }

    fn sky_part(&self, display: usize) -> f32 {
        let holes = self.swarm(display).holes.iter();
        holes.fold(0.0, |most, hole| hole.lives[display].sky.max(most))
    }

    pub fn turn(&self) -> f32 {
        (self.seconds / PERIOD).fract() as f32
    }

    pub fn spots(&self, display: usize) -> Vec<HoleSpot> {
        let (swarm, area) = (self.swarm(display), Area::of(&self.displays[display]));
        let holes = swarm.holes.iter().filter(|hole| !hole.going);
        holes
            .map(|hole| {
                let look = hole.look(&swarm.scene);
                let measured = self.measured(swarm, area);
                HoleSpot {
                    id: hole.shown.id,
                    at: swarm.place(hole, look, area, self.options.spread),
                    ring: measured.ring(look, swarm.fitted) / area.size[1],
                }
            })
            .collect()
    }

    fn measured(&self, swarm: &Swarm, area: Area) -> Layout {
        let reference = match self.options.spread {
            HoleSpread::Together => swarm.layout.reference,
            _ => area,
        };
        Layout {
            space: area,
            reference,
            areas: vec![area],
        }
    }

    pub fn frame(
        &self,
        display: usize,
        size: (u32, u32),
        values: &mut Vec<[f32; HOLE_VALUES]>,
        zones: &mut Vec<Zone>,
    ) -> Sky {
        values.clear();
        zones.clear();
        let swarm = self.swarm(display);
        let area = Area::of(&self.displays[display]);
        let mut sky = Sky {
            behind: swarm.scene.behind,
            part: match swarm.scene.behind {
                Behind::Wallpaper => 0.0,
                _ => smooth(self.sky_part(display)),
            },
            ..Sky::default()
        };
        let mut lit = false;
        for (index, hole) in swarm.holes.iter().enumerate() {
            let life = &hole.lives[display];
            let shown = !life.gone() && life.waits <= 0.0;
            if index > 0 && (!shown || values.len() == MOST_HOLES) {
                continue;
            }
            let drawn = self.drawn(swarm, hole, display, area, size, index);
            sky.glow = sky.glow.max(drawn.glow);
            if shown && !lit {
                (sky.aura, lit) = (drawn.aura, true);
            }
            values.push(drawn.values);
            zones.push(drawn.zone);
        }
        sky
    }

    fn drawn(
        &self,
        swarm: &Swarm,
        hole: &Hole,
        display: usize,
        area: Area,
        size: (u32, u32),
        index: usize,
    ) -> Drawn {
        let (look, life) = (hole.look(&swarm.scene), &hole.lives[display]);
        let size = [size.0 as f32, size.1 as f32];
        let points = size[1] / area.size[1];
        let measured = match self.options.spread {
            HoleSpread::Together => swarm.layout.reference.size.map(|side| side * points),
            _ => size,
        }
        .map(|side| side * swarm.fitted);
        let scale = (measured[0] / SPAN[0]).min(measured[1] / SPAN[1]) * largeness(look);
        let own = match self.options.spread {
            HoleSpread::Own => display as f32 * 3.1,
            _ => 0.0,
        };
        let seed = self.seed + hole.shown.id as f32 * SEED_STEP + own;
        let settled = smooth(life.part * 8.0 - 7.0);
        let unstable = if look.disc_shown {
            look.unstable * settled
        } else {
            0.0
        };
        let light = Light::at(self.seconds, unstable, self.seed);
        let shape = life.shape(scale, measured);
        let edge = match look.disc_shown {
            true => {
                let edge = INNERMOST_EDGE + look.disc * WIDEST_DISC;
                edge * (light.widened * shape.widened + shape.falling)
            }
            false => NO_DISC,
        };
        let disc = f32::from(u8::from(look.disc_shown));
        let grain = disc * look.grain.max(shape.falling.min(1.0));
        let living = disc * look.living;
        let mass = shape.mass * (0.0005 + 0.9995 * smooth(hole.trip.mass));
        let place = swarm.place(hole, look, area, self.options.spread);
        let color = hole.trip.light;
        let strongest = color.into_iter().fold(DARKEST_LIGHT, f32::max);
        let [red, green, blue] = color.map(|part| part / strongest);
        let radius = scale * mass;
        let distance = DISTANCE / mass;
        let bend = (look.bend * light.bend).min(1.0) * (0.5 + look.density);
        let Shape { star, burst, .. } = shape;
        let bursting = burst[1] > 0.001 || burst[2] > 0.001;
        let glow = radius
            .max(scale.min(star[0] * 0.3))
            .max(if bursting { scale * 0.5 } else { 0.0 })
            .max(0.02 * scale);
        let (zone, reach) = match index {
            0 => (Zone::default(), 0.0),
            _ => reached(place, size, edge / distance, edge * radius, radius, &shape),
        };
        let [left, top] = zone.from.map(|side| side as f32);
        Drawn {
            zone,
            glow,
            aura: [
                0.14 * living + 0.16 * light.wave[1],
                0.03 * living + 0.07 * light.wave[1],
            ],
            values: [
                place[0],
                place[1],
                radius,
                distance,
                red,
                green,
                blue,
                DIMMEST + look.brightness * look.brightness * BRIGHTEST,
                ((look.tilt + light.tilt - 0.5) * 2.0 * STEEPEST).to_radians(),
                edge,
                bend.min(STRONGEST_BEND),
                4f32.powf(2.0 * look.density - 1.0) * shape.gas,
                f32::from(u8::from(look.beamed)),
                living,
                light.unstable,
                light.shine,
                grain,
                seed,
                if index == 0 { swarm.confined } else { 1.0 },
                reach,
                light.wave[0],
                light.wave[1],
                left,
                top,
                star[0],
                star[1],
                star[2],
                star[3],
                burst[0],
                burst[1],
                burst[2],
                burst[3],
            ],
        }
    }
}

struct Drawn {
    values: [f32; HOLE_VALUES],
    zone: Zone,
    glow: f32,
    aura: [f32; 2],
}

fn reached(
    place: [f32; 2],
    size: [f32; 2],
    near: f32,
    gas: f32,
    radius: f32,
    shape: &Shape,
) -> (Zone, f32) {
    let [star, ..] = shape.star;
    let [shell, strength, flash, wide] = shape.burst;
    let seen = 1.05 * gas / (1.0 - near * near).max(0.1).sqrt();
    let shell = if strength > 0.001 { shell * 1.15 } else { 0.0 };
    let flash = if flash > 0.001 { wide * 3.0 } else { 0.0 };
    let reach = seen
        .max(CONFINED_REACH * radius)
        .max(star * 4.5)
        .max(shell)
        .max(flash)
        .max(2.0)
        .ceil();
    let from = [0, 1].map(|axis| (place[axis] * size[axis] - reach).floor().max(0.0));
    let to = [0, 1].map(|axis| (place[axis] * size[axis] + reach).ceil().min(size[axis]));
    let zone = Zone {
        from: from.map(|side| side as u32),
        size: [0, 1].map(|axis| (to[axis] - from[axis]).max(0.0) as u32),
    };
    (zone, reach)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holes_that_leave_while_others_arrive_never_fill_more_than_the_frame_holds() {
        let hole = |id| OneHole {
            id,
            place: [0.5; 2],
            own: None,
        };
        let mut options = Options::default();
        options.scene.show((0..99).map(hole).collect());
        let mut swarms = Swarms::new(&options, 1);
        swarms.set_displays(vec![SolarDisplay::alone((1600, 1000))]);
        swarms.settle();
        options.scene.show((99..198).map(hole).collect());
        swarms.follow(&options);
        let (mut values, mut zones) = (Vec::new(), Vec::new());
        let mut most = 0;
        for _ in 0..200 {
            swarms.advance(0.05, false);
            swarms.frame(0, (1600, 1000), &mut values, &mut zones);
            most = most.max(values.len());
        }
        assert_eq!(most, MOST_HOLES);
    }
}
