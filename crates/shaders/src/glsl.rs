use std::error::Error;
use std::time::Instant;

use crate::draw::{SNAPSHOT, VERTEX, checked, encode, glsl_module};

const PRELUDE: &str = "#version 450
layout(set = 0, binding = 0) uniform Frame { vec3 iResolution; float iTime; };
layout(location = 0) out vec4 malaysia_color;
";
const MAIN: &str = "
void main() {
    vec4 color = vec4(0.0);
    mainImage(color, vec2(gl_FragCoord.x, iResolution.y - gl_FragCoord.y));
    malaysia_color = vec4(clamp(color.rgb, 0.0, 1.0), 1.0);
}
";

pub struct Glsl {
    device: wgpu::Device,
    queue: wgpu::Queue,
    vertex: wgpu::ShaderModule,
    fragment: wgpu::ShaderModule,
    frame: wgpu::Buffer,
    drawn: Option<(wgpu::RenderPipeline, wgpu::BindGroup)>,
    pub started: Instant,
}

impl Glsl {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        source: &str,
    ) -> Result<Glsl, Box<dyn Error>> {
        let glsl = |code, stage| glsl_module(device, code, stage);
        let mut shader = Glsl {
            device: device.clone(),
            queue: queue.clone(),
            vertex: glsl(VERTEX.into(), wgpu::naga::ShaderStage::Vertex)?,
            fragment: glsl(
                format!("{PRELUDE}{source}{MAIN}"),
                wgpu::naga::ShaderStage::Fragment,
            )?,
            frame: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: size_of::<[f32; 4]>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            drawn: None,
            started: Instant::now(),
        };
        checked(device, || shader.set_format(SNAPSHOT))?;
        shader.drawn = None;
        Ok(shader)
    }

    pub fn formatted(&self) -> bool {
        self.drawn.is_some()
    }

    pub fn set_format(&mut self, format: wgpu::TextureFormat) {
        let pipeline = self
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: None,
                vertex: wgpu::VertexState {
                    module: &self.vertex,
                    entry_point: None,
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &self.fragment,
                    entry_point: None,
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: self.frame.as_entire_binding(),
            }],
        });
        self.drawn = Some((pipeline, bind_group));
    }

    pub fn draw<'e>(
        &self,
        encoder: &'e mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        (width, height): (u32, u32),
        seconds: f32,
    ) -> Option<wgpu::RenderPass<'e>> {
        let (pipeline, bind_group) = self.drawn.as_ref()?;
        let values = [width as f32, height as f32, 1.0, seconds];
        self.queue
            .write_buffer(&self.frame, 0, values.map(f32::to_ne_bytes).as_flattened());
        Some(encode(encoder, view, pipeline, bind_group))
    }
}
