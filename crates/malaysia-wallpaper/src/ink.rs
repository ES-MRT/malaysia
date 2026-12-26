use std::f32::consts::TAU;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::time::Instant;

use malaysia_config::{FluidInk, InkPalette, MOST_INKS};
use malaysia_design::{
    FLUID_INK_DUSK, FLUID_INK_EMBER, FLUID_INK_LAGOON, FLUID_INK_NIGHT, FLUID_INK_NIGHT_EDGE,
    FLUID_INK_ORCHARD, FLUID_INK_PAPER,
};

use crate::gpu::{encode, render_pipeline};

pub const THUMBNAIL_ROWS: u32 = 48;
const ROWS: u32 = 192;
const PIGMENT_CELLS: u32 = 5;
const PRESSURE_PASSES: usize = 24;
const JETS: usize = 3;
const BRUSHES: usize = 4;
const MOST_SPLATS: usize = JETS + BRUSHES;
const STAGE_VALUES: usize = 10;
const STEP_VALUES: usize = 6 + 12 * MOST_SPLATS;
const WARM_STEPS: usize = 260;
const WARM_STEP: f32 = 1.0 / 45.0;
const WARM_STEPS_IN_FLIGHT: usize = 2;
const STEP: f32 = 1.0 / 60.0;
const MOST_STEPS: usize = 3;
const LONGEST_WAIT: f32 = STEP * MOST_STEPS as f32;
const SHORTEST_WAIT: f32 = 1.0 / 90.0;
const EXPOSURE: f32 = 1.35;
const REPEATED_CHANCE: u64 = 0x9E37_79B9_7F4A_7C15;
const FIELD: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const FLOW: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
const SCALAR: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;

struct Look {
    inks: [[f32; 3]; MOST_INKS],
    count: usize,
    grounds: [f32; 8],
}

#[derive(Clone, Copy)]
struct Splat {
    stroke: [f32; 4],
    drag: [f32; 4],
    pigment: [f32; 4],
}

const NO_SPLAT: Splat = Splat {
    stroke: [0.0; 4],
    drag: [0.0, 0.0, 1.0, 0.0],
    pigment: [0.0; 4],
};

fn linear(part: u8) -> f32 {
    (f32::from(part) / 255.0).powf(2.2)
}

fn look(ink: &FluidInk, dark: bool) -> Look {
    let custom = ink.palette == InkPalette::Custom;
    let palette = match ink.palette {
        InkPalette::Lagoon | InkPalette::Custom => FLUID_INK_LAGOON,
        InkPalette::Ember => FLUID_INK_EMBER,
        InkPalette::Orchard => FLUID_INK_ORCHARD,
        InkPalette::Dusk => FLUID_INK_DUSK,
    };
    let own = ink.inks.iter().take(if custom { MOST_INKS } else { 0 });
    let count = own.len();
    let mut inks = [[0.0; 3]; MOST_INKS];
    for (slot, own) in inks.iter_mut().zip(own) {
        *slot = own.map(linear);
    }
    if count == 0 {
        inks[..3].copy_from_slice(palette.as_chunks().0);
    }
    let (ground, edge) = match (ink.background.filter(|_| custom), dark) {
        (Some(color), false) => (color.map(|part| f32::from(part) / 255.0), [0.0; 3]),
        (Some(color), true) => {
            let ground = color.map(|part| -(1.0 - linear(part).min(0.999)).ln() / EXPOSURE);
            let edge =
                |part: usize| ground[part] * FLUID_INK_NIGHT_EDGE[part] / FLUID_INK_NIGHT[part];
            (ground, std::array::from_fn(edge))
        }
        (None, false) => (FLUID_INK_PAPER, [0.0; 3]),
        (None, true) => (FLUID_INK_NIGHT, FLUID_INK_NIGHT_EDGE),
    };
    let [red, green, blue] = ground;
    let [edge_red, edge_green, edge_blue] = edge;
    Look {
        inks,
        count: if count == 0 { 3 } else { count },
        grounds: [red, green, blue, 0.0, edge_red, edge_green, edge_blue, 0.0],
    }
}

fn shaders() -> String {
    format!(
        "const EXPOSURE = {EXPOSURE:?};\n{}",
        include_str!("ink.wgsl")
    )
}

fn random(chance: &mut u64) -> f32 {
    *chance ^= *chance << 13;
    *chance ^= *chance >> 7;
    *chance ^= *chance << 17;
    (*chance >> 40) as f32 / (1 << 24) as f32
}

fn pigment(look: &Look, position: f32, amount: f32) -> [f32; 4] {
    let [red, green, blue] = look.inks[position as usize % look.count];
    [red, green, blue, 1.0].map(|part| part * amount)
}

