use std::f32::consts::{PI, TAU};

use config::{Rain as Options, RainWeather, SnowChanges, SnowDetail, SnowWeather};

use crate::snow::{Ledge, random};
use crate::weather::Weather;

const CELL: f32 = 4.0;
const BURIED: f32 = 11.0;
const STEP: f32 = 1.0 / 60.0;
const HOUR: f32 = 3600.0;
const REFERENCE_AREA: f32 = 1440.0 * 900.0;
const SQUARE: f32 = 40.0;
const MARGIN: f32 = 20.0;
const CORNER: f32 = 16.0;
const FLOOR_LIMIT: f32 = 24.0;
const LEDGE_LIMIT: f32 = 5.0;
const EVEN_WIND: f32 = 300.0;
const SMALLEST: f32 = 0.55;
const DROP: f32 = 1.4;
const SPLASH_SECONDS: f32 = 0.22;
const HOLDS: f32 = 5.4;
const KEEPS: f32 = 4.1;
const SPILLED: f32 = 5.6;
const SPILLS_OVER: f32 = 1.6;
const HASTY: f32 = 540.0;
const FINGER: f32 = 17.0;
const FINGER_FULL: f32 = 260.0;
const FINGER_DROP: f32 = 6.2;
const FLOWING: f32 = 0.02;
const MOST_AWAY: usize = 64;

pub type Mark = [f32; 12];

fn most_drops(detail: SnowDetail) -> usize {
    match detail {
        SnowDetail::Low => 500,
        SnowDetail::Medium => 1000,
        SnowDetail::High | SnowDetail::Automatic => 2000,
    }
}

fn sky(weather: RainWeather) -> SnowWeather {
    match weather {
        RainWeather::Changing => SnowWeather::Changing,
        RainWeather::Drizzle => SnowWeather::Flurries,
        RainWeather::Steady => SnowWeather::Snowfall,
        RainWeather::Downpour => SnowWeather::Storm,
    }
}

fn corner_chance(x: i32, y: i32) -> f32 {
    let mixed = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    let mixed = mixed as u32;
    let mixed = (mixed ^ (mixed >> 13)).wrapping_mul(1_274_126_177);
    ((mixed ^ (mixed >> 16)) >> 8) as f32 / (1 << 24) as f32
}

fn noise(x: f32, y: f32) -> f32 {
    let (column, row) = (x.floor(), y.floor());
    let ease = |part: f32| part * part * (3.0 - 2.0 * part);
    let (across, down) = (ease(x - column), ease(y - row));
    let (column, row) = (column as i32, row as i32);
    let line = |row| {
        let left = corner_chance(column, row);
        left + (corner_chance(column + 1, row) - left) * across
    };
    let top = line(row);
    top + (line(row + 1) - top) * down
}

fn grip(x: f32, y: f32) -> f32 {
    0.72 + 0.6 * noise(x / 24.0, y / 24.0)
}

struct Drop {
    at: [f32; 2],
    from: [f32; 2],
    speed: [f32; 2],
    water: f32,
    radius: f32,
    turn: f32,
    rested: f32,
    stretch: f32,
    spring: f32,
    seed: f32,
    age: f32,
    next_bead: f32,
    moving: bool,
    fresh: bool,
    next: usize,
}

impl Drop {
    fn new(at: [f32; 2], radius: f32, chance: &mut u64) -> Drop {
        Drop {
            at,
            from: at,
            speed: [0.0; 2],
            water: radius.powi(3),
            radius,
            turn: 0.0,
            rested: 0.0,
            stretch: 1.0,
            spring: 0.0,
            seed: random(chance) * TAU,
            age: 0.0,
            next_bead: 0.0,
            moving: false,
            fresh: true,
            next: NOTHING,
        }
    }

    fn sliding(at: [f32; 2], radius: f32, chance: &mut u64) -> Drop {
        Drop {
            moving: true,
            ..Drop::new(at, radius, chance)
        }
    }

    fn gone(&self) -> bool {
        self.radius < SMALLEST
    }

    fn vanish(&mut self) {
        (self.water, self.radius) = (0.0, 0.0);
    }

    fn drink(&mut self, water: f32) {
        self.water = (self.water + water).max(0.0);
        self.radius = self.water.cbrt();
    }

