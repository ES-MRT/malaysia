use malaysia_config::Snow as Options;
use malaysia_design::{SNOW_SHADE, SNOW_WHITE};
use malaysia_snow::{BURIED, CELL, Snow};

const FLAKE: f32 = 0.0;
const CRYSTAL: f32 = 1.0;
const DRIFT: f32 = 2.0;
const HAZE: f32 = 3.0;
const THINNEST: f32 = 0.2;
const CORNERS: u32 = 4;
const SCENE_VALUES: usize = 12;
const FIRST_MARKS: u64 = 2048;

type Mark = [f32; 8];

pub struct SnowPainter {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pub options: Options,
    module: wgpu::ShaderModule,
    scene: wgpu::Buffer,
    marks: wgpu::Buffer,
    bytes: Vec<u8>,
    drawn: Option<(wgpu::RenderPipeline, wgpu::BindGroup)>,
}

fn marks_buffer(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl SnowPainter {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, options: &Options) -> SnowPainter {
        SnowPainter {
            device: device.clone(),
            queue: queue.clone(),
            options: options.clone(),
            module: device.create_shader_module(wgpu::include_wgsl!("snow.wgsl")),
            scene: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: size_of::<[f32; SCENE_VALUES]>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            marks: marks_buffer(device, FIRST_MARKS * size_of::<Mark>() as u64),
            bytes: Vec::new(),
            drawn: None,
        }
    }

    pub fn formatted(&self) -> bool {
        self.drawn.is_some()
    }

    pub fn set_format(&mut self, format: wgpu::TextureFormat) {
        let device = &self.device;
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &self.module,
                entry_point: None,
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Mark>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.module,
                entry_point: None,
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: self.scene.as_entire_binding(),
            }],
        });
        self.drawn = Some((pipeline, bind_group));
    }

    pub fn draw(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        size: [f32; 2],
        snow: &Snow,
    ) {
        let Some((pipeline, bind_group)) = &self.drawn else {
            return;
        };
        let ([white_red, white_green, white_blue], [red, green, blue]) = (SNOW_WHITE, SNOW_SHADE);
        let scene: [f32; SCENE_VALUES] = [
            size[0],
            size[1],
            CELL,
            0.0,
            white_red,
            white_green,
            white_blue,
            1.0,
            red,
            green,
            blue,
            1.0,
        ];
        self.queue
            .write_buffer(&self.scene, 0, scene.map(f32::to_ne_bytes).as_flattened());
        self.bytes.clear();
        write_marks(snow, size, self.options.with_windows, &mut self.bytes);
        let written = self.bytes.len() as u64;
        if written > self.marks.size() {
            self.marks = marks_buffer(&self.device, written.next_power_of_two());
        }
        self.queue.write_buffer(&self.marks, 0, &self.bytes);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.set_vertex_buffer(0, self.marks.slice(..));
        pass.draw(
            0..CORNERS,
            0..self.bytes.len() as u32 / size_of::<Mark>() as u32,
        );
    }
}

fn write_marks(snow: &Snow, size: [f32; 2], floor_only: bool, bytes: &mut Vec<u8>) {
    let mut push = |mark: Mark| {
        bytes.extend_from_slice(mark.map(f32::to_ne_bytes).as_flattened());
    };
    push([0.0, 0.0, size[0], size[1], 0.0, snow.haze(), HAZE, 0.0]);
    for mark in snow.marks() {
        let [x, y] = mark.center;
        let kind = if mark.crystal { CRYSTAL } else { FLAKE };
        push([
            x,
            y,
            mark.radius,
            mark.radius,
            mark.angle,
            mark.opacity,
            kind,
            0.0,
        ]);
    }
    let drifts = snow.drifts().iter();
    for drift in drifts.filter(|drift| drift.floor || !floor_only) {
        let buried = if drift.floor { 0.0 } else { BURIED };
        for (cell, thick) in drift.heights.windows(2).enumerate() {
            let sides = [drift.surface(cell), drift.surface(cell + 1)];
            if thick[0].max(thick[1]) > THINNEST && sides[0].min(sides[1]) > -buried {
                push([
                    drift.ledge.left + (cell as f32 + 0.5) * CELL,
                    drift.ledge.top,
                    sides[0],
                    sides[1],
                    buried,
                    thick[0],
                    DRIFT,
                    thick[1],
                ]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use wgpu::naga::front::wgsl;
    use wgpu::naga::valid::{Capabilities, ValidationFlags, Validator};

    #[test]
    fn the_snow_shader_compiles() {
        let module = wgsl::parse_str(include_str!("snow.wgsl")).unwrap();
        Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap();
    }
}
