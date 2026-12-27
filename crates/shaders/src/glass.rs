use std::error::Error;

use config::{Rain as Options, SnowDetail};

use crate::draw::{
    Pass, SNAPSHOT, bind_sources, clearing, encode, field, fill, preview_gpu, refill, snapshot,
    sources_layout,
};
use crate::overlay::{Above, Frame, Presence};
use crate::painter::marks_buffer;
use crate::rain::{Mark, Rain};

const FRAME_VALUES: usize = 12;
const PRESENCE_AT: usize = 11;
const CORNERS: u32 = 4;
const FIRST_MARKS: u64 = 2048;
const WATER: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const WIPED: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
const DRAWN: wgpu::TextureUsages = wgpu::TextureUsages::RENDER_ATTACHMENT;
const ADDED: wgpu::BlendState = blend(
    wgpu::BlendFactor::One,
    wgpu::BlendFactor::One,
    wgpu::BlendOperation::Add,
);
const FADED: wgpu::BlendState = blend(
    wgpu::BlendFactor::Zero,
    wgpu::BlendFactor::Constant,
    wgpu::BlendOperation::Add,
);
const LARGEST: wgpu::BlendState = blend(
    wgpu::BlendFactor::One,
    wgpu::BlendFactor::One,
    wgpu::BlendOperation::Max,
);

const fn blend(
    src_factor: wgpu::BlendFactor,
    dst_factor: wgpu::BlendFactor,
    operation: wgpu::BlendOperation,
) -> wgpu::BlendState {
    let part = wgpu::BlendComponent {
        src_factor,
        dst_factor,
        operation,
    };
    wgpu::BlendState {
        color: part,
        alpha: part,
    }
}

struct Look {
    water: f32,
    layers: f32,
    taps: f32,
}

fn look(detail: SnowDetail) -> Look {
    let (water, layers, taps) = match detail {
        SnowDetail::Low => (0.5, 1.0, 0.0),
        SnowDetail::Medium => (0.75, 2.0, 4.0),
        SnowDetail::High | SnowDetail::Automatic => (1.0, 3.0, 8.0),
    };
    Look {
        water,
        layers,
        taps,
    }
}

pub struct Pane {
    size: (u32, u32),
    detail: SnowDetail,
    pub wallpaper: wgpu::TextureView,
    levels: wgpu::TextureView,
    halves: Vec<Pass>,
    water: wgpu::TextureView,
    wiped: wgpu::TextureView,
    seen: wgpu::BindGroup,
}

pub struct Glass {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pub options: Options,
    module: wgpu::ShaderModule,
    sources: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    frame: wgpu::Buffer,
    framed: wgpu::BindGroup,
    water: wgpu::RenderPipeline,
    fade: wgpu::RenderPipeline,
    wipe: wgpu::RenderPipeline,
    marks: wgpu::Buffer,
    bytes: Vec<u8>,
    drawn: Option<(wgpu::RenderPipeline, wgpu::TextureFormat)>,
}

struct Program<'a> {
    layout: &'a wgpu::PipelineLayout,
    vertex: &'a str,
    fragment: &'a str,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
}

fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    program: Program,
) -> wgpu::RenderPipeline {
    let marks = Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<Mark>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4],
    });
    let whole = program.vertex == "corners";
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(program.layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(program.vertex),
            compilation_options: Default::default(),
            buffers: if whole {
                &[]
            } else {
                std::slice::from_ref(&marks)
            },
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(program.fragment),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: program.format,
                blend: program.blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: match whole {
                true => wgpu::PrimitiveTopology::TriangleList,
                false => wgpu::PrimitiveTopology::TriangleStrip,
            },
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

impl Glass {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, options: &Options) -> Glass {
        let module = device.create_shader_module(wgpu::include_wgsl!("rain.wgsl"));
        let (sources, unsourced) = (sources_layout(device, 3), sources_layout(device, 0));
        let layout = |sources| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(sources)],
                immediate_size: 0,
            })
        };
        let marked = layout(&unsourced);
        let marking = |vertex, fragment, format, blend| {
            let program = Program {
                layout: &marked,
                vertex,
                fragment,
                format,
                blend: Some(blend),
            };
            pipeline(device, &module, program)
        };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let frame = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: size_of::<[f32; FRAME_VALUES]>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Glass {
            device: device.clone(),
            queue: queue.clone(),
            options: options.clone(),
            water: marking("water_corners", "draw_water", WATER, ADDED),
            fade: marking("corners", "fade", WIPED, FADED),
            wipe: marking("wipe_corners", "wipe", WIPED, LARGEST),
            layout: layout(&sources),
            framed: bind_sources(device, &unsourced, &frame, &sampler, &[]),
            module,
            sources,
            sampler,
            frame,
            marks: marks_buffer(device, FIRST_MARKS * size_of::<Mark>() as u64),
            bytes: Vec::new(),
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
            self.drawn = Some((self.filling("glass", format), format));
        }
    }

    fn filling(&self, fragment: &str, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
        let program = Program {
            layout: &self.layout,
            vertex: "corners",
            fragment,
            format,
            blend: None,
        };
        pipeline(&self.device, &self.module, program)
    }

    fn bound(&self, fields: [&wgpu::TextureView; 3]) -> wgpu::BindGroup {
        bind_sources(
            &self.device,
            &self.sources,
            &self.frame,
            &self.sampler,
            &fields,
        )
    }

    fn part(&self, size: (u32, u32), by: f32, format: wgpu::TextureFormat) -> wgpu::TextureView {
        let side = |side: u32| ((side as f32 * by) as u32).max(1);
        let size = (side(size.0), side(size.1));
        field(&self.device, size, 1, format, DRAWN).create_view(&Default::default())
    }

    pub fn fit(&self, above: &mut Above, size: (u32, u32), shown: (u32, u32)) {
        let Some((_, format)) = &self.drawn else {
            return;
        };
        let detail = above.detail;
        if let Some(pane) = above.pane.as_mut().filter(|pane| pane.size == size) {
            if pane.detail != detail {
                pane.detail = detail;
                pane.water = self.part(size, look(detail).water, WATER);
                pane.seen = self.bound([&pane.levels, &pane.water, &pane.wiped]);
            }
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
        let halve = self.filling("halve", *format);
        let halves = (1..levels).map(|smaller| Pass {
            pipeline: halve.clone(),
            sources: self.bound([&level(smaller - 1); 3]),
            target: level(smaller),
        });
        let halves = halves.collect();
        let levels = wallpaper.create_view(&Default::default());
        let water = self.part(size, look(detail).water, WATER);
        let wiped = self.part(size, 0.5, WIPED);
        above.pane = Some(Pane {
            size,
            detail,
            wallpaper: level(0),
            halves,
            seen: self.bound([&levels, &water, &wiped]),
            levels,
            water,
            wiped,
        });
    }

    pub fn draw(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        above: &mut Above,
        delta: f32,
        presence: Presence,
    ) {
        above.raining(&self.options, delta, presence);
        let (Some((glass, _)), Some(pane), Some(rain)) =
            (&self.drawn, &mut above.pane, &mut above.rain)
        else {
            return;
        };
        for pass in &pane.halves {
            refill(encoder, pass);
        }
        let shown = pane.wallpaper.texture().height();
        let mut values = frame_values(&self.options, pane, above.size, shown, rain);
        values[PRESENCE_AT] = presence.part;
        self.queue
            .write_buffer(&self.frame, 0, values.map(f32::to_ne_bytes).as_flattened());
        self.bytes.clear();
        for mark in rain.marks() {
            self.bytes
                .extend_from_slice(mark.map(f32::to_ne_bytes).as_flattened());
        }
        let written = self.bytes.len() as u64;
        if written > self.marks.size() {
            self.marks = marks_buffer(&self.device, written.next_power_of_two());
        }
        self.queue.write_buffer(&self.marks, 0, &self.bytes);
        let count = self.bytes.len() as u32 / size_of::<Mark>() as u32;

        let mut water = clearing(encoder, &pane.water, wgpu::Color::TRANSPARENT);
        water.set_pipeline(&self.water);
        water.set_bind_group(0, &self.framed, &[]);
        water.set_vertex_buffer(0, self.marks.slice(..));
        water.draw(0..CORNERS, 0..count);
        drop(water);

        let drying = self.options.drying;
        let kept = |rate: f32| f64::from((-delta * rate).exp());
        let mut wiped = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &pane.wiped,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        wiped.set_bind_group(0, &self.framed, &[]);
        wiped.set_pipeline(&self.fade);
        wiped.set_blend_constant(wgpu::Color {
            r: kept(0.012 + 0.13 * drying),
            g: kept(0.12 + 0.7 * drying),
            b: 1.0,
            a: 1.0,
        });
        wiped.draw(0..3, 0..1);
        wiped.set_pipeline(&self.wipe);
        wiped.set_vertex_buffer(0, self.marks.slice(..));
        wiped.draw(0..CORNERS, 0..count);
        drop(wiped);

        encode(encoder, view, glass, &pane.seen);
    }
}

pub struct RainStage {
    pub glass: Glass,
    size: (u32, u32),
    above: Above,
}

impl RainStage {
    pub fn new(
        options: &Options,
        frames: Vec<Frame>,
        size: (u32, u32),
        wallpaper: &[u8],
        shown: (u32, u32),
    ) -> Option<RainStage> {
        let (device, queue) = preview_gpu()?;
        let mut glass = Glass::new(device, queue, options);
        glass.set_format(SNAPSHOT);
        let mut above = Above {
            size: [size.0 as f32, size.1 as f32],
            frames,
            ..Above::default()
        };
        glass.fit(&mut above, size, shown);
        fill(queue, &above.pane.as_ref()?.wallpaper, wallpaper);
        Some(RainStage { glass, size, above })
    }

    pub fn picture(&mut self, delta: f32) -> Result<Vec<u8>, Box<dyn Error>> {
        let (device, queue) = (self.glass.device.clone(), self.glass.queue.clone());
        let (glass, above) = (&mut self.glass, &mut self.above);
        snapshot(&device, &queue, self.size, |encoder, view| {
            glass.draw(encoder, view, above, delta, Presence::WHOLE);
        })
    }
}

fn frame_values(
    options: &Options,
    pane: &Pane,
    size: [f32; 2],
    shown: u32,
    rain: &Rain,
) -> [f32; FRAME_VALUES] {
    let Look { layers, taps, .. } = look(pane.detail);
    [
        size[0],
        size[1],
        pane.size.1 as f32 / size[1],
        shown as f32 / size[1],
        rain.time,
        rain.amount,
        rain.wind,
        options.size,
        options.fog,
        layers,
        taps,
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
    fn the_rain_shader_compiles_and_its_frame_is_as_large_as_the_values_written() {
        let module = wgsl::parse_str(include_str!("rain.wgsl")).unwrap();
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
}