    fn slide(&mut self, options: &Options, size: f32, wind: f32, delta: f32, chance: &mut u64) {
        let [x, y] = self.at;
        let grip_here = grip(x, y) * size;
        if !self.moving {
            self.rested += delta;
            let tired = 1.0 - 0.22 * (self.rested / 14.0).min(1.0);
            if self.radius > HOLDS * grip_here * tired {
                (self.moving, self.rested) = (true, 0.0);
                self.turn = (random(chance) - 0.5) * 0.5;
            }
        }
        if !self.moving {
            return;
        }
        let pull = self.radius / (KEEPS * grip_here);
        let pace = 0.15 + 2.1 * options.fall * options.fall;
        let goal = ((pull * pull - 1.0) * 58.0 * pace).clamp(0.0, 700.0);
        if goal < 2.0 && self.speed[1] < 3.0 {
            (self.moving, self.speed) = (false, [0.0; 2]);
            return;
        }
        self.speed[1] += (goal - self.speed[1]) * (delta * 7.0).min(1.0);
        self.turn += (random(chance) - 0.5) * 7.0 * delta.sqrt() - self.turn * delta * 1.6;
        let easier = grip(x - 6.0, y + 5.0) - grip(x + 6.0, y + 5.0);
        let aside = (self.turn * 0.22 + easier * 1.1 + wind * 0.5).clamp(-0.9, 0.9);
        self.speed[0] = self.speed[1] * aside;
        self.at = [x + self.speed[0] * delta, y + self.speed[1] * delta];
    }

    fn bead(&mut self, before: [f32; 2], chance: &mut u64) -> Option<Drop> {
        let way = (self.at[0] - before[0]).hypot(self.at[1] - before[1]);
        self.next_bead -= way;
        self.drink(-way * self.radius * self.radius * 0.006);
        if !self.moving || self.next_bead > 0.0 {
            return None;
        }
        self.next_bead = self.radius * (1.3 + 3.2 * random(chance));
        let radius = self.radius * (0.14 + 0.22 * random(chance));
        if radius < SMALLEST {
            return None;
        }
        let aside = (random(chance) - 0.5) * self.radius * 0.7;
        let above = self.radius * (1.35 + 0.5 * self.stretch);
        Some(Drop {
            fresh: false,
            age: SPLASH_SECONDS,
            ..Drop::new([self.at[0] + aside, self.at[1] - above], radius, chance)
        })
    }

    fn wobble(&mut self, delta: f32) {
        let heavy = f32::from(u8::from(self.radius > 4.0)) * 0.1;
        let shape = 1.0 + (self.speed[1] / 130.0).min(1.0) * 0.9 + heavy;
        self.spring += ((shape - self.stretch) * 190.0 - self.spring * 11.0) * delta;
        self.stretch = (self.stretch + self.spring * delta).clamp(0.75, 2.2);
    }

    fn touches(&self, other: &Drop) -> bool {
        let tall = ((self.stretch + other.stretch) * 0.45).max(1.0);
        let away = [other.at[0] - self.at[0], (other.at[1] - self.at[1]) / tall];
        away[0].hypot(away[1]) < (self.radius + other.radius) * 0.86
    }

    fn join(&mut self, other: &mut Drop, chance: &mut u64) {
        let part = other.water / (self.water + other.water);
        for axis in 0..2 {
            self.at[axis] += (other.at[axis] - self.at[axis]) * part;
        }
        self.speed[1] += (other.speed[1] - self.speed[1]) * part;
        self.moving |= other.moving && other.radius > self.radius * 0.7;
        let side = if random(chance) < 0.5 { -1.0 } else { 1.0 };
        self.spring += 7.0 * part * side;
        self.drink(other.water);
        self.fresh = true;
        other.vanish();
    }

    fn mark(&self) -> Mark {
        let splash = 1.0 - (self.age / SPLASH_SECONDS).min(1.0);
        let lean = (self.speed[0]).atan2(self.speed[1] + 20.0) * 0.8;
        let (rough, moving) = match self.moving {
            true => (0.06, 1.0),
            false => (0.1 + 0.16 * (self.radius / 5.0).min(1.0), 0.0),
        };
        [
            self.at[0],
            self.at[1],
            self.radius * (1.0 + 0.55 * splash),
            self.stretch,
            0.0,
            self.seed,
            rough,
            lean,
            self.from[0],
            self.from[1],
            moving,
            0.0,
        ]
    }
}

