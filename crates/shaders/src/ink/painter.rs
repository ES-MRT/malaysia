use std::f32::consts::TAU;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::time::Instant;

use config::{FluidInk, InkCrossing, InkEvent, InkFlow, InkPalette, MOST_INKS, SnowDetail};
use design::{
    FLUID_INK_BLACK_FLASH, FLUID_INK_BLACK_FLASH_NIGHT, FLUID_INK_BLACK_FLASH_PAPER,
    FLUID_INK_DUSK, FLUID_INK_EMBER, FLUID_INK_LAGOON, FLUID_INK_NANAMI, FLUID_INK_NANAMI_NIGHT,
    FLUID_INK_NANAMI_PAPER, FLUID_INK_NIGHT, FLUID_INK_NIGHT_EDGE, FLUID_INK_ORCHARD,
    FLUID_INK_PAPER, FLUID_INK_SEVEN_TO_THREE, FLUID_INK_SEVEN_TO_THREE_NIGHT,
    FLUID_INK_SEVEN_TO_THREE_PAPER, FLUID_INK_WARM_PAPER,
};

use super::layout::{Plan, Slice, arranged};
use crate::draw::{
    Pass, bind_sources, clearing, encode, field, refill, render_pipeline, sources_layout,
};
use crate::overlay::Above;
use crate::snow::random;
use crate::solar::SolarDisplay;

const ROWS: [u32; 3] = [96, 144, 192];
const LARGEST_STAGE: f32 = 40.0 / 12.0;
const PIGMENT_CELLS: u32 = 5;
const PRESSURE_PASSES: usize = 24;
const JETS: usize = 3;
const BRUSHES: usize = 4;
const MOST_BRUSHES: usize = 16;
const MOST_SPLATS: usize = JETS + MOST_BRUSHES + 1;
const MOST_NEAR: usize = 8;
const INKS_IN_A_FIELD: usize = 3;
const CROP_AT: usize = 12;
const STAGE_VALUES: usize = 16 + 4 * MOST_NEAR * (3 + MOST_INKS);
const STEP_VALUES: usize = 8 + 16 * MOST_SPLATS;
const WARM_STEPS: usize = 260;
const WARM_STEP: f32 = 1.0 / 45.0;
const WARM_DROPS: usize = 80;
const FIRST_DROP: usize = 20;
const WARM_STEPS_IN_FLIGHT: usize = 2;
const STEP: f32 = 1.0 / 60.0;
const MOST_STEPS: usize = 3;
const LONGEST_WAIT: f32 = STEP * MOST_STEPS as f32;
const SHORTEST_WAIT: f32 = 1.0 / 90.0;
const EXPOSURE: f32 = 1.35;
const WIDEST_BLEND: f32 = 0.85;
const AMOUNTS: f32 = 9.0;
const LONGEST_LASTING: f32 = 1.0 / 16.0;
const SHORTEST_LASTING: f32 = 0.64;
const POINTER_RADIUS: f32 = 0.035;
const FASTEST: f32 = 6.0;
const APART: f64 = 97.0;
const UNMOVED: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const REPEATED_CHANCE: u64 = 0x9E37_79B9_7F4A_7C15;
const FIELD: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const FLOW: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
const SCALAR: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;

#[derive(Clone)]
struct Look {
    inks: [[f32; 3]; MOST_INKS],
    count: usize,
    ground: [f32; 3],
    ground_edge: [f32; 3],
}

#[derive(Clone, Copy)]
struct Splat {
    stroke: [f32; 4],
    drag: [f32; 4],
    pigments: [[f32; 4]; 2],
}

const NO_SPLAT: Splat = Splat {
    stroke: [0.0; 4],
    drag: [0.0, 0.0, 1.0, 0.0],
    pigments: [[0.0; 4]; 2],
};

pub(crate) fn linear(part: u8) -> f32 {
    (f32::from(part) / 255.0).powf(2.2)
}

pub fn ink_colors(
    palette: InkPalette,
    dark: bool,
) -> (&'static [[f32; 3]], Option<&'static [f32; 3]>) {
    let (inks, background): (&[f32], _) = match (palette, dark) {
        (InkPalette::Lagoon | InkPalette::Custom, _) => (&FLUID_INK_LAGOON, None),
        (InkPalette::Ember, _) => (&FLUID_INK_EMBER, None),
        (InkPalette::Orchard, _) => (&FLUID_INK_ORCHARD, None),
        (InkPalette::Dusk, _) => (&FLUID_INK_DUSK, None),
        (InkPalette::SevenToThree, false) => {
            (&FLUID_INK_SEVEN_TO_THREE_PAPER, Some(&FLUID_INK_WARM_PAPER))
        }
        (InkPalette::SevenToThree, true) => (
            &FLUID_INK_SEVEN_TO_THREE,
            Some(&FLUID_INK_SEVEN_TO_THREE_NIGHT),
        ),
        (InkPalette::Nanami, false) => (&FLUID_INK_NANAMI_PAPER, Some(&FLUID_INK_WARM_PAPER)),
        (InkPalette::Nanami, true) => (&FLUID_INK_NANAMI, Some(&FLUID_INK_NANAMI_NIGHT)),
        (InkPalette::BlackFlash, false) => {
            (&FLUID_INK_BLACK_FLASH_PAPER, Some(&FLUID_INK_WARM_PAPER))
        }
        (InkPalette::BlackFlash, true) => {
            (&FLUID_INK_BLACK_FLASH, Some(&FLUID_INK_BLACK_FLASH_NIGHT))
        }
    };
    (inks.as_chunks().0, background)
}

