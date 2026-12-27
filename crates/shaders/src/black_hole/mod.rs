mod layout;
mod life;
mod swarm;
mod trip;

use std::error::Error;
use std::hash::{BuildHasher, RandomState};

use config::{Behind, BlackHole as Options, MOST_HOLES, hole_light};

use crate::draw::{
    Pass, SNAPSHOT, bind_sources, desk, encode, field, fill, preview_gpu, refill, render_pipeline,
    snapshot, sources_layout,
};
use crate::overlay::Above;
use crate::solar::SolarDisplay;
pub use layout::{Layout as HoleLayout, place_on, respread};
pub use swarm::HoleSpot;
use swarm::{HOLE_VALUES, Sky, Swarms, Zone};

const SHARED_VALUES: usize = 8;
const FRAME_VALUES: usize = SHARED_VALUES + HOLE_VALUES * MOST_HOLES;
const SMALLEST_PATCH: u32 = 64;
const MOST_ANISOTROPY: u16 = 16;
const LIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const BEHIND: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DRAWN: wgpu::TextureUsages = wgpu::TextureUsages::RENDER_ATTACHMENT;

pub struct Hole {
    size: (u32, u32),
    pub wallpaper: wgpu::TextureView,
    halves: Vec<Pass>,
    traced: wgpu::BindGroup,
    seen: [wgpu::TextureView; 2],
    chained: wgpu::BindGroup,
    patch: Option<[wgpu::TextureView; 2]>,
    glows: [Pass; 6],
    developed: wgpu::BindGroup,
}

pub struct BlackHole {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pub swarms: Swarms,
    module: wgpu::ShaderModule,
    sources: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    frame: wgpu::Buffer,
    trace: wgpu::RenderPipeline,
    values: Vec<[f32; HOLE_VALUES]>,
    zones: Vec<Zone>,
    drawn: Option<(wgpu::RenderPipeline, wgpu::TextureFormat)>,
}