const NOTHING: usize = usize::MAX;

struct Pool {
    ledge: Ledge,
    limit: f32,
    heights: Vec<f32>,
    speeds: Vec<f32>,
    spilled: [f32; 2],
}

impl Pool {
    fn new(ledge: Ledge, limit: f32) -> Pool {
        let mut pool = Pool {
            ledge,
            limit,
            heights: Vec::new(),
            speeds: Vec::new(),
            spilled: [0.0; 2],
        };
        pool.fit(ledge);
        pool
    }

    fn fit(&mut self, ledge: Ledge) {
        self.ledge = ledge;
        let cells = (ledge.width / CELL).ceil().max(2.0) as usize + 1;
        self.heights.resize(cells, 0.0);
        self.speeds.resize(cells, 0.0);
    }

    fn floor(&self) -> bool {
        self.limit == FLOOR_LIMIT
    }

    fn cell(&self, x: f32) -> Option<usize> {
        let cell = ((x - self.ledge.left) / CELL).round();
        (cell >= 0.0 && (cell as usize) < self.heights.len()).then_some(cell as usize)
    }

    fn surface(&self, cell: usize) -> f32 {
        if self.floor() {
            return self.heights[cell];
        }
        let inside = (cell.min(self.heights.len() - 1 - cell) as f32 + 0.5) * CELL;
        let short = (CORNER - inside).max(0.0);
        self.heights[cell] - (CORNER - (CORNER * CORNER - short * short).sqrt())
    }

    fn catches(&self, drop: &Drop, before: f32) -> Option<usize> {
        let cell = self.cell(drop.at[0])?;
        let top = self.ledge.top - self.surface(cell).max(0.0);
        let reach = drop.radius * 0.7;
        let came_from_above = self.floor() || before + reach <= top + 12.0;
        (drop.at[1] + reach >= top && came_from_above).then_some(cell)
    }

    fn pour(&mut self, cell: usize, drop: &Drop) {
        let share = if self.floor() { 2.0 } else { 1.6 };
        let area = PI * drop.radius * drop.radius * share;
        let hit = (drop.radius * (20.0 + drop.speed[1]) / 260.0).min(1.6);
        let last = self.heights.len() - 1;
        for near in 0..=12 {
            let away = 6usize.abs_diff(near);
            let near = (cell + near).saturating_sub(6).min(last);
            self.heights[near] += area / CELL * (7 - away) as f32 / 49.0;
            self.speeds[near] += hit * if away < 3 { -2.4 } else { 1.5 };
        }
    }

    fn sway(&mut self, drying: f32, delta: f32) {
        let last = self.heights.len() - 1;
        let (pull, calm) = match self.floor() {
            true => (700.0, 1.1),
            false => (900.0, 4.0),
        };
        let calmed = (-delta * calm).exp();
        for cell in 0..=last {
            let here = self.heights[cell];
            let around = self.heights[cell.saturating_sub(1)] + self.heights[(cell + 1).min(last)];
            let beaded = match self.floor() {
                true => 0.0,
                false => (noise(cell as f32 / 7.0, 3.0) - 0.5) * here.min(3.0) * 45.0,
            };
            let force = (around - 2.0 * here) * pull + beaded;
            self.speeds[cell] = (self.speeds[cell] + force * delta) * calmed;
        }
        let had: f32 = self.heights.iter().sum();
        for (height, speed) in self.heights.iter_mut().zip(&self.speeds) {
            *height = (*height + speed * delta).max(0.0);
        }
        let has: f32 = self.heights.iter().sum();
        let level = had / (last + 1) as f32 / self.limit;
        let drained = 0.002 + 0.012 * drying + 0.09 * level * level;
        let kept = (-delta * drained).exp() * if has > 0.0 { had / has } else { 1.0 };
        for height in &mut self.heights {
            *height = (*height * kept).min(self.limit * 2.0);
        }
    }