fn look(ink: &FluidInk, dark: bool) -> Look {
    let custom = ink.palette == InkPalette::Custom;
    let (palette, background) = ink_colors(ink.palette, dark);
    let own = ink.inks.iter().take(if custom { MOST_INKS } else { 0 });
    let mut count = own.len();
    let mut inks = [[0.0; 3]; MOST_INKS];
    for (slot, own) in inks.iter_mut().zip(own) {
        *slot = own.map(linear);
    }
    if count == 0 {
        count = palette.len();
        inks[..count].copy_from_slice(palette);
    }
    let background = match ink.background.filter(|_| custom) {
        Some(color) => Some(color.map(|part| f32::from(part) / 255.0)),
        None => background.copied(),
    };
    let (ground, edge) = match (background, dark) {
        (Some(color), false) => (color, [0.0; 3]),
        (Some(color), true) => {
            let ground = color.map(|part| -(1.0 - part.powf(2.2).min(0.999)).ln() / EXPOSURE);
            let edge =
                |part: usize| ground[part] * FLUID_INK_NIGHT_EDGE[part] / FLUID_INK_NIGHT[part];
            (ground, std::array::from_fn(edge))
        }
        (None, false) => (FLUID_INK_PAPER, [0.0; 3]),
        (None, true) => (FLUID_INK_NIGHT, FLUID_INK_NIGHT_EDGE),
    };
    Look {
        inks,
        count,
        ground,
        ground_edge: edge,
    }
}

fn shaders() -> String {
    format!(
        "const EXPOSURE = {EXPOSURE:?};
const MOST_SPLATS = {MOST_SPLATS};
const MOST_NEAR = {MOST_NEAR};
const MOST_NEAR_INKS = {};
{}",
        MOST_NEAR * MOST_INKS,
        include_str!("ink.wgsl")
    )
}

struct Palette {
    looks: Vec<Look>,
    count: usize,
    carried: bool,
    amount: f32,
}

impl Palette {
    fn pigments(&self, zone: usize, position: f32, amount: f32) -> [[f32; 4]; 2] {
        let amount = amount * self.amount;
        let mut pigments = [[0.0; 4]; 2];
        if self.carried {
            let look = &self.looks[zone.min(self.looks.len() - 1)];
            let [red, green, blue] = look.inks[position as usize % look.count];
            pigments[0] = [red, green, blue, 1.0].map(|part| part * amount);
        } else {
            let slot = position as usize % self.count;
            pigments[slot / INKS_IN_A_FIELD][slot % INKS_IN_A_FIELD] = amount;
            pigments[0][3] = amount;
        }
        pigments
    }
}

fn idle_point(index: usize, time: f64, [x, y, width, height]: [f32; 4]) -> [f32; 2] {
    let phase = index as f64 * 2.4;
    let across =
        0.5 + 0.30 * (time * 0.59 + phase).sin() + 0.13 * (time * 1.51 + phase * 2.0).sin();
    let down = 0.5 + 0.27 * (time * 0.73 + phase * 1.7).sin() + 0.13 * (time * 1.37 + phase).cos();
    [x + across as f32 * width, y + down as f32 * height]
}

fn brushes(zones: usize) -> usize {
    (zones * BRUSHES).min(MOST_BRUSHES)
}

fn idle_splat(index: usize, zones: &[[f32; 4]], palette: &Palette, time: f64, delta: f32) -> Splat {
    let zone = index % zones.len();
    let [from_x, from_y] = idle_point(index, time - f64::from(delta), zones[zone]);
    let [to_x, to_y] = idle_point(index, time, zones[zone]);
    let press = (time * 0.83 + index as f64 * 2.1).sin().max(0.0) as f32;
    let position = (time * 0.16) as f32 + index as f32;
    Splat {
        stroke: [from_x, from_y, to_x, to_y],
        drag: [
            (to_x - from_x) * 3.0 / delta,
            (to_y - from_y) * 3.0 / delta,
            0.011 + 0.013 * press,
            0.5 * press,
        ],
        pigments: palette.pigments(zone, position, 6.0 * press * delta),
    }
}

fn jets(zones: &[[f32; 4]], palette: &Palette, chance: &mut u64) -> [Splat; JETS] {
    let mut random = || random(chance);
    let zone = match zones.len() {
        1 => 0,
        zones => (random() * zones as f32) as usize % zones,
    };
    let [left, top, width, height] = zones[zone];
    let (x, y) = (
        left + (0.2 + 0.6 * random()) * width,
        top + (0.25 + 0.5 * random()) * height,
    );
    let pigments = palette.pigments(zone, random() * palette.count as f32, 0.9);
    let start = random() * TAU;
    std::array::from_fn(|jet| {
        let angle = start + jet as f32 * TAU / 3.0 + 0.7 * random() - 0.35;
        let (across, down) = (angle.cos(), angle.sin());
        let speed = 1.0 + 0.8 * random();
        Splat {
            stroke: [
                x + across * 0.02,
                y + down * 0.02,
                x + across * 0.07,
                y + down * 0.07,
            ],
            drag: [across * speed, down * speed, 0.032, 1.0],
            pigments,
        }
    })
}

fn pointer_splat([from_x, from_y, to_x, to_y]: [f32; 4], delta: f32) -> Splat {
    let speed = |along: f32| (along / delta).clamp(-FASTEST, FASTEST);
    Splat {
        stroke: [from_x, from_y, to_x, to_y],
        drag: [
            speed(to_x - from_x),
            speed(to_y - from_y),
            POINTER_RADIUS,
            1.0,
        ],
        ..NO_SPLAT
    }
}