fn idle_point(index: usize, time: f32, aspect: f32) -> [f32; 2] {
    let phase = index as f32 * 2.4;
    [
        (0.5 + 0.30 * (time * 0.59 + phase).sin() + 0.13 * (time * 1.51 + phase * 2.0).sin())
            * aspect,
        0.5 + 0.27 * (time * 0.73 + phase * 1.7).sin() + 0.13 * (time * 1.37 + phase).cos(),
    ]
}

fn idle_splats(look: &Look, time: f32, delta: f32, aspect: f32) -> [Splat; BRUSHES] {
    std::array::from_fn(|index| {
        let [from_x, from_y] = idle_point(index, time - delta, aspect);
        let [to_x, to_y] = idle_point(index, time, aspect);
        let press = (time * 0.83 + index as f32 * 2.1).sin().max(0.0);
        Splat {
            stroke: [from_x, from_y, to_x, to_y],
            drag: [
                (to_x - from_x) * 3.0 / delta,
                (to_y - from_y) * 3.0 / delta,
                0.011 + 0.013 * press,
                0.5 * press,
            ],
            pigment: pigment(look, time * 0.16 + index as f32, 6.0 * press * delta),
        }
    })
}

fn jets(look: &Look, aspect: f32, chance: &mut u64) -> [Splat; JETS] {
    let mut random = || random(chance);
    let (x, y) = ((0.2 + 0.6 * random()) * aspect, 0.25 + 0.5 * random());
    let pigment = pigment(look, random() * look.count as f32, 0.9);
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
            pigment,
        }
    })
}

fn step_values<'a>(
    splats: impl Iterator<Item = &'a Splat>,
    aspect: f32,
    swirl: f32,
    delta: f32,
) -> [f32; STEP_VALUES] {
    let mut values = [0.0; STEP_VALUES];
    values[..6].copy_from_slice(&[
        delta / aspect,
        delta,
        aspect,
        swirl * 24.0 * delta,
        (-0.35 * delta).exp(),
        (-0.16 * delta).exp(),
    ]);
    for (index, splat) in splats.enumerate() {
        for (list, entry) in [splat.stroke, splat.drag, splat.pigment].iter().enumerate() {
            let at = 6 + 4 * (list * MOST_SPLATS + index);
            values[at..at + 4].copy_from_slice(entry);
        }
    }
    values
}

#[derive(Clone)]
struct Pass {
    pipeline: wgpu::RenderPipeline,
    sources: wgpu::BindGroup,
    target: wgpu::TextureView,
}

struct Inked {
    advect: Pass,
    shrink: Pass,
    pictures: [wgpu::BindGroup; 2],
}

struct Relax {
    sources: wgpu::BindGroup,
    target: wgpu::BindGroup,
}

struct Fields {
    aspect: f32,
    push: [Pass; 4],
    relax: [Relax; 2],
    tiles: [u32; 2],
    carry: [Pass; 2],
    inked: [Inked; 2],
    spill: [Pass; 5],
    spill_fresh: bool,
}

fn refill(encoder: &mut wgpu::CommandEncoder, pass: &Pass) {
    let mut drawn = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &pass.target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    drawn.set_pipeline(&pass.pipeline);
    drawn.set_bind_group(0, &pass.sources, &[]);
    drawn.draw(0..3, 0..1);
}

pub struct Ink {
    look: Look,
    swirl: f32,
    dark: bool,
    device: wgpu::Device,
    queue: wgpu::Queue,
    sampler: wgpu::Sampler,
    module: wgpu::ShaderModule,
    relax: wgpu::ComputePipeline,
    relaxed: wgpu::BindGroupLayout,
    sources: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    frame: wgpu::Buffer,
    steps: wgpu::Buffer,
    pictures: Option<[wgpu::RenderPipeline; 2]>,
    fields: Option<Fields>,
    time: f32,
    stepped: Instant,
    chance: u64,
}

