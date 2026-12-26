mod weather;

use malaysia_config::Snow as Options;

use crate::weather::Weather;

pub const CELL: f32 = 3.0;
pub const BURIED: f32 = 11.0;
const REFERENCE_AREA: f32 = 1280.0 * 800.0;
const FLAKES: f32 = 900.0;
const MOST_FLAKES: usize = 5000;
const MOST_CLUMPS: usize = 600;
const MOST_AWAY: usize = 64;
const CRYSTAL_RADIUS: f32 = 3.3;
const MARGIN: f32 = 12.0;
const CORNER: f32 = 20.0;
const FLOOR_LIMIT: f32 = 30.0;
const LEDGE_LIMIT: [f32; 2] = [4.0, 15.0];
const LIMIT_PER_WIDTH: f32 = 0.025;
const LANDS_ON_A_LEDGE: f32 = 0.4;
const GROWTH: f32 = 0.1;
const MELTING_SECONDS: f32 = 600.0;
const SHAKEN_SPEED: f32 = 420.0;
const DRIFTING_WIND: f32 = 90.0;
const POINTER_REACH: f32 = 80.0;
const SWEEP_REACH: f32 = 18.0;
const SWEEP_SPEED: f32 = 60.0;
const GRAVITY: f32 = 520.0;

pub fn random(chance: &mut u64) -> f32 {
    *chance ^= *chance << 13;
    *chance ^= *chance >> 7;
    *chance ^= *chance << 17;
    (*chance >> 40) as f32 / (1 << 24) as f32
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ledge {
    pub id: u32,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Ledge {
    fn covers(&self, other: &Ledge) -> bool {
        self.top <= other.top && other.top < self.top + self.height
    }
}

pub struct Mark {
    pub center: [f32; 2],
    pub radius: f32,
    pub angle: f32,
    pub opacity: f32,
    pub crystal: bool,
}

struct Flake {
    at: [f32; 2],
    depth: f32,
    radius: f32,
    phase: f32,
    spin: f32,
    angle: f32,
    push: [f32; 2],
}

struct Clump {
    at: [f32; 2],
    speed: [f32; 2],
    radius: f32,
    age: f32,
}

pub struct Drift {
    pub ledge: Ledge,
    pub floor: bool,
    pub limit: f32,
    pub heights: Vec<f32>,
    covered: Vec<[f32; 2]>,
    seen_at: [f32; 2],
    speed: [f32; 2],
}

impl Drift {
    fn new(ledge: Ledge, floor: bool) -> Drift {
        let mut drift = Drift {
            ledge,
            floor,
            limit: 0.0,
            heights: Vec::new(),
            covered: Vec::new(),
            seen_at: [ledge.left, ledge.top],
            speed: [0.0; 2],
        };
        drift.fit(ledge);
        drift
    }

    fn fit(&mut self, ledge: Ledge) {
        self.ledge = ledge;
        self.limit = match self.floor {
            true => FLOOR_LIMIT,
            false => (ledge.width * LIMIT_PER_WIDTH).clamp(LEDGE_LIMIT[0], LEDGE_LIMIT[1]),
        };
        self.heights
            .resize((ledge.width / CELL).ceil().max(1.0) as usize, 0.0);
    }

    pub fn surface(&self, cell: usize) -> f32 {
        let inside = (cell.min(self.heights.len() - 1 - cell) as f32 + 0.5) * CELL;
        let short = (CORNER - inside).max(0.0);
        let rounded = match self.floor {
            true => 0.0,
            false => CORNER - (CORNER * CORNER - short * short).sqrt(),
        };
        self.heights[cell] - rounded
    }

    fn cell(&self, x: f32) -> Option<usize> {
        let cell = ((x - self.ledge.left) / CELL).floor();
        (cell >= 0.0 && (cell as usize) < self.heights.len()).then_some(cell as usize)
    }

    fn catches(&self, x: f32, from: f32, to: f32) -> bool {
        self.cell(x).is_some_and(|cell| {
            let surface = self.ledge.top - self.heights[cell];
            let covered = |[left, right]: &[f32; 2]| (*left..*right).contains(&x);
            from <= surface + 3.0 && to >= surface && !self.covered.iter().any(covered)
        })
    }

    fn grow(&mut self, x: f32, amount: f32) {
        let Some(cell) = self.cell(x) else {
            return;
        };
        let last = self.heights.len() - 1;
        for near in cell.saturating_sub(3)..=(cell + 3).min(last) {
            let share = 1.0 - near.abs_diff(cell) as f32 / 4.0;
            let room = (1.0 - self.heights[near] / self.limit).max(0.0);
            self.heights[near] += amount * share * room;
        }
    }

    fn shed(
        &mut self,
        cell: usize,
        part: f32,
        speed: [f32; 2],
        clumps: &mut Vec<Clump>,
        chance: &mut u64,
    ) {
        let height = self.heights[cell];
        let fallen = height * part.min(1.0);
        self.heights[cell] -= fallen;
        if clumps.len() < MOST_CLUMPS && random(chance) < fallen * 0.7 {
            clumps.push(Clump {
                at: [
                    self.ledge.left + (cell as f32 + random(chance)) * CELL,
                    self.ledge.top - height * random(chance),
                ],
                speed: [
                    speed[0] * (0.3 + 0.9 * random(chance)) + (random(chance) - 0.5) * 110.0,
                    speed[1] - random(chance) * 110.0,
                ],
                radius: 1.0 + random(chance) * 2.0,
                age: 0.0,
            });
        }
    }

    fn slump(&mut self, delta: f32) {
        let last = self.heights.len() - 1;
        let mut level = |low: usize| {
            let step = self.heights[low + 1] - self.heights[low];
            let part = match step.abs() > 2.0 {
                true => 0.2,
                false => (delta * 1.5).min(0.1),
            };
            self.heights[low + 1] -= step * part;
            self.heights[low] += step * part;
        };
        (0..last).for_each(&mut level);
        (0..last).rev().for_each(level);
        let kept = (-delta / MELTING_SECONDS).exp();
        for cell in 0..=last {
            let edge = match self.floor {
                true => f32::INFINITY,
                false => (cell.min(last - cell) as f32 + 0.3).sqrt() * 3.2,
            };
            self.heights[cell] = (self.heights[cell] * kept).min(edge);
        }
    }

    fn blow(&mut self, wind: f32, delta: f32, clumps: &mut Vec<Clump>, chance: &mut u64) {
        let carried = ((wind.abs() - DRIFTING_WIND) / 400.0).clamp(0.0, 1.0) * delta * 6.0;
        if carried == 0.0 {
            return;
        }
        let last = self.heights.len() - 1;
        let (lee, forward) = match wind > 0.0 {
            true => (last, true),
            false => (0, false),
        };
        self.shed(lee, carried, [wind * 0.6, 0.0], clumps, chance);
        for step in 1..=last {
            let (from, to) = match forward {
                true => (last - step, last - step + 1),
                false => (step, step - 1),
            };
            let room = (1.0 - self.heights[to] / self.limit).max(0.0);
            let moved = self.heights[from] * carried.min(0.5) * room;
            self.heights[from] -= moved;
            self.heights[to] += moved;
        }
    }
}

#[derive(Default)]
struct Pointer {
    at: Option<[f32; 2]>,
    seen_at: Option<[f32; 2]>,
    speed: [f32; 2],
}

pub struct Snow {
    size: [f32; 2],
    pace: f32,
    weather: Weather,
    flakes: Vec<Flake>,
    clumps: Vec<Clump>,
    drifts: Vec<Drift>,
    away: Vec<Drift>,
    space: u32,
    pointer: Pointer,
    time: f32,
    chance: u64,
}

fn flake(size: [f32; 2], y: f32, chance: &mut u64) -> Flake {
    let depth = random(chance);
    Flake {
        at: [random(chance) * size[0], y],
        depth,
        radius: 1.0 + depth * depth * 3.4,
        phase: random(chance) * std::f32::consts::TAU,
        spin: 0.6 + random(chance),
        angle: random(chance) * std::f32::consts::TAU,
        push: [0.0; 2],
    }
}

impl Snow {
    pub fn new(size: [f32; 2], options: &Options, pace: f32, seed: u64) -> Snow {
        let mut chance = seed | 1;
        let mut snow = Snow {
            size,
            pace,
            weather: Weather::new(options.weather, &mut chance),
            flakes: Vec::new(),
            clumps: Vec::with_capacity(MOST_CLUMPS),
            drifts: Vec::new(),
            away: Vec::new(),
            space: 0,
            pointer: Pointer::default(),
            time: 0.0,
            chance,
        };
        snow.resize(size);
        for _ in 0..snow.wanted_flakes(options) {
            let y = random(&mut snow.chance) * size[1];
            snow.flakes.push(flake(size, y, &mut snow.chance));
        }
        snow
    }

    pub fn resize(&mut self, size: [f32; 2]) {
        self.size = size;
        let floor = Ledge {
            id: 0,
            left: 0.0,
            top: size[1],
            width: size[0],
            height: 0.0,
        };
        match self.drifts.first_mut() {
            Some(drift) => drift.fit(floor),
            None => self.drifts.push(Drift::new(floor, true)),
        }
    }

    pub fn follow(&mut self, space: u32, ledges: impl Iterator<Item = Ledge> + Clone) {
        let left_space = std::mem::replace(&mut self.space, space) != space;
        let mut index = 1;
        while let Some(drift) = self.drifts.get_mut(index) {
            match ledges.clone().find(|ledge| ledge.id == drift.ledge.id) {
                Some(ledge) => {
                    if ledge != drift.ledge {
                        drift.fit(ledge);
                    }
                    index += 1;
                }
                None if left_space => {
                    if self.away.len() == MOST_AWAY {
                        self.away.remove(0);
                    }
                    self.away.push(self.drifts.swap_remove(index));
                }
                None => {
                    for cell in 0..drift.heights.len() {
                        drift.shed(cell, 1.0, [0.0; 2], &mut self.clumps, &mut self.chance);
                    }
                    self.drifts.swap_remove(index);
                }
            }
        }
        for ledge in ledges.clone() {
            let known = self.drifts[1..]
                .iter()
                .any(|drift| drift.ledge.id == ledge.id);
            if known {
                continue;
            }
            let mut drift = Drift::new(ledge, false);
            if let Some(index) = self.away.iter().position(|away| away.ledge.id == ledge.id) {
                drift.heights = self.away.swap_remove(index).heights;
                drift.fit(ledge);
            }
            self.drifts.push(drift);
        }
        for drift in &mut self.drifts[1..] {
            let ledge = drift.ledge;
            let in_front = ledges.clone().take_while(|front| front.id != ledge.id);
            drift.covered.clear();
            drift.covered.extend(
                in_front
                    .filter(|front| front.covers(&ledge))
                    .map(|front| [front.left, front.left + front.width]),
            );
        }
    }

    pub fn holds(&self, id: u32) -> bool {
        self.drifts[1..]
            .iter()
            .chain(&self.away)
            .any(|drift| drift.ledge.id == id)
    }

    pub fn point_at(&mut self, at: Option<[f32; 2]>) {
        self.pointer.at = at;
    }

    fn wanted_flakes(&self, options: &Options) -> usize {
        let screens = self.size[0] * self.size[1] / REFERENCE_AREA;
        let wanted = screens * FLAKES * options.amount * self.weather.air.flakes;
        (wanted as usize).min(MOST_FLAKES)
    }

    pub fn step(&mut self, options: &Options, delta: f32) {
        if delta <= 0.0 {
            return;
        }
        self.time += delta;
        self.weather
            .advance(options.weather, delta, self.pace, &mut self.chance);
        self.pointer.speed = match (self.pointer.at, self.pointer.seen_at) {
            (Some(now), Some(before)) => {
                std::array::from_fn(|axis| (now[axis] - before[axis]) / delta)
            }
            _ => [0.0; 2],
        };
        self.pointer.seen_at = self.pointer.at;
        let wanted = self.wanted_flakes(options);
        while self.flakes.len() < wanted {
            let y = -MARGIN - random(&mut self.chance) * self.size[1];
            self.flakes.push(flake(self.size, y, &mut self.chance));
        }
        self.fall(options, delta, wanted);
        self.tumble(options, delta);
        self.settle(options, delta);
    }

    fn fall(&mut self, options: &Options, delta: f32, wanted: usize) {
        let [width, height] = self.size;
        let air = self.weather.air;
        let breeze = options.wind * 2.0;
        let pointer = self.pointer.at.filter(|_| options.follows_pointer);
        let calmed = 1.0 - (delta * 2.5).min(1.0);
        let mut index = 0;
        while index < self.flakes.len() {
            let flake = &mut self.flakes[index];
            flake.push = flake.push.map(|push| push * calmed);
            if let Some([x, y]) = pointer {
                let away = [flake.at[0] - x, flake.at[1] - y];
                let distance = away[0].hypot(away[1]);
                if distance < POINTER_REACH && distance > 0.1 {
                    let force = (1.0 - distance / POINTER_REACH).powi(2) * 1500.0 * delta;
                    let dragged = self.pointer.speed.map(|speed| speed * delta * 1.2);
                    flake.push[0] += away[0] / distance * force + dragged[0];
                    flake.push[1] += away[1] / distance * force + dragged[1];
                }
            }
            let [x, from] = flake.at;
            let wind = self.weather.wind(x, from) * breeze * (0.4 + flake.depth * 0.8);
            let sway = (self.time * flake.spin * 1.6 + flake.phase).sin() * 14.0;
            let fall = (26.0 + flake.depth * 52.0) * air.fall;
            let x = x + (wind + sway + flake.push[0]) * delta;
            let y = from + (fall + flake.push[1]) * delta;
            flake.at = [(x + MARGIN).rem_euclid(width + 2.0 * MARGIN) - MARGIN, y];
            flake.angle += delta * flake.spin * (0.5 + wind.abs() * 0.01);
            let [x, y] = flake.at;
            let landed = flake.depth > 0.3
                && self
                    .drifts
                    .iter_mut()
                    .filter(|drift| drift.floor || options.settles)
                    .find(|drift| {
                        drift.catches(x, from, y)
                            && (drift.floor || random(&mut self.chance) < LANDS_ON_A_LEDGE)
                    })
                    .map(|drift| {
                        let grown = flake.radius * flake.radius * GROWTH * self.pace;
                        drift.grow(x, grown);
                    })
                    .is_some();
            if !landed && y <= height + MARGIN {
                index += 1;
            } else if self.flakes.len() > wanted {
                self.flakes.swap_remove(index);
            } else {
                self.flakes[index] = crate::flake(self.size, -MARGIN, &mut self.chance);
                index += 1;
            }
        }
    }

    fn tumble(&mut self, options: &Options, delta: f32) {
        let bottom = self.size[1] + MARGIN;
        let drifts = &mut self.drifts;
        self.clumps.retain_mut(|clump| {
            let from = clump.at[1];
            clump.age += delta;
            clump.speed[0] *= 1.0 - delta;
            clump.speed[1] += GRAVITY * delta;
            for axis in 0..2 {
                clump.at[axis] += clump.speed[axis] * delta;
            }
            let [x, y] = clump.at;
            let caught = (clump.age > 0.12 && clump.speed[1] > 0.0)
                .then(|| {
                    drifts
                        .iter_mut()
                        .filter(|drift| drift.floor || options.settles)
                        .find(|drift| drift.catches(x, from, y))
                })
                .flatten();
            if let Some(drift) = caught {
                drift.grow(x, clump.radius * 0.4);
                return false;
            }
            y < bottom
        });
    }

    fn settle(&mut self, options: &Options, delta: f32) {
        let breeze = options.wind * 2.0;
        let pointer = self.pointer.at.filter(|_| options.follows_pointer);
        let sweep = self.pointer.speed;
        for drift in &mut self.drifts {
            let (clumps, chance) = (&mut self.clumps, &mut self.chance);
            let now = [drift.ledge.left, drift.ledge.top];
            drift.speed = std::array::from_fn(|axis| {
                (drift.speed[axis] + (now[axis] - drift.seen_at[axis]) / delta) / 2.0
            });
            drift.seen_at = now;
            let speed = drift.speed[0].hypot(drift.speed[1]);
            let shaken = match drift.floor {
                true => 0.0,
                false if !options.settles => delta * 7.0,
                false => ((speed - SHAKEN_SPEED) / 900.0).clamp(0.0, 1.0) * delta * 7.0,
            };
            if shaken > 0.0 {
                let thrown = [drift.speed[0] * 0.5, (drift.speed[1] * 0.3).min(0.0)];
                for cell in 0..drift.heights.len() {
                    let part = shaken * (0.5 + random(chance));
                    drift.shed(cell, part, thrown, clumps, chance);
                }
            }
            if let Some([x, y]) = pointer.filter(|_| sweep[0].hypot(sweep[1]) > SWEEP_SPEED) {
                let first = ((x - SWEEP_REACH - now[0]) / CELL).max(0.0) as usize;
                let last = ((x + SWEEP_REACH - now[0]) / CELL).max(0.0) as usize;
                for cell in first..last.min(drift.heights.len()) {
                    if y > now[1] - drift.heights[cell] - 12.0 && y < now[1] + 10.0 {
                        let thrown = [sweep[0] * 0.4, sweep[1] * 0.25 - 40.0];
                        drift.shed(cell, delta * 22.0, thrown, clumps, chance);
                    }
                }
            }
            let middle = now[0] + drift.ledge.width / 2.0;
            let wind = self.weather.wind(middle, now[1]) * breeze;
            drift.blow(wind, delta, clumps, chance);
            drift.slump(delta * self.pace);
        }
    }

    pub fn marks(&self) -> impl Iterator<Item = Mark> {
        let size = self.weather.air.size;
        let flakes = self.flakes.iter().map(move |flake| Mark {
            center: flake.at,
            radius: flake.radius * size,
            angle: flake.angle,
            opacity: 0.4 + flake.depth * 0.6,
            crystal: flake.radius * size > CRYSTAL_RADIUS,
        });
        flakes.chain(self.clumps.iter().map(|clump| Mark {
            center: clump.at,
            radius: clump.radius,
            angle: 0.0,
            opacity: 1.0,
            crystal: false,
        }))
    }

    pub fn drifts(&self) -> &[Drift] {
        &self.drifts
    }

    pub fn drifting(&self, options: &Options) -> bool {
        (self.weather.air.wind * options.wind * 2.0).abs() > DRIFTING_WIND
    }

    pub fn haze(&self) -> f32 {
        self.weather.air.haze
    }
}

#[cfg(test)]
mod tests {
    use malaysia_config::SnowWeather;

    use super::*;

    const SIZE: [f32; 2] = [1280.0, 800.0];
    const WINDOW: Ledge = Ledge {
        id: 1,
        left: 217.0,
        top: 143.0,
        width: 845.0,
        height: 500.0,
    };

    fn options(weather: SnowWeather) -> Options {
        Options {
            weather,
            ..Options::default()
        }
    }

    fn run(snow: &mut Snow, options: &Options, seconds: f32) {
        for _ in 0..(seconds * 20.0) as usize {
            snow.step(options, 1.0 / 20.0);
        }
    }

    fn highest(drift: &Drift) -> f32 {
        drift.heights.iter().copied().fold(0.0, f32::max)
    }

    #[test]
    fn snow_piles_on_the_floor_and_on_a_window_and_never_passes_its_limit() {
        let snowing = options(SnowWeather::Snowfall);
        let mut snow = Snow::new(SIZE, &snowing, 1.0, 5);
        snow.follow(1, [WINDOW].into_iter());
        run(&mut snow, &snowing, 900.0);
        for drift in snow.drifts() {
            assert!(highest(drift) > 2.0 && highest(drift) <= drift.limit);
            assert!(drift.heights.iter().all(|height| *height >= 0.0));
        }
    }

    #[test]
    fn no_snow_lands_on_the_part_of_a_window_that_another_covers() {
        let snowing = options(SnowWeather::Snowfall);
        let mut snow = Snow::new(SIZE, &snowing, 1.0, 5);
        let front = Ledge {
            id: 2,
            left: 0.0,
            top: 60.0,
            width: 640.0,
            height: 300.0,
        };
        snow.follow(1, [front, WINDOW].into_iter());
        run(&mut snow, &snowing, 120.0);
        let behind = &snow.drifts()[2];
        assert_eq!(behind.ledge, WINDOW);
        let covered = ((front.width - WINDOW.left) / CELL) as usize;
        let mean = |cells: &[f32]| cells.iter().sum::<f32>() / cells.len() as f32;
        let (hidden, open) = behind.heights.split_at(covered);
        assert!(mean(open) > 1.0 && mean(&hidden[..covered / 2]) < mean(open) / 10.0);
    }

    #[test]
    fn a_window_dragged_fast_loses_its_snow_and_one_moved_slowly_keeps_it() {
        let snowing = options(SnowWeather::Flurries);
        let kept_after = |step: f32| {
            let mut snow = Snow::new(SIZE, &snowing, 1.0, 5);
            snow.follow(1, [WINDOW].into_iter());
            snow.drifts[1].heights.fill(8.0);
            for frame in 0..30 {
                let left = WINDOW.left + frame as f32 * step;
                snow.follow(1, [Ledge { left, ..WINDOW }].into_iter());
                snow.step(&snowing, 1.0 / 60.0);
            }
            snow.drifts[1].heights.iter().sum::<f32>()
        };
        assert!(kept_after(1.0) > 2.0 * kept_after(30.0));
    }

    #[test]
    fn a_window_left_on_another_desktop_has_its_snow_when_it_is_shown_again() {
        let snowing = options(SnowWeather::Flurries);
        let mut snow = Snow::new(SIZE, &snowing, 1.0, 5);
        snow.follow(1, [WINDOW].into_iter());
        snow.drifts[1].heights.fill(8.0);
        snow.follow(2, std::iter::empty());
        assert!(snow.drifts().len() == 1 && snow.clumps.is_empty());
        snow.follow(1, [WINDOW].into_iter());
        assert!(snow.drifts()[1].heights.iter().all(|height| *height == 8.0));
    }

    #[test]
    fn a_closed_window_drops_its_snow_and_leaves_no_ledge() {
        let snowing = options(SnowWeather::Flurries);
        let mut snow = Snow::new(SIZE, &snowing, 1.0, 5);
        snow.follow(1, [WINDOW].into_iter());
        snow.drifts[1].heights.fill(8.0);
        snow.follow(1, std::iter::empty());
        assert_eq!(snow.drifts().len(), 1);
        assert!(!snow.clumps.is_empty() && snow.clumps.len() <= MOST_CLUMPS);
        run(&mut snow, &snowing, 5.0);
        assert!(snow.clumps.is_empty());
    }

    #[test]
    fn snow_told_not_to_settle_leaves_a_window_and_does_not_land_on_it_again() {
        let snowing = Options {
            settles: false,
            ..options(SnowWeather::Flurries)
        };
        let mut snow = Snow::new(SIZE, &snowing, 1.0, 5);
        snow.follow(1, [WINDOW].into_iter());
        snow.drifts[1].heights.fill(8.0);
        run(&mut snow, &snowing, 6.0);
        assert!(highest(&snow.drifts()[1]) < 0.1 && snow.clumps.is_empty());
    }

    #[test]
    fn a_storm_has_far_more_flakes_than_flurries_and_no_value_stops_being_a_number() {
        let flakes = |weather| {
            let options = Options {
                amount: 1.0,
                wind: 1.0,
                ..options(weather)
            };
            let mut snow = Snow::new(SIZE, &options, 1.0, 5);
            snow.follow(1, [WINDOW].into_iter());
            for frame in 0..3600 {
                let angle = frame as f32 / 20.0;
                snow.point_at(Some([
                    640.0 + 400.0 * angle.sin(),
                    400.0 + 390.0 * angle.cos(),
                ]));
                snow.step(&options, 1.0 / 60.0);
            }
            assert!(
                snow.marks()
                    .all(|mark| mark.center.iter().all(|part| part.is_finite()))
            );
            snow.flakes.len()
        };
        assert!(flakes(SnowWeather::Storm) > 4 * flakes(SnowWeather::Flurries));
    }
}