fn step_values(
    splats: impl Iterator<Item = Splat>,
    [width, height]: [f32; 2],
    delta: f32,
    [push, kept_ink]: [f32; 2],
) -> [f32; STEP_VALUES] {
    let mut values = [0.0; STEP_VALUES];
    let mut count = 0.0;
    for (index, splat) in splats.take(MOST_SPLATS).enumerate() {
        let [pigment, more] = splat.pigments;
        for (list, entry) in [splat.stroke, splat.drag, pigment, more].iter().enumerate() {
            let at = 8 + 4 * (list * MOST_SPLATS + index);
            values[at..at + 4].copy_from_slice(entry);
        }
        count += 1.0;
    }
    values[..8].copy_from_slice(&[
        width,
        height,
        delta / width,
        delta / height,
        push * delta,
        (-0.35 * delta).exp(),
        kept_ink,
        count,
    ]);
    values
}

fn cells([width, height]: [f32; 2], rows: u32) -> (u32, u32) {
    let fitted = (LARGEST_STAGE / (width * height)).sqrt().min(1.0);
    let side = |length: f32| ((length * fitted * 12.0).round() as u32).max(4) * rows / 12;
    (side(width), side(height))
}

struct Layer {
    ink: wgpu::TextureView,
    advect: Pass,
    shrink: Pass,
}

struct Pigment {
    layers: [Layer; 2],
    spill: [Pass; 5],
    tight: wgpu::TextureView,
    wide: wgpu::TextureView,
}

struct Relax {
    sources: wgpu::BindGroup,
    target: wgpu::BindGroup,
}

struct Fields {
    rows: u32,
    moved: [f32; 4],
    flow: wgpu::TextureView,
    push: [Pass; 4],
    relax: [Relax; 2],
    tiles: [u32; 2],
    carry: [Pass; 2],
    pigments: Vec<Pigment>,
    pictures: [wgpu::BindGroup; 2],
    spill_fresh: bool,
}

struct Pool {
    plan: Plan,
    palette: Palette,
    fields: Option<Fields>,
    time: f64,
    stepped: Instant,
    chance: u64,
    pointer: Option<(usize, [f32; 2])>,
    stroke: Option<[f32; 4]>,
    drops: bool,
    clears: bool,
}

struct Shown {
    display: u32,
    slice: Slice,
    dark: bool,
    values: [f32; STAGE_VALUES],
}

struct Painter {
    device: wgpu::Device,
    queue: wgpu::Queue,
    sampler: wgpu::Sampler,
    module: wgpu::ShaderModule,
    relax: wgpu::ComputePipeline,
    relaxed: wgpu::BindGroupLayout,
    sources: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    pictured: wgpu::BindGroupLayout,
    picture_layout: wgpu::PipelineLayout,
    nothing: wgpu::TextureView,
    frame: wgpu::Buffer,
    steps: wgpu::Buffer,
}

pub struct Ink {
    painter: Painter,
    options: FluidInk,
    scheme_dark: bool,
    displays: Vec<SolarDisplay>,
    pools: Vec<Pool>,
    shown: Vec<Shown>,
    pictures: Option<[wgpu::RenderPipeline; 2]>,
    rows: Option<u32>,
    chance: u64,
}