    fn spill(&mut self, size: f32, delta: f32, drops: &mut Vec<Drop>, chance: &mut u64) {
        let last = self.heights.len() - 1;
        let radius = SPILLED * size;
        for side in 0..2 {
            for near in 0..5.min(last) {
                let cell = [near, last - near][side];
                let over = (self.heights[cell] - SPILLS_OVER).max(0.0) * (delta * 2.5).min(1.0);
                self.heights[cell] -= over;
                self.spilled[side] += over * CELL;
            }
            if self.spilled[side] > PI * radius * radius * 0.55 {
                self.spilled[side] = 0.0;
                let ledge = self.ledge;
                let x = [
                    ledge.left - radius * 0.6,
                    ledge.left + ledge.width + radius * 0.6,
                ];
                drops.push(Drop::sliding([x[side], ledge.top + CORNER], radius, chance));
            }
        }
    }

    fn shake(&mut self, drops: &mut Vec<Drop>, chance: &mut u64) {
        for _ in 0..8 {
            let cell = (random(chance) * self.heights.len() as f32) as usize;
            if self.heights[cell] < 0.5 {
                continue;
            }
            let last = self.heights.len() - 1;
            for height in &mut self.heights[cell.saturating_sub(4)..=(cell + 4).min(last)] {
                *height *= 0.4;
            }
            let at = [self.ledge.left + cell as f32 * CELL, self.ledge.top - 8.0];
            drops.push(Drop::new(at, 2.0 + 2.5 * random(chance), chance));
        }
    }

    fn marks(&self) -> impl Iterator<Item = Mark> {
        let buried = if self.floor() { 0.0 } else { BURIED };
        let last = self.heights.len() - 1;
        let slope = move |cell: usize| {
            let around = [cell.saturating_sub(1), (cell + 1).min(last)];
            (self.surface(around[0]) - self.surface(around[1])) / (2.0 * CELL)
        };
        (1..self.heights.len()).filter_map(move |right| {
            let thick = [self.heights[right - 1], self.heights[right]];
            (thick[0].max(thick[1]) > 0.12).then(|| {
                [
                    self.ledge.left + (right - 1) as f32 * CELL,
                    self.ledge.top,
                    self.surface(right - 1),
                    self.surface(right),
                    1.0,
                    buried,
                    CELL,
                    0.0,
                    thick[0],
                    thick[1],
                    slope(right - 1),
                    slope(right),
                ]
            })
        })
    }
}

pub struct Rain {
    pub detail: SnowDetail,
    size: [f32; 2],
    weather: Weather,
    drops: Vec<Drop>,
    pools: Vec<Pool>,
    away: Vec<Pool>,
    space: u32,
    ledges: Vec<Ledge>,
    squares: Vec<usize>,
    owed: f32,
    pub amount: f32,
    pub wind: f32,
    pub time: f32,
    pointer: Option<[f32; 2]>,
    wiped: Option<[f32; 4]>,
    finger: f32,
    chance: u64,
}

impl Rain {
    pub fn new(size: [f32; 2], options: &Options, seed: u64) -> Rain {
        let mut chance = seed | 1;
        let mut rain = Rain {
            detail: options.detail,
            size,
            weather: Weather::new(sky(options.weather), &mut chance),
            drops: Vec::new(),
            pools: Vec::new(),
            away: Vec::new(),
            space: 0,
            ledges: Vec::new(),
            squares: Vec::new(),
            owed: 0.0,
            amount: 0.0,
            wind: 0.0,
            time: 0.0,
            pointer: None,
            wiped: None,
            finger: 0.0,
            chance,
        };
        rain.resize(size);
        rain
    }

    pub fn resize(&mut self, size: [f32; 2]) {
        let floor = Ledge {
            id: 0,
            left: 0.0,
            top: size[1],
            width: size[0],
            height: 0.0,
        };
        self.size = size;
        self.squares.resize(self.columns() * self.rows(), NOTHING);
        match self.pools.first_mut() {
            Some(pool) => pool.fit(floor),
            None => self.pools.push(Pool::new(floor, FLOOR_LIMIT)),
        }
    }

    fn columns(&self) -> usize {
        (self.size[0] / SQUARE).ceil().max(1.0) as usize
    }

    fn rows(&self) -> usize {
        (self.size[1] / SQUARE).ceil().max(1.0) as usize
    }

