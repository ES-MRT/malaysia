use std::error::Error;
use std::sync::LazyLock;

use malaysia_config::{Behind, BlackHole as Options};

use crate::draw::{
    Pass, SNAPSHOT, bind_sources, connect, encode, field, refill, render_pipeline, snapshot,
    sources_layout,
};
use crate::ink::linear;
use crate::overlay::Above;

const FRAME_VALUES: usize = 16;
const PERIOD: f32 = 896.0;
const SPAN: [f32; 2] = [29.0, 20.0];
const SMALLEST: f32 = 0.3;
const STEEPEST: f32 = 85.0;
const INNERMOST_EDGE: f32 = 5.0;
const WIDEST_DISC: f32 = 11.0;
const DIMMEST: f32 = 0.2;
const BRIGHTEST: f32 = 3.2;
const DARKEST_LIGHT: f32 = 0.05;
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
    glows: [Pass; 6],
    developed: wgpu::BindGroup,
    turn: f32,
}

pub struct BlackHole {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pub options: Options,
    module: wgpu::ShaderModule,
    sources: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    frame: wgpu::Buffer,
    trace: wgpu::RenderPipeline,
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
            options: options.clone(),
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
            field(&self.device, size, 1, format, DRAWN).create_view(&Default::default())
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
            developed: self.bound([&light, &near, &far, &behind]),
            seen: [light, behind],
            wallpaper: level(0),
            turn: 0.0,
        });
    }

    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        above: &mut Above,
        delta: f32,
    ) {
        let (Some((develop, _)), Some(hole)) = (&self.drawn, &mut above.hole) else {
            return;
        };
        hole.turn = (hole.turn + delta / PERIOD).fract();
        let values = frame_values(&self.options, hole.size, hole.turn);
        self.queue
            .write_buffer(&self.frame, 0, values.map(f32::to_ne_bytes).as_flattened());
        for pass in &hole.halves {
            refill(encoder, pass);
        }
        let mut trace = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &hole.seen.each_ref().map(|view| {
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
        trace.set_bind_group(0, &hole.traced, &[]);
        trace.draw(0..3, 0..1);
        drop(trace);
        for pass in &hole.glows {
            refill(encoder, pass);
        }
        encode(encoder, view, develop, &hole.developed);
    }
}

pub struct BlackHoleStage {
    pub hole: BlackHole,
    size: (u32, u32),
    above: Above,
}

impl BlackHoleStage {
    pub fn new(
        options: &Options,
        size: (u32, u32),
        wallpaper: &[u8],
        shown: (u32, u32),
    ) -> Option<BlackHoleStage> {
        static GPU: LazyLock<Option<(wgpu::Device, wgpu::Queue)>> = LazyLock::new(|| {
            connect()
                .inspect_err(|error| tracing::warn!(%error, "the black hole has no preview"))
                .ok()
                .map(|(.., device, queue)| (device, queue))
        });
        let (device, queue) = GPU.as_ref()?;
        let mut hole = BlackHole::new(device, queue, options);
        hole.set_format(SNAPSHOT);
        let mut above = Above::default();
        hole.fit(&mut above, size, shown);
        let texture = above.hole.as_ref()?.wallpaper.texture();
        queue.write_texture(
            texture.as_image_copy(),
            wallpaper,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(shown.0 * 4),
                rows_per_image: None,
            },
            texture.size(),
        );
        Some(BlackHoleStage { hole, size, above })
    }

    pub fn picture(&mut self, delta: f32) -> Result<Vec<u8>, Box<dyn Error>> {
        let (hole, above) = (&self.hole, &mut self.above);
        snapshot(&hole.device, &hole.queue, self.size, |encoder, view| {
            hole.draw(encoder, view, above, delta);
        })
    }
}

fn frame_values(options: &Options, size: (u32, u32), turn: f32) -> [f32; FRAME_VALUES] {
    let [width, height] = [size.0 as f32, size.1 as f32];
    let light = options.light.map(linear);
    let strongest = light.into_iter().fold(DARKEST_LIGHT, f32::max);
    let [red, green, blue] = light.map(|part| part / strongest);
    let behind = match options.behind {
        Behind::Wallpaper => 0.0,
        Behind::Stars => 1.0,
        Behind::Vortex => 2.0,
        Behind::Black => 3.0,
    };
    [
        width,
        height,
        options.place[0],
        options.place[1],
        red,
        green,
        blue,
        DIMMEST + options.brightness * options.brightness * BRIGHTEST,
        (width / SPAN[0]).min(height / SPAN[1]) * (SMALLEST + options.size),
        ((options.tilt - 0.5) * 2.0 * STEEPEST).to_radians(),
        INNERMOST_EDGE + options.disc * WIDEST_DISC,
        options.bend,
        turn,
        f32::from(u8::from(options.beamed)),
        behind,
        0.0,
    ]
}

#[cfg(test)]
mod tests {
    use wgpu::naga::TypeInner;
    use wgpu::naga::front::wgsl;
    use wgpu::naga::valid::{Capabilities, ValidationFlags, Validator};

    use super::*;

    #[test]
    fn the_black_hole_shader_compiles_and_its_frame_is_as_large_as_the_values_written() {
        let module = wgsl::parse_str(include_str!("black_hole.wgsl")).unwrap();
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
    }

    #[test]
    fn any_light_shines_as_strong_as_the_default_one_and_black_gives_none() {
        let light = |light| {
            let options = Options {
                light,
                ..Options::default()
            };
            frame_values(&options, (1280, 800), 0.0)[4..7]
                .iter()
                .copied()
                .fold(0.0, f32::max)
        };
        assert_eq!(light(Options::default().light), 1.0);
        assert!((light([0, 0, 120]) - 1.0).abs() < 1e-6);
        assert_eq!(light([0; 3]), 0.0);
    }
}