impl Ink {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sampler: &wgpu::Sampler,
        repeated: bool,
    ) -> Ink {
        let visibility = wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE;
        let field = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sources = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                field(2),
                field(3),
                field(4),
            ],
        });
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
        Ink {
            look: look(&FluidInk::default(), false),
            swirl: 0.0,
            dark: false,
            device: device.clone(),
            queue: queue.clone(),
            sampler: sampler.clone(),
            relax: device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: None,
                layout: Some(
                    &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: None,
                        bind_group_layouts: &[Some(&sources), Some(&relaxed)],
                        immediate_size: 0,
                    }),
                ),
                module: &module,
                entry_point: Some("relax"),
                compilation_options: Default::default(),
                cache: None,
            }),
            relaxed,
            module,
            layout: device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&sources)],
                immediate_size: 0,
            }),
            sources,
            frame: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: size_of::<[f32; STAGE_VALUES + STEP_VALUES]>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            steps: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: size_of::<[[f32; STEP_VALUES]; MOST_STEPS]>() as u64,
                usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            pictures: None,
            fields: None,
            time: 0.0,
            stepped: Instant::now(),
            chance: match repeated {
                true => REPEATED_CHANCE,
                false => RandomState::new().build_hasher().finish() | 1,
            },
        }
    }

    pub fn show(&mut self, ink: &FluidInk, dark: bool) {
        (self.look, self.swirl, self.dark) = (look(ink, dark), ink.swirl, dark);
    }

    pub fn formatted(&self) -> bool {
        self.pictures.is_some()
    }

    pub fn set_format(&mut self, format: wgpu::TextureFormat) {
        self.pictures = Some(["paper", "glow"].map(|picture| self.pipeline(picture, format)));
    }

    fn pipeline(&self, fragment: &str, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
        render_pipeline(
            &self.device,
            &self.module,
            Some(&self.layout),
            fragment,
            format,
        )
    }

    fn bound(&self, fields: [&wgpu::TextureView; 3]) -> wgpu::BindGroup {
        let [first, second, third] = fields.map(wgpu::BindingResource::TextureView);
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.sources,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.frame.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: first,
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: second,
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: third,
                },
            ],
        })
    }

    pub fn fit(&mut self, aspect: f32, rows: u32) {
        let columns = ((aspect * 12.0).round() as u32).clamp(4, 40);
        let coarse = (columns * rows / 12, rows);
        let fine = (coarse.0 * PIGMENT_CELLS, rows * PIGMENT_CELLS);
        let field = |(width, height): (u32, u32), format, written| {
            self.device
                .create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: written | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let coarser = (coarse.0 / PIGMENT_CELLS, rows / PIGMENT_CELLS);
        let drawn = |size, format| field(size, format, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let [flow, back_flow] = std::array::from_fn(|_| drawn(coarse, FLOW));
        let [curl, divergence] = std::array::from_fn(|_| drawn(coarse, SCALAR));
        let [pressure, back_pressure] =
            std::array::from_fn(|_| field(coarse, FIELD, wgpu::TextureUsages::STORAGE_BINDING));
        let [small, scratch, tight] = std::array::from_fn(|_| drawn(coarse, FIELD));
        let [tiny, tiny_scratch, wide] = std::array::from_fn(|_| drawn(coarser, FIELD));
        let [pigment, back_pigment] = std::array::from_fn(|_| drawn(fine, FIELD));
        let pass = |fragment: &str, fields, target: &wgpu::TextureView| Pass {
            pipeline: self.pipeline(fragment, target.texture().format()),
            sources: self.bound(fields),
            target: target.clone(),
        };
        let relax = |pressure, target| Relax {
            sources: self.bound([pressure, &divergence, &divergence]),
            target: self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.relaxed,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(target),
                }],
            }),
        };
        self.fields = Some(Fields {
            aspect: columns as f32 / 12.0,
            push: [
                pass("splat_flow", [&flow; 3], &back_flow),
                pass("find_curl", [&back_flow; 3], &curl),
                pass("confine", [&back_flow, &curl, &curl], &flow),
                pass("find_divergence", [&flow; 3], &divergence),
            ],
            relax: [
                relax(&pressure, &back_pressure),
                relax(&back_pressure, &pressure),
            ],
            tiles: [coarse.0.div_ceil(8), coarse.1.div_ceil(8)],
            carry: [
                pass("project", [&flow, &pressure, &pressure], &back_flow),
                pass("advect_flow", [&back_flow; 3], &flow),
            ],
            inked: [(&pigment, &back_pigment), (&back_pigment, &pigment)].map(|(ink, old)| Inked {
                advect: pass("advect_ink", [&flow, old, old], ink),
                shrink: pass("shrink", [ink; 3], &small),
                pictures: [self.bound([ink; 3]), self.bound([ink, &tight, &wide])],
            }),
            spill: [
                pass("tight_across", [&small; 3], &scratch),
                pass("tight_down", [&scratch; 3], &tight),
                pass("shrink", [&tight; 3], &tiny),
                pass("wide_across", [&tiny; 3], &tiny_scratch),
                pass("wide_down", [&tiny_scratch; 3], &wide),
            ],
            spill_fresh: false,
        });
        for step in 0..WARM_STEPS {
            let mut encoder = self.device.create_command_encoder(&Default::default());
            self.advance(&mut encoder, 0, WARM_STEP, step % 80 == 20);
            self.queue.submit([encoder.finish()]);
            if step % WARM_STEPS_IN_FLIGHT == 0 {
                let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
            }
        }
        self.stepped = Instant::now();
    }

    fn advance(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        step: u64,
        delta: f32,
        drops_ink: bool,
    ) {
        let Some(fields) = &mut self.fields else {
            return;
        };
        self.time += delta;
        let jets = match drops_ink {
            true => jets(&self.look, fields.aspect, &mut self.chance),
            false => [NO_SPLAT; JETS],
        };
        let brushes = idle_splats(&self.look, self.time, delta, fields.aspect);
        let values = step_values(
            jets.iter().chain(&brushes),
            fields.aspect,
            self.swirl,
            delta,
        );
        let size = size_of_val(&values) as u64;
        let values = values.map(f32::to_ne_bytes);
        self.queue
            .write_buffer(&self.steps, step * size, values.as_flattened());
        let after_stage = size_of::<[f32; STAGE_VALUES]>() as u64;
        encoder.copy_buffer_to_buffer(&self.steps, step * size, &self.frame, after_stage, size);
        fields.inked.swap(0, 1);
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
        for pass in fields.carry.iter().chain([&fields.inked[0].advect]) {
            refill(encoder, pass);
        }
        fields.spill_fresh = false;
    }

    pub fn draw<'e>(
        &mut self,
        encoder: &'e mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        size: (u32, u32),
        still: bool,
    ) -> Option<wgpu::RenderPass<'e>> {
        let waited = self.stepped.elapsed().as_secs_f32();
        if self.fields.is_none() {
            self.fit(size.0 as f32 / size.1 as f32, ROWS);
        } else if !still && waited >= SHORTEST_WAIT {
            let waited = waited.min(LONGEST_WAIT);
            let steps = (waited / STEP).round();
            for step in 0..steps as u64 {
                self.advance(encoder, step, waited / steps, false);
            }
            self.stepped = Instant::now();
        }
        self.picture(encoder, view, size)
    }

    pub fn picture<'e>(
        &mut self,
        encoder: &'e mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        (width, height): (u32, u32),
    ) -> Option<wgpu::RenderPass<'e>> {
        let (Some(fields), Some(pictures)) = (&mut self.fields, &self.pictures) else {
            return None;
        };
        let mut values = [0.0; STAGE_VALUES];
        values[..8].copy_from_slice(&self.look.grounds);
        values[8..].copy_from_slice(&[width as f32, height as f32]);
        self.queue
            .write_buffer(&self.frame, 0, values.map(f32::to_ne_bytes).as_flattened());
        let inked = &fields.inked[0];
        if self.dark && !fields.spill_fresh {
            for pass in [&inked.shrink].into_iter().chain(&fields.spill) {
                refill(encoder, pass);
            }
            fields.spill_fresh = true;
        }
        let look = usize::from(self.dark);
        Some(encode(
            encoder,
            view,
            &pictures[look],
            &inked.pictures[look],
        ))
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
        assert_eq!(pigment(&on_paper, 5.0, 2.0), [0.0, 2.0, 0.0, 2.0]);
        assert_eq!(on_paper.grounds[..3], [0.2, 0.4, 0.6]);
        let glowing = look(&custom, true);
        for (ground, picked) in glowing.grounds.iter().zip([0.2, 0.4, 0.6]) {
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
        assert_eq!(lagoon.grounds[..3], FLUID_INK_PAPER);
    }

    #[test]
    fn idle_brushes_stay_on_the_stage() {
        for step in 0..2000 {
            for index in 0..BRUSHES {
                let [x, y] = idle_point(index, step as f32 / 10.0, 1.6);
                assert!((0.0..=1.6).contains(&x) && (0.0..=1.0).contains(&y));
            }
        }
    }

    #[test]
    fn every_mark_of_a_step_lands_in_its_place_of_the_frame_and_an_empty_one_leaves_no_trace() {
        let brushes = idle_splats(&look(&FluidInk::default(), false), 3.0, 0.02, 1.6);
        let empty = [NO_SPLAT; JETS];
        let values = step_values(empty.iter().chain(&brushes), 1.6, 0.5, 0.02);
        assert_eq!(values[..4], [0.02 / 1.6, 0.02, 1.6, 0.5 * 24.0 * 0.02]);
        let list = |list: usize, index: usize| {
            let at = 6 + 4 * (list * MOST_SPLATS + index);
            [values[at], values[at + 1], values[at + 2], values[at + 3]]
        };
        for index in 0..JETS {
            assert_eq!(list(1, index)[2..], [1.0, 0.0]);
            assert_eq!(list(2, index), [0.0; 4]);
        }
        for (index, brush) in brushes.iter().enumerate() {
            assert_eq!(list(0, JETS + index), brush.stroke);
            assert_eq!(list(1, JETS + index), brush.drag);
            assert_eq!(list(2, JETS + index), brush.pigment);
        }
    }
}