    pub fn follow(
        &mut self,
        options: &Options,
        space: u32,
        ledges: impl Iterator<Item = Ledge>,
        delta: f32,
    ) {
        let left_space = std::mem::replace(&mut self.space, space) != space;
        self.ledges.clear();
        self.ledges.extend(ledges);
        let (drops, chance) = (&mut self.drops, &mut self.chance);
        let mut index = 1;
        while let Some(pool) = self.pools.get_mut(index) {
            let before = pool.ledge;
            let now = self.ledges.iter().find(|ledge| ledge.id == before.id);
            let Some(ledge) = now.filter(|_| options.settles) else {
                if !left_space {
                    pool.shake(drops, chance);
                    self.pools.swap_remove(index);
                    continue;
                }
                if self.away.len() == MOST_AWAY {
                    self.away.remove(0);
                }
                self.away.push(self.pools.swap_remove(index));
                continue;
            };
            let moved = [ledge.left - before.left, ledge.top - before.top];
            if moved[0] != 0.0 {
                let last = pool.speeds.len() as f32 - 1.0;
                for (cell, speed) in pool.speeds.iter_mut().enumerate() {
                    *speed -= moved[0] * (cell as f32 / last - 0.5) * 1.6;
                }
            }
            if moved[0].hypot(moved[1]) > HASTY * delta.max(STEP) {
                pool.shake(drops, chance);
            }
            pool.fit(*ledge);
            index += 1;
        }
        for ledge in self.ledges.iter().filter(|_| options.settles) {
            let same = |pool: &Pool| pool.ledge.id == ledge.id;
            if self.pools[1..].iter().any(same) {
                continue;
            }
            let mut pool = match self.away.iter().position(same) {
                Some(index) => self.away.swap_remove(index),
                None => Pool::new(*ledge, LEDGE_LIMIT),
            };
            pool.fit(*ledge);
            self.pools.push(pool);
        }
    }

    pub fn flowing(&self) -> bool {
        self.detail >= SnowDetail::High && self.amount > FLOWING
    }

    fn covered(&self, [x, y]: [f32; 2]) -> bool {
        self.ledges.iter().any(|ledge| {
            x > ledge.left
                && x < ledge.left + ledge.width
                && y > ledge.top
                && y < ledge.top + ledge.height
        })
    }

    pub fn point_at(&mut self, options: &Options, at: Option<[f32; 2]>) {
        let before = std::mem::replace(&mut self.pointer, at);
        let (Some(before), Some(at)) = (before, at) else {
            return;
        };
        if !options.follows_pointer || before == at || self.covered(at) {
            return;
        }
        self.wiped = Some([at[0], at[1], before[0], before[1]]);
        for drop in &mut self.drops {
            let away = [drop.at[0] - at[0], drop.at[1] - at[1]];
            if away[0].hypot(away[1]) < FINGER + drop.radius {
                self.finger += drop.water;
                drop.vanish();
            }
        }
        if self.finger > FINGER_FULL {
            self.finger = 0.0;
            let below = [at[0], at[1] + FINGER];
            let drop = Drop::sliding(below, FINGER_DROP, &mut self.chance);
            self.drops.push(drop);
        }
    }

    pub fn step(&mut self, options: &Options, delta: f32) {
        for drop in &mut self.drops {
            drop.from = drop.at;
        }
        let steps = (delta / STEP).round().max(1.0);
        if delta > 0.0 {
            for _ in 0..steps as usize {
                self.advance(options, delta / steps);
            }
        }
    }

    fn advance(&mut self, options: &Options, delta: f32) {
        let size = DROP * 0.5 * 4f32.powf(options.size);
        self.time = (self.time + delta) % HOUR;
        self.weather.advance(
            sky(options.weather),
            SnowChanges::Normal,
            delta,
            1.0,
            &mut self.chance,
        );
        let eased = 1.0 - (-delta / 2.5).exp();
        let amount = (options.amount * 2.0 * self.weather.strength().sqrt()).min(1.0);
        self.amount += (amount - self.amount) * eased;
        let blowing = self.weather.wind(self.size[0] / 2.0, 0.0) * options.wind * 2.0;
        self.wind += ((blowing / EVEN_WIND).clamp(-1.0, 1.0) - self.wind) * eased;
        self.fall(size, delta);
        self.slide(options, size, delta);
        self.drops.retain(|drop| !drop.gone());
        self.join();
        self.drops.retain(|drop| !drop.gone());
        for pool in &mut self.pools {
            pool.sway(options.drying, delta);
            if !pool.floor() {
                pool.spill(size, delta, &mut self.drops, &mut self.chance);
            }
        }
    }