impl Ink {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sampler: &wgpu::Sampler,
        fixed_rows: Option<u32>,
    ) -> Ink {
        Ink {
            painter: Painter::new(device, queue, sampler),
            options: FluidInk::default(),
            scheme_dark: false,
            displays: Vec::new(),
            pools: Vec::new(),
            shown: Vec::new(),
            pictures: None,
            rows: fixed_rows,
            chance: match fixed_rows {
                Some(_) => REPEATED_CHANCE,
                None => RandomState::new().build_hasher().finish() | 1,
            },
        }
    }

    pub fn show(&mut self, ink: &FluidInk, scheme_dark: bool) {
        (self.options, self.scheme_dark) = (ink.clone(), scheme_dark);
        self.arrange();
    }

    pub fn set_displays(&mut self, displays: Vec<SolarDisplay>) {
        if self.displays != displays {
            self.displays = displays;
            self.arrange();
        }
    }

    pub fn launch(&mut self, event: InkEvent) {
        for pool in &mut self.pools {
            match event {
                InkEvent::Drop => pool.drops = true,
                InkEvent::Clear => pool.clears = true,
            }
        }
    }

    pub fn follows_pointer(&self) -> bool {
        self.options.follows_pointer
    }

    pub fn formatted(&self) -> bool {
        self.pictures.is_some()
    }

    pub fn set_format(&mut self, format: wgpu::TextureFormat) {
        let pipeline = |picture| {
            let layout = &self.painter.picture_layout;
            self.painter.pipeline(layout, picture, format)
        };
        self.pictures = Some(["paper", "glow"].map(pipeline));
    }

    fn arrange(&mut self) {
        let ink = &self.options;
        let (plans, slices) = arranged(&self.displays, ink);
        let own: Vec<FluidInk> = self
            .displays
            .iter()
            .map(|display| ink.on(&display.identity))
            .collect();
        let looks: Vec<Look> = own
            .iter()
            .map(|own| look(own, own.dark(self.scheme_dark)))
            .collect();
        let count = looks.iter().map(|look| look.count).max();
        let count = count.unwrap_or(INKS_IN_A_FIELD);
        let several = self.displays.len() > 1;
        let carried = ink.crossing == InkCrossing::Carry
            && ink.flow == InkFlow::Continuous
            && !ink.same_colors
            && several;
        let before = std::mem::take(&mut self.shown);
        let mut kept: Vec<Option<Pool>> = std::mem::take(&mut self.pools)
            .into_iter()
            .map(|pool| Some(pool).filter(|pool| pool.palette.carried == carried))
            .collect();
        for (index, plan) in plans.into_iter().enumerate() {
            let palette = Palette {
                looks: plan.members.iter().map(|at| looks[*at].clone()).collect(),
                count,
                carried,
                amount: AMOUNTS.powf(ink.amount - 0.5),
            };
            let matched = plan.members.iter().find_map(|at| {
                let id = self.displays[*at].id;
                let old = before.iter().find(|shown| shown.display == id)?;
                let pool = kept.get_mut(old.slice.plan)?.take()?;
                Some((pool, moved(old.slice.crop, slices[*at].crop)))
            });
            let pool = match matched {
                Some((mut pool, moved)) => {
                    let fits = pool.plan == plan;
                    (pool.plan, pool.palette) = (plan, palette);
                    let more = pool.needs_more();
                    if let Some(fields) = &mut pool.fields
                        && (!fits || (more && fields.pigments.len() < 2))
                    {
                        fields.rows = 0;
                        fields.moved = composed(fields.moved, moved);
                    }
                    pool
                }
                None => Pool {
                    plan,
                    palette,
                    fields: None,
                    time: index as f64 * APART,
                    stepped: Instant::now(),
                    chance: self.chance.wrapping_add(index as u64 * 2),
                    pointer: None,
                    stroke: None,
                    drops: false,
                    clears: false,
                },
            };
            self.pools.push(pool);
        }
        self.shown = slices
            .into_iter()
            .enumerate()
            .map(|(index, slice)| {
                let dark = own[index].dark(self.scheme_dark);
                let blends = ink.flow == InkFlow::Continuous
                    && ink.crossing != InkCrossing::Cut
                    && ink.blend_width > 0.0;
                let near = match self.pools.get(slice.plan) {
                    Some(pool) if blends && !ink.same_colors => nearest(&pool.plan.zones, index),
                    _ => vec![(index, slice.place)],
                };
                let near = near
                    .into_iter()
                    .map(|(at, place)| (place, look(&own[at], dark)));
                Shown {
                    display: self.displays[index].id,
                    dark,
                    values: stage_values(near, &slice, ink.blend_width * WIDEST_BLEND, carried),
                    slice,
                }
            })
            .collect();
    }

    fn rows(&self, detail: SnowDetail) -> u32 {
        self.rows.unwrap_or(match (self.options.detail, detail) {
            (SnowDetail::Low, _) | (SnowDetail::Automatic, SnowDetail::Low) => ROWS[0],
            (SnowDetail::Medium, _) | (SnowDetail::Automatic, SnowDetail::Medium) => ROWS[1],
            _ => ROWS[2],
        })
    }

    pub fn draw<'e>(
        &mut self,
        encoder: &'e mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        size: (u32, u32),
        above: &Above,
        (output, still): (u32, bool),
    ) -> Option<wgpu::RenderPass<'e>> {
        let Some(index) = self.shown.iter().position(|shown| shown.display == output) else {
            return Some(clearing(encoder, view, wgpu::Color::BLACK));
        };
        let rows = self.rows(above.detail);
        let Slice { plan, crop, .. } = self.shown[index].slice;
        let pointer = above.pointer.filter(|_| self.options.follows_pointer);
        let pool = &mut self.pools[plan];
        pool.follow(
            index,
            pointer.map(|at| {
                std::array::from_fn(|axis| {
                    let part = at[axis] / above.size[axis].max(1.0);
                    (crop[axis] + part * crop[axis + 2]) * pool.plan.size[axis]
                })
            }),
        );
        let leads = pool.plan.members[0] == index;
        match &pool.fields {
            None => self.painter.warm(pool, &self.options, rows),
            Some(fields) if still && fields.moved != UNMOVED => {
                self.painter.warm(pool, &self.options, rows);
            }
            Some(fields) if fields.rows == 0 || (leads && fields.rows != rows) => {
                self.painter.fit(pool, rows);
            }
            _ => {}
        }
        let waited = pool.stepped.elapsed().as_secs_f32();
        if !still && waited >= SHORTEST_WAIT {
            let waited = waited.min(LONGEST_WAIT) * self.options.speed;
            let steps = (waited / STEP).round().clamp(1.0, MOST_STEPS as f32);
            for step in 0..steps as u64 {
                self.painter
                    .advance(pool, encoder, &self.options, step, waited / steps);
            }
            pool.stepped = Instant::now();
        }
        self.picture(encoder, view, size, index)
    }

    pub fn warm(&mut self) {
        let rows = self.rows(SnowDetail::High);
        for pool in &mut self.pools {
            match &pool.fields {
                None => self.painter.warm(pool, &self.options, rows),
                Some(fields) if fields.rows != rows => {
                    self.painter.fit(pool, rows);
                }
                _ => {}
            }
        }
    }

    pub fn advance(&mut self, delta: f32) {
        let delta = delta * self.options.speed;
        let steps = (delta / STEP).round().min(MOST_STEPS as f32);
        for pool in &mut self.pools {
            let mut encoder = self.painter.encoder();
            for step in 0..steps as u64 {
                self.painter
                    .advance(pool, &mut encoder, &self.options, step, delta / steps);
            }
            self.painter.queue.submit([encoder.finish()]);
        }
    }

    pub fn picture<'e>(
        &mut self,
        encoder: &'e mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        (width, height): (u32, u32),
        index: usize,
    ) -> Option<wgpu::RenderPass<'e>> {
        let shown = self.shown.get(index)?;
        let fields = self.pools[shown.slice.plan].fields.as_mut()?;
        let pictures = self.pictures.as_ref()?;
        let mut values = shown.values;
        values[..2].copy_from_slice(&[width as f32, height as f32]);
        self.painter.queue.write_buffer(
            &self.painter.frame,
            0,
            values.map(f32::to_ne_bytes).as_flattened(),
        );
        if shown.dark && !fields.spill_fresh {
            for pigment in &fields.pigments {
                for pass in [&pigment.layers[0].shrink]
                    .into_iter()
                    .chain(&pigment.spill)
                {
                    refill(encoder, pass);
                }
            }
            fields.spill_fresh = true;
        }
        Some(encode(
            encoder,
            view,
            &pictures[usize::from(shown.dark)],
            &fields.pictures[0],
        ))
    }
}