impl BlackHole {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, options: &Options) -> BlackHole {
        let module = device.create_shader_module(wgpu::include_wgsl!("black_hole.wgsl"));
        let sources = sources_layout(device, 4);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&sources)],
            immediate_size: 0,
        });
        BlackHole {
            device: device.clone(),
            queue: queue.clone(),
            swarms: Swarms::new(options, RandomState::new().hash_one(0)),
            trace: render_pipeline(device, &module, Some(&layout), "trace", &[LIGHT, BEHIND]),
            module,
            sources,
            layout,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                address_mode_u: wgpu::AddressMode::MirrorRepeat,
                address_mode_v: wgpu::AddressMode::MirrorRepeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: MOST_ANISOTROPY,
                ..Default::default()
            }),
            frame: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: size_of::<[f32; FRAME_VALUES]>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            values: Vec::with_capacity(MOST_HOLES),
            zones: Vec::with_capacity(MOST_HOLES),
            drawn: None,
        }
    }

    pub fn formatted(&self) -> bool {
        self.drawn.is_some()
    }

    pub fn set_format(&mut self, format: wgpu::TextureFormat) {
        if self
            .drawn
            .as_ref()
            .is_none_or(|(_, drawn)| *drawn != format)
        {
            self.drawn = Some((self.pipeline("develop", format), format));
        }
    }

    fn pipeline(&self, fragment: &str, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
        render_pipeline(
            &self.device,
            &self.module,
            Some(&self.layout),
            fragment,
            &[format],
        )
    }

    fn bound(&self, fields: [&wgpu::TextureView; 4]) -> wgpu::BindGroup {
        bind_sources(
            &self.device,
            &self.sources,
            &self.frame,
            &self.sampler,
            &fields,
        )
    }

    pub fn fit(&self, above: &mut Above, size: (u32, u32), shown: (u32, u32)) {
        let Some((_, format)) = &self.drawn else {
            return;
        };
        if above.hole.as_ref().is_some_and(|hole| hole.size == size) {
            return;
        }
        let levels = shown.0.max(shown.1).ilog2() + 1;
        let written = DRAWN | wgpu::TextureUsages::COPY_DST;
        let wallpaper = field(&self.device, shown, levels, *format, written);
        let level = |level| {
            wallpaper.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        let halve = self.pipeline("halve", *format);
        let halves = (1..levels).map(|smaller| Pass {
            pipeline: halve.clone(),
            sources: self.bound([&level(smaller - 1); 4]),
            target: level(smaller),
        });
        let part = |by: u32, format| {
            let size = (size.0.div_ceil(by), size.1.div_ceil(by));
            let written = DRAWN | wgpu::TextureUsages::COPY_DST;
            field(&self.device, size, 1, format, written).create_view(&Default::default())
        };
        let [light, behind] = [LIGHT, BEHIND].map(|format| part(1, format));
        let [near, near_scratch] = [(); 2].map(|()| part(4, LIGHT));
        let [far, far_scratch] = [(); 2].map(|()| part(16, LIGHT));
        let pass = |fragment, source, target: &wgpu::TextureView| Pass {
            pipeline: self.pipeline(fragment, LIGHT),
            sources: self.bound([source; 4]),
            target: target.clone(),
        };
        above.hole = Some(Hole {
            size,
            halves: halves.collect(),
            traced: self.bound([&wallpaper.create_view(&Default::default()); 4]),
            glows: [
                pass("shrink", &light, &near),
                pass("shrink", &near, &far),
                pass("near_across", &near, &near_scratch),
                pass("near_down", &near_scratch, &near),
                pass("far_across", &far, &far_scratch),
                pass("far_down", &far_scratch, &far),
            ],
            chained: self.bound([&behind, &light, &light, &light]),
            patch: None,
            developed: self.bound([&light, &near, &far, &behind]),
            seen: [light, behind],
            wallpaper: level(0),
        });
    }

    fn patch(&self, hole: &mut Hole) {
        let sides = self.zones.iter().flat_map(|zone| zone.size);
        let Some(side) = sides.max().filter(|side| *side > 0) else {
            return;
        };
        let side = side.next_power_of_two().max(SMALLEST_PATCH);
        let kept = hole
            .patch
            .as_ref()
            .is_some_and(|[patch, _]| patch.texture().width() == side);
        if !kept {
            let written = DRAWN | wgpu::TextureUsages::COPY_SRC;
            hole.patch = Some([LIGHT, BEHIND].map(|format| {
                field(&self.device, (side, side), 1, format, written)
                    .create_view(&Default::default())
            }));
        }
    }

    fn trace(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        views: &[wgpu::TextureView; 2],
        sources: &wgpu::BindGroup,
        index: u32,
        zone: [u32; 2],
    ) {
        let mut trace = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &views.each_ref().map(|view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })
            }),
            ..Default::default()
        });
        trace.set_pipeline(&self.trace);
        trace.set_bind_group(0, sources, &[]);
        trace.set_scissor_rect(0, 0, zone[0], zone[1]);
        trace.draw(0..3, index..index + 1);
    }

    pub fn draw(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        above: &mut Above,
        display: usize,
    ) {
        let Some(mut hole) = above.hole.take() else {
            return;
        };
        let (values, zones) = (&mut self.values, &mut self.zones);
        let sky = self.swarms.frame(display, hole.size, values, zones);
        self.patch(&mut hole);
        if let Some((develop, _)) = &self.drawn {
            self.write(&sky, hole.size);
            for pass in &hole.halves {
                refill(encoder, pass);
            }
            let whole = [hole.size.0, hole.size.1];
            self.trace(encoder, &hole.seen, &hole.traced, 0, whole);
            let others = (0..).zip(&self.zones).skip(1);
            let shown = others.filter(|(_, zone)| zone.size[0] > 0 && zone.size[1] > 0);
            for (index, zone) in shown {
                let Some(patch) = &hole.patch else {
                    break;
                };
                self.trace(encoder, patch, &hole.chained, index, zone.size);
                for (from, to) in patch.iter().zip(&hole.seen) {
                    let mut target = to.texture().as_image_copy();
                    [target.origin.x, target.origin.y] = zone.from;
                    let size = wgpu::Extent3d {
                        width: zone.size[0],
                        height: zone.size[1],
                        depth_or_array_layers: 1,
                    };
                    encoder.copy_texture_to_texture(from.texture().as_image_copy(), target, size);
                }
            }
            for pass in &hole.glows {
                refill(encoder, pass);
            }
            encode(encoder, view, develop, &hole.developed);
        }
        above.hole = Some(hole);
    }

    fn write(&self, sky: &Sky, size: (u32, u32)) {
        let behind = match sky.behind {
            Behind::Wallpaper => 0.0,
            Behind::Stars => 1.0,
            Behind::Vortex => 2.0,
            Behind::Black => 3.0,
            Behind::FullSky => 4.0,
        };
        let shared: [f32; SHARED_VALUES] = [
            size.0 as f32,
            size.1 as f32,
            self.swarms.turn(),
            behind,
            sky.part,
            sky.glow,
            sky.aura[0],
            sky.aura[1],
        ];
        let bytes = shared.map(f32::to_ne_bytes);
        self.queue
            .write_buffer(&self.frame, 0, bytes.as_flattened());
        for (index, values) in (0..).zip(&self.values) {
            let at = size_of_val(&shared) as u64 + index * size_of_val(values) as u64;
            let bytes = values.map(f32::to_ne_bytes);
            self.queue
                .write_buffer(&self.frame, at, bytes.as_flattened());
        }
    }
}