    fn fall(&mut self, size: f32, delta: f32) {
        if self.amount < 0.005 {
            return;
        }
        let screens = self.size[0] * self.size[1] / REFERENCE_AREA;
        self.owed += delta * screens * (3.0 + 190.0 * self.amount.powf(1.7));
        while self.owed >= 1.0 {
            self.owed -= 1.0;
            let chance = &mut self.chance;
            let at = [random(chance) * self.size[0], random(chance) * self.size[1]];
            let large = random(chance) > 0.975;
            let radius = match large {
                true => 4.5 + 2.0 * random(chance),
                false => 0.9 + 2.9 * random(chance).powf(2.6),
            } * size;
            if self.covered(at) {
                continue;
            }
            if self.drops.len() < most_drops(self.detail) {
                let drop = Drop::new(at, radius, &mut self.chance);
                self.drops.push(drop);
            } else {
                let fed = (random(&mut self.chance) * self.drops.len() as f32) as usize;
                self.drops[fed].drink(radius.powi(3));
                self.drops[fed].fresh = true;
            }
        }
    }

    fn slide(&mut self, options: &Options, size: f32, delta: f32) {
        let most = most_drops(self.detail);
        let crowded = 1.0 + 5.0 * (self.drops.len() as f32 / most as f32).powi(3);
        let dried = delta * (0.02 + 0.22 * options.drying) * crowded;
        for index in 0..self.drops.len() {
            let drop = &mut self.drops[index];
            let before = drop.at;
            drop.age += delta;
            drop.slide(options, size, self.wind, delta, &mut self.chance);
            let bead = drop.bead(before, &mut self.chance);
            drop.drink(-drop.radius * dried);
            drop.wobble(delta);
            let [x, y] = drop.at;
            let caught = self
                .pools
                .iter_mut()
                .find_map(|pool| pool.catches(drop, before[1]).map(|cell| (pool, cell)));
            if let Some((pool, cell)) = caught {
                pool.pour(cell, drop);
                drop.vanish();
            } else if x < -MARGIN || x > self.size[0] + MARGIN || y > self.size[1] + MARGIN {
                drop.vanish();
            }
            if let Some(bead) = bead.filter(|_| self.drops.len() < most) {
                self.drops[index].drink(-bead.water);
                self.drops.push(bead);
            }
        }
    }

    fn square(&self, [x, y]: [f32; 2]) -> [usize; 2] {
        let place = |at: f32, most: usize| ((at / SQUARE).max(0.0) as usize).min(most - 1);
        [place(x, self.columns()), place(y, self.rows())]
    }

    fn join(&mut self) {
        let columns = self.columns();
        self.squares.fill(NOTHING);
        for index in 0..self.drops.len() {
            let [column, row] = self.square(self.drops[index].at);
            let first = &mut self.squares[row * columns + column];
            self.drops[index].next = std::mem::replace(first, index);
        }
        for index in 0..self.drops.len() {
            let drop = &mut self.drops[index];
            if std::mem::take(&mut drop.fresh) || drop.moving {
                self.join_around(index);
            }
        }
    }

    fn join_around(&mut self, index: usize) {
        let [column, row] = self.square(self.drops[index].at);
        let around = |at: usize, most: usize| at.saturating_sub(1)..(at + 2).min(most);
        for row in around(row, self.rows()) {
            for column in around(column, self.columns()) {
                let mut other = self.squares[row * self.columns() + column];
                while other != NOTHING {
                    let next = self.drops[other].next;
                    if other != index
                        && let Ok([drop, other]) = self.drops.get_disjoint_mut([index, other])
                        && !drop.gone()
                        && !other.gone()
                        && drop.touches(other)
                    {
                        match drop.water < other.water {
                            true => other.join(drop, &mut self.chance),
                            false => drop.join(other, &mut self.chance),
                        }
                    }
                    other = next;
                }
            }
        }
    }