fn moved(old: [f32; 4], new: [f32; 4]) -> [f32; 4] {
    let [across, down] = [old[2] / new[2], old[3] / new[3]];
    [
        old[0] - new[0] * across,
        old[1] - new[1] * down,
        across,
        down,
    ]
}

fn composed(first: [f32; 4], then: [f32; 4]) -> [f32; 4] {
    [
        first[0] + then[0] * first[2],
        first[1] + then[1] * first[3],
        first[2] * then[2],
        first[3] * then[3],
    ]
}

fn nearest(zones: &[[f32; 4]], own: usize) -> Vec<(usize, [f32; 4])> {
    let [x, y, width, height] = zones[own];
    let away = |[left, top, across, down]: [f32; 4]| {
        let aside = (left - x - width).max(x - left - across).max(0.0);
        let over = (top - y - height).max(y - top - down).max(0.0);
        aside.hypot(over)
    };
    let mut near: Vec<_> = zones.iter().copied().enumerate().collect();
    near.sort_by(|(a, one), (b, other)| {
        let keys = [(*a, one), (*b, other)].map(|(at, zone)| (at != own, away(*zone)));
        keys[0]
            .0
            .cmp(&keys[1].0)
            .then(keys[0].1.total_cmp(&keys[1].1))
    });
    near.truncate(MOST_NEAR);
    near
}

fn stage_values(
    near: impl ExactSizeIterator<Item = ([f32; 4], Look)>,
    slice: &Slice,
    blend_width: f32,
    carried: bool,
) -> [f32; STAGE_VALUES] {
    let mut values = [0.0; STAGE_VALUES];
    values[2..4].copy_from_slice(&[near.len() as f32, blend_width]);
    for (at, area) in [slice.place, slice.whole, slice.crop].iter().enumerate() {
        values[4 + 4 * at..8 + 4 * at].copy_from_slice(area);
    }
    let mut put = |list: usize, at: usize, entry: &[f32]| {
        let at = 16 + 4 * (list * MOST_NEAR + at);
        values[at..at + entry.len()].copy_from_slice(entry);
    };
    for (index, (place, look)) in near.enumerate() {
        put(0, index, &place);
        put(1, index, &look.ground);
        put(2, index, &look.ground_edge);
        for slot in 0..MOST_INKS {
            let ink = match carried {
                true => std::array::from_fn(|part| f32::from(u8::from(part == slot))),
                false => look.inks[slot % look.count],
            };
            put(3, index * MOST_INKS + slot, &ink);
        }
    }
    values
}

impl Pool {
    fn follow(&mut self, display: usize, pointer: Option<[f32; 2]>) {
        let last = self.pointer.filter(|(on, _)| *on == display);
        match (last, pointer) {
            (Some((_, [from_x, from_y])), Some([x, y])) if [from_x, from_y] != [x, y] => {
                let [from_x, from_y] = match self.stroke {
                    Some([from_x, from_y, ..]) => [from_x, from_y],
                    None => [from_x, from_y],
                };
                self.stroke = Some([from_x, from_y, x, y]);
                self.pointer = Some((display, [x, y]));
            }
            (None, Some(at)) => (self.pointer, self.stroke) = (Some((display, at)), None),
            (Some(_), None) => (self.pointer, self.stroke) = (None, None),
            _ => {}
        }
    }
}