pub struct BlackHoleStage {
    pub hole: BlackHole,
    wallpaper: Vec<u8>,
    shown: (u32, u32),
    aboves: Vec<Above>,
}

fn covering(
    pixels: &[u8],
    (width, height): (u32, u32),
    shape: (u32, u32),
) -> (Vec<u8>, (u32, u32)) {
    let across = (height * shape.0 / shape.1.max(1)).clamp(1, width);
    let down = (width * shape.1 / shape.0.max(1)).clamp(1, height);
    let (left, top) = ((width - across) / 2, (height - down) / 2);
    let rows = pixels.chunks_exact(width as usize * 4);
    let rows = rows.skip(top as usize).take(down as usize);
    let part = left as usize * 4..(left + across) as usize * 4;
    let covering = rows.flat_map(|row| &row[part.clone()]).copied().collect();
    (covering, (across, down))
}

impl BlackHoleStage {
    pub fn new(
        options: &Options,
        displays: Vec<SolarDisplay>,
        wallpaper: Vec<u8>,
        shown: (u32, u32),
    ) -> Option<BlackHoleStage> {
        let (device, queue) = preview_gpu()?;
        let mut hole = BlackHole::new(device, queue, options);
        hole.set_format(SNAPSHOT);
        hole.swarms.set_wallpaper_light(hole_light(&wallpaper));
        hole.swarms.settle();
        let mut stage = BlackHoleStage {
            hole,
            wallpaper,
            shown,
            aboves: Vec::new(),
        };
        stage.set_displays(displays);
        Some(stage)
    }

    pub fn set_displays(&mut self, displays: Vec<SolarDisplay>) {
        self.aboves.resize_with(displays.len(), Above::default);
        self.hole.swarms.set_displays(displays);
    }

    pub fn picture(&mut self, display: usize, size: (u32, u32)) -> Result<Vec<u8>, Box<dyn Error>> {
        let (hole, above) = (&mut self.hole, &mut self.aboves[display]);
        let fitted = |above: &Above| above.hole.as_ref().is_some_and(|hole| hole.size == size);
        if !fitted(above) {
            let (wallpaper, shown) = covering(&self.wallpaper, self.shown, size);
            hole.fit(above, size, shown);
            let fresh = above.hole.as_ref().ok_or("no preview")?;
            fill(&hole.queue, &fresh.wallpaper, &wallpaper);
        }
        let (device, queue) = (hole.device.clone(), hole.queue.clone());
        snapshot(&device, &queue, size, |encoder, view| {
            hole.draw(encoder, view, above, display);
        })
    }

    pub fn desk(
        &mut self,
        delta: f32,
        size: (u32, u32),
        areas: &[([u32; 4], f32)],
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        self.hole.swarms.advance(delta, false);
        desk(size, areas, |display, size| self.picture(display, size))
    }
}

#[cfg(test)]
mod tests {
    use wgpu::naga::TypeInner;
    use wgpu::naga::front::wgsl;
    use wgpu::naga::valid::{Capabilities, ValidationFlags, Validator};

    use super::*;

    #[test]
    fn the_black_hole_shader_compiles_and_its_frame_is_as_large_as_the_values_written() {
        let module = wgsl::parse_str(include_str!("black_hole.wgsl"))
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string("")));
        Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap();
        let frame = module
            .types
            .iter()
            .find(|(_, kind)| kind.name.as_deref() == Some("Frame"));
        let Some((_, TypeInner::Struct { span, .. })) = frame.map(|(at, kind)| (at, &kind.inner))
        else {
            panic!("no frame");
        };
        assert_eq!(*span as usize, size_of::<[f32; FRAME_VALUES]>());
        let limit = wgpu::Limits::downlevel_defaults().max_uniform_buffer_binding_size;
        assert!(u64::from(*span) <= limit);
    }
}