    pub fn marks(&mut self) -> impl Iterator<Item = Mark> {
        let finger = self.wiped.take().map(|[x, y, from_x, from_y]| {
            [
                x, y, FINGER, 1.0, 2.0, 0.0, 0.0, 0.0, from_x, from_y, 0.5, 0.0,
            ]
        });
        let drops = self.drops.iter().map(Drop::mark);
        drops
            .chain(self.pools.iter().flat_map(Pool::marks))
            .chain(finger)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [f32; 2] = [1440.0, 900.0];
    const WINDOW: Ledge = Ledge {
        id: 7,
        left: 300.0,
        top: 250.0,
        width: 500.0,
        height: 300.0,
    };

    fn dry() -> Options {
        Options {
            amount: 0.0,
            ..Options::default()
        }
    }

    fn run(rain: &mut Rain, options: &Options, seconds: f32) {
        for _ in 0..(seconds * 30.0) as usize {
            rain.step(options, 1.0 / 30.0);
        }
    }

    #[test]
    fn a_small_drop_stays_a_heavy_one_slides_and_two_that_touch_keep_their_water() {
        let mut rain = Rain::new(SIZE, &dry(), 3);
        for (x, radius) in [(300.0, 2.0), (700.0, 13.0), (1000.0, 3.0), (1003.0, 4.0)] {
            let drop = Drop::new([x, 100.0], radius, &mut rain.chance);
            rain.drops.push(drop);
        }
        rain.join();
        rain.drops.retain(|drop| !drop.gone());
        assert_eq!(rain.drops.len(), 3);
        assert!((rain.drops[2].water - 91.0).abs() < 1e-3);
        run(&mut rain, &dry(), 1.0);
        assert_eq!(rain.drops[0].at, [300.0, 100.0]);
        assert!(rain.drops[1].at[1] > 150.0);
    }

    #[test]
    fn stirring_a_pool_makes_no_water() {
        let mut pool = Pool::new(WINDOW, LEDGE_LIMIT);
        pool.heights.fill(2.0);
        let water = |pool: &Pool| pool.heights.iter().sum::<f32>();
        let before = water(&pool);
        for _ in 0..60 {
            for (cell, speed) in pool.speeds.iter_mut().enumerate() {
                *speed += cell as f32 - 60.0;
            }
            pool.sway(0.0, STEP);
        }
        assert!(water(&pool) <= before * 1.001);
    }

    #[test]
    fn a_long_downpour_keeps_flowing_within_its_limits_and_gathers_on_a_window() {
        for detail in [SnowDetail::Low, SnowDetail::High] {
            let options = Options {
                weather: RainWeather::Downpour,
                amount: 1.0,
                size: 0.7,
                detail,
                ..Options::default()
            };
            let mut rain = Rain::new(SIZE, &options, 11);
            rain.follow(&options, 1, [WINDOW].into_iter(), 0.0);
            run(&mut rain, &options, 120.0);
            let mut flowing = 0;
            for _ in 0..300 {
                rain.step(&options, 1.0 / 30.0);
                flowing += usize::from(rain.drops.iter().any(|drop| drop.moving));
            }
            assert!(flowing > 150);
            assert!(rain.drops.len() <= most_drops(detail) + 20);
            let sound =
                |drop: &Drop| drop.at[0].is_finite() && (SMALLEST..45.0).contains(&drop.radius);
            assert!(rain.drops.iter().all(sound));
            for pool in &rain.pools {
                let level = pool.heights.iter().sum::<f32>() / pool.heights.len() as f32;
                assert!(level > 0.2 && level <= pool.limit * 2.0, "{level}");
            }
        }
    }

    #[test]
    fn the_water_of_a_window_waits_on_its_desktop_and_falls_when_it_closes() {
        let options = Options::default();
        let mut rain = Rain::new(SIZE, &options, 5);
        rain.follow(&options, 1, [WINDOW].into_iter(), 0.0);
        rain.pools[1].heights.fill(3.0);
        rain.follow(&options, 2, std::iter::empty(), 0.0);
        assert!(rain.pools.len() == 1 && rain.drops.is_empty());
        rain.follow(&options, 1, [WINDOW].into_iter(), 0.0);
        assert_eq!(rain.pools[1].heights[5], 3.0);
        assert!(rain.covered([500.0, 400.0]) && !rain.covered([500.0, 200.0]));
        rain.follow(&options, 1, std::iter::empty(), 0.0);
        assert_eq!(rain.pools.len(), 1);
        assert!(!rain.drops.is_empty());
    }
}