impl Painter {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, sampler: &wgpu::Sampler) -> Painter {
        let sources = sources_layout(device, 3);
        let pictured = sources_layout(device, 6);
        let relaxed = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::WriteOnly,
                    format: FIELD,
                    view_dimension: wgpu::TextureViewDimension::D2,
                },
                count: None,
            }],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(shaders().into()),
        });
        let layout = |groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        let buffer = |size: usize, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: size as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Painter {
            device: device.clone(),
            queue: queue.clone(),
            sampler: sampler.clone(),
            relax: device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: None,
                layout: Some(&layout(&[Some(&sources), Some(&relaxed)])),
                module: &module,
                entry_point: Some("relax"),
                compilation_options: Default::default(),
                cache: None,
            }),
            relaxed,
            module,
            layout: layout(&[Some(&sources)]),
            sources,
            picture_layout: layout(&[Some(&pictured)]),
            pictured,
            nothing: field(device, (1, 1), 1, FIELD, wgpu::TextureUsages::COPY_DST)
                .create_view(&Default::default()),
            frame: buffer(
                size_of::<[f32; STAGE_VALUES + STEP_VALUES]>(),
                wgpu::BufferUsages::UNIFORM,
            ),
            steps: buffer(
                size_of::<[[f32; STEP_VALUES]; MOST_STEPS]>(),
                wgpu::BufferUsages::COPY_SRC,
            ),
        }
    }

    fn encoder(&self) -> wgpu::CommandEncoder {
        self.device.create_command_encoder(&Default::default())
    }

    fn pipeline(
        &self,
        layout: &wgpu::PipelineLayout,
        fragment: &str,
        format: wgpu::TextureFormat,
    ) -> wgpu::RenderPipeline {
        render_pipeline(
            &self.device,
            &self.module,
            Some(layout),
            fragment,
            &[format],
        )
    }

    fn bound(
        &self,
        layout: &wgpu::BindGroupLayout,
        fields: &[&wgpu::TextureView],
    ) -> wgpu::BindGroup {
        bind_sources(&self.device, layout, &self.frame, &self.sampler, fields)
    }

    fn pass(
        &self,
        fragment: &str,
        fields: [&wgpu::TextureView; 3],
        to: &wgpu::TextureView,
    ) -> Pass {
        Pass {
            pipeline: self.pipeline(&self.layout, fragment, to.texture().format()),
            sources: self.bound(&self.sources, &fields),
            target: to.clone(),
        }
    }

    fn drawn(&self, size: (u32, u32), format: wgpu::TextureFormat) -> wgpu::TextureView {
        let written = wgpu::TextureUsages::RENDER_ATTACHMENT;
        field(&self.device, size, 1, format, written).create_view(&Default::default())
    }

    fn pigment(
        &self,
        advect: &str,
        flow: &wgpu::TextureView,
        (columns, rows): (u32, u32),
    ) -> Pigment {
        let coarser = (columns / PIGMENT_CELLS, rows / PIGMENT_CELLS);
        let fine = (columns * PIGMENT_CELLS, rows * PIGMENT_CELLS);
        let [small, scratch, tight] = std::array::from_fn(|_| self.drawn((columns, rows), FIELD));
        let [tiny, tiny_scratch, wide] = std::array::from_fn(|_| self.drawn(coarser, FIELD));
        let [ink, back_ink] = std::array::from_fn(|_| self.drawn(fine, FIELD));
        Pigment {
            layers: [(&ink, &back_ink), (&back_ink, &ink)].map(|(ink, old)| Layer {
                ink: ink.clone(),
                advect: self.pass(advect, [flow, old, old], ink),
                shrink: self.pass("shrink", [ink; 3], &small),
            }),
            spill: [
                self.pass("tight_across", [&small; 3], &scratch),
                self.pass("tight_down", [&scratch; 3], &tight),
                self.pass("shrink", [&tight; 3], &tiny),
                self.pass("wide_across", [&tiny; 3], &tiny_scratch),
                self.pass("wide_down", [&tiny_scratch; 3], &wide),
            ],
            tight,
            wide,
        }
    }

    fn fields(&self, plan: &Plan, more: bool, rows: u32) -> Fields {
        let coarse = cells(plan.size, rows);
        let [flow, back_flow] = std::array::from_fn(|_| self.drawn(coarse, FLOW));
        let [curl, divergence] = std::array::from_fn(|_| self.drawn(coarse, SCALAR));
        let [pressure, back_pressure] = std::array::from_fn(|_| {
            let written = wgpu::TextureUsages::STORAGE_BINDING;
            field(&self.device, coarse, 1, FIELD, written).create_view(&Default::default())
        });
        let relax = |pressure, target| Relax {
            sources: self.bound(&self.sources, &[pressure, &divergence, &divergence]),
            target: self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.relaxed,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(target),
                }],
            }),
        };
        let advects: &[&str] = match more {
            true => &["advect_ink", "advect_more"],
            false => &["advect_ink"],
        };
        let pigments: Vec<_> = advects
            .iter()
            .map(|advect| self.pigment(advect, &flow, coarse))
            .collect();
        let pictures = [0, 1].map(|layer: usize| {
            let views = |pigment: Option<&Pigment>| match pigment {
                Some(pigment) => [
                    pigment.layers[layer].ink.clone(),
                    pigment.tight.clone(),
                    pigment.wide.clone(),
                ],
                None => std::array::from_fn(|_| self.nothing.clone()),
            };
            let [first, more] = [pigments.first(), pigments.get(1)].map(views);
            let fields: Vec<_> = first.iter().chain(&more).collect();
            self.bound(&self.pictured, &fields)
        });
        Fields {
            rows,
            moved: UNMOVED,
            push: [
                self.pass("splat_flow", [&flow; 3], &back_flow),
                self.pass("find_curl", [&back_flow; 3], &curl),
                self.pass("confine", [&back_flow, &curl, &curl], &flow),
                self.pass("find_divergence", [&flow; 3], &divergence),
            ],
            relax: [
                relax(&pressure, &back_pressure),
                relax(&back_pressure, &pressure),
            ],
            tiles: [coarse.0.div_ceil(8), coarse.1.div_ceil(8)],
            carry: [
                self.pass("project", [&flow, &pressure, &pressure], &back_flow),
                self.pass("advect_flow", [&back_flow; 3], &flow),
            ],
            flow,
            pigments,
            pictures,
            spill_fresh: false,
        }
    }

    fn fit(&self, pool: &mut Pool, rows: u32) {
        let before = pool.fields.take();
        let had_more = before.as_ref().is_some_and(|old| old.pigments.len() > 1);
        let more = had_more || pool.needs_more();
        let fields = self.fields(&pool.plan, more, rows);
        if let Some(before) = before {
            let mut stage = [0.0; STAGE_VALUES];
            stage[CROP_AT..CROP_AT + 4].copy_from_slice(&before.moved);
            let stage = stage.map(f32::to_ne_bytes);
            self.queue
                .write_buffer(&self.frame, 0, stage.as_flattened());
            let mut encoder = self.encoder();
            let flows = [(&before.flow, &fields.flow)];
            let inks = before.pigments.iter().zip(&fields.pigments);
            let inks = inks.map(|(old, new)| (&old.layers[0].ink, &new.layers[0].ink));
            for (old, new) in flows.into_iter().chain(inks) {
                let size = new.texture().size();
                let alike = self.drawn((size.width, size.height), new.texture().format());
                refill(
                    &mut encoder,
                    &self.pass("renew", [old, &alike, &alike], new),
                );
            }
            self.queue.submit([encoder.finish()]);
        }
        pool.fields = Some(fields);
    }

    fn warm(&self, pool: &mut Pool, options: &FluidInk, rows: u32) {
        self.fit(pool, rows);
        let drops = WARM_DROPS / pool.plan.zones.len().min(MOST_BRUSHES);
        for step in 0..WARM_STEPS {
            let mut encoder = self.encoder();
            pool.drops = step % drops == FIRST_DROP % drops;
            self.advance(pool, &mut encoder, options, 0, WARM_STEP);
            self.queue.submit([encoder.finish()]);
            if step % WARM_STEPS_IN_FLIGHT == 0 {
                let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
            }
        }
        pool.stepped = Instant::now();
    }

    fn advance(
        &self,
        pool: &mut Pool,
        encoder: &mut wgpu::CommandEncoder,
        options: &FluidInk,
        step: u64,
        delta: f32,
    ) {
        let Some(fields) = &mut pool.fields else {
            return;
        };
        pool.time += f64::from(delta);
        let (zones, palette, time) = (&pool.plan.zones, &pool.palette, pool.time);
        let jets = match std::mem::take(&mut pool.drops) {
            true => jets(zones, palette, &mut pool.chance),
            false => [NO_SPLAT; JETS],
        };
        let idle =
            (0..brushes(zones.len())).map(|index| idle_splat(index, zones, palette, time, delta));
        let stroke = pool
            .stroke
            .take()
            .map(|stroke| pointer_splat(stroke, delta));
        let lasting = SHORTEST_LASTING * LONGEST_LASTING.powf(options.lasting);
        let kept_ink = match std::mem::take(&mut pool.clears) {
            true => 0.0,
            false => (-lasting * delta).exp(),
        };
        let values = step_values(
            jets.into_iter().chain(stroke).chain(idle),
            pool.plan.size,
            delta,
            [options.swirl * 24.0, kept_ink],
        );
        let size = size_of_val(&values) as u64;
        self.queue.write_buffer(
            &self.steps,
            step * size,
            values.map(f32::to_ne_bytes).as_flattened(),
        );
        let after_stage = size_of::<[f32; STAGE_VALUES]>() as u64;
        encoder.copy_buffer_to_buffer(&self.steps, step * size, &self.frame, after_stage, size);
        fields.pictures.swap(0, 1);
        for pigment in &mut fields.pigments {
            pigment.layers.swap(0, 1);
        }
        for pass in &fields.push {
            refill(encoder, pass);
        }
        let mut relaxing = encoder.begin_compute_pass(&Default::default());
        relaxing.set_pipeline(&self.relax);
        for relax in fields.relax.iter().cycle().take(PRESSURE_PASSES) {
            relaxing.set_bind_group(0, &relax.sources, &[]);
            relaxing.set_bind_group(1, &relax.target, &[]);
            relaxing.dispatch_workgroups(fields.tiles[0], fields.tiles[1], 1);
        }
        drop(relaxing);
        let inks = fields
            .pigments
            .iter()
            .map(|pigment| &pigment.layers[0].advect);
        for pass in fields.carry.iter().chain(inks) {
            refill(encoder, pass);
        }
        fields.spill_fresh = false;
    }
}

impl Pool {
    fn needs_more(&self) -> bool {
        self.palette.count > INKS_IN_A_FIELD && !self.palette.carried
    }
}

#[cfg(test)]
mod tests {
    use wgpu::naga::valid::{Capabilities, ValidationFlags, Validator};
    use wgpu::naga::{TypeInner, front::wgsl};

    use super::*;

    #[test]
    fn the_shaders_compile_and_their_frame_is_as_large_as_the_values_written() {
        let module = wgsl::parse_str(&shaders()).unwrap();
        Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap();
        let frame = module
            .types
            .iter()
            .find(|(_, kind)| kind.name.as_deref() == Some("Frame"))
            .map(|(_, kind)| &kind.inner);
        let Some(TypeInner::Struct { span, .. }) = frame else {
            panic!("the shaders have no Frame");
        };
        assert_eq!(
            *span as usize,
            size_of::<[f32; STAGE_VALUES + STEP_VALUES]>()
        );
    }

    #[test]
    fn a_custom_palette_gives_its_inks_and_ground_and_an_empty_one_shows_lagoon() {
        let custom = FluidInk {
            palette: InkPalette::Custom,
            inks: vec![[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]],
            background: Some([51, 102, 153]),
            ..FluidInk::default()
        };
        let on_paper = look(&custom, false);
        assert_eq!(on_paper.count, 4);
        assert_eq!(on_paper.ground, [0.2, 0.4, 0.6]);
        let glowing = look(&custom, true);
        for (ground, picked) in glowing.ground.iter().zip([0.2, 0.4, 0.6]) {
            let shown = (1.0 - (-ground * EXPOSURE).exp()).powf(1.0 / 2.2);
            assert!((shown - picked).abs() < 1e-4);
        }
        let empty = FluidInk {
            inks: Vec::new(),
            background: None,
            ..custom
        };
        let lagoon = look(&empty, false);
        assert_eq!(lagoon.count, 3);
        assert_eq!(lagoon.inks[2][..], FLUID_INK_LAGOON[6..]);
        assert_eq!(lagoon.ground, FLUID_INK_PAPER);
    }

    #[test]
    fn a_palette_with_its_own_background_has_other_inks_on_paper_than_in_its_night() {
        for palette in [
            InkPalette::SevenToThree,
            InkPalette::Nanami,
            InkPalette::BlackFlash,
        ] {
            let ink = FluidInk {
                palette,
                ..FluidInk::default()
            };
            let [paper, night] = [false, true].map(|dark| look(&ink, dark));
            assert_eq!((paper.count, night.count), (MOST_INKS, MOST_INKS));
            assert_ne!(paper.inks, night.inks);
            assert_eq!(paper.ground, FLUID_INK_WARM_PAPER);
            assert!((0..3).all(|part| night.ground[part] > night.ground_edge[part]));
        }
    }

    fn palette(carried: bool, count: usize) -> Palette {
        let lagoon = FluidInk {
            palette: InkPalette::Lagoon,
            ..FluidInk::default()
        };
        let mut own = look(&lagoon, false);
        own.count = count;
        Palette {
            looks: vec![own],
            count,
            carried,
            amount: 1.0,
        }
    }

    #[test]
    fn a_fourth_ink_goes_to_the_second_field_and_an_ink_that_carries_its_color_keeps_it() {
        let slots = palette(false, 4).pigments(0, 7.0, 2.0);
        assert_eq!(slots, [[0.0, 0.0, 0.0, 2.0], [2.0, 0.0, 0.0, 0.0]]);
        let [carried, more] = palette(true, 3).pigments(0, 5.0, 1.0);
        assert_eq!(carried[..3], FLUID_INK_LAGOON[6..]);
        assert_eq!((carried[3], more), (1.0, [0.0; 4]));
    }

    #[test]
    fn idle_brushes_stay_on_their_display() {
        for step in 0..2000 {
            for index in 0..MOST_BRUSHES {
                let [x, y] = idle_point(index, f64::from(step) / 10.0, [2.0, 0.5, 1.6, 1.0]);
                assert!((2.0..=3.6).contains(&x) && (0.5..=1.5).contains(&y));
            }
        }
    }

    #[test]
    fn idle_brushes_still_move_after_a_month_on_screen() {
        let month = 30.0 * 24.0 * 3600.0;
        let at = |time| idle_point(0, time, [0.0, 0.0, 1.0, 1.0]);
        assert_ne!(at(month), at(month - f64::from(STEP)));
    }

    #[test]
    fn every_mark_of_a_step_lands_in_its_place_of_the_frame_and_an_empty_one_leaves_no_trace() {
        let zones = [[0.0, 0.0, 1.6, 1.0]];
        let brush = |index| idle_splat(index, &zones, &palette(false, 3), 3.0, 0.02);
        let splats = [NO_SPLAT; JETS].into_iter().chain((0..BRUSHES).map(brush));
        let values = step_values(splats, [1.6, 1.0], 0.02, [12.0, 0.5]);
        assert_eq!(values[..5], [1.6, 1.0, 0.02 / 1.6, 0.02, 12.0 * 0.02]);
        assert_eq!(values[6..8], [0.5, (JETS + BRUSHES) as f32]);
        let list = |list: usize, index: usize| {
            let at = 8 + 4 * (list * MOST_SPLATS + index);
            [values[at], values[at + 1], values[at + 2], values[at + 3]]
        };
        for index in 0..JETS {
            assert_eq!(list(1, index)[2..], [1.0, 0.0]);
            assert_eq!(list(2, index), [0.0; 4]);
        }
        for index in 0..BRUSHES {
            assert_eq!(list(0, JETS + index), brush(index).stroke);
            assert_eq!(list(1, JETS + index), brush(index).drag);
            assert_eq!(list(2, JETS + index), brush(index).pigments[0]);
        }
    }

    #[test]
    fn the_cells_stay_square_and_a_wide_desk_costs_no_more_than_the_widest_display() {
        let most = cells([LARGEST_STAGE, 1.0], ROWS[2]);
        assert_eq!(most, (640, 192));
        let (columns, rows) = cells([16.0 / 3.0, 1.0], ROWS[2]);
        assert!(columns * rows <= most.0 * most.1 * 21 / 20);
        assert!((columns as f32 / rows as f32 * 3.0 / 16.0 - 1.0).abs() < 0.1);
    }

    #[test]
    fn the_ink_of_a_display_stays_in_its_place_when_others_come_and_go() {
        let alone = [0.0, 0.0, 1.0, 1.0];
        let (beside, among) = ([0.25, 0.0, 0.75, 1.0], [0.2, 0.0, 0.5, 0.5]);
        let steps = composed(moved(alone, beside), moved(beside, among));
        let old = |uv: f32, axis: usize| steps[axis] + uv * steps[axis + 2];
        assert!((old(0.2, 0) - 0.0).abs() < 1e-6 && (old(0.7, 0) - 1.0).abs() < 1e-6);
        assert!((old(0.0, 1) - 0.0).abs() < 1e-6 && (old(0.5, 1) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_nearest_displays_come_first_and_the_own_one_before_them() {
        let zones = [
            [0.0, 0.0, 1.0, 1.0],
            [1.0, 0.0, 1.0, 1.0],
            [2.5, 0.0, 1.0, 1.0],
        ];
        let near: Vec<_> = nearest(&zones, 2).into_iter().map(|(at, _)| at).collect();
        assert_eq!(near, [2, 1, 0]);
    }
}
