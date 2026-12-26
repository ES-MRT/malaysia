use std::error::Error;
use std::path::Path;

use crate::draw::{SNAPSHOT, VERTEX, checked, encode, glsl_module};
use crate::overlay::{Above, Frame};

const MOST_WINDOWS: usize = 32;
const FRAME_VALUES: usize = 16 + 8 * MOST_WINDOWS;
const DOCK: u32 = 0;
const REMEMBERED: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const PRELUDE: &str = include_str!("custom.glsl");
const IMAGE_MAIN: &str = "
void main() {
    vec2 at = vec2(gl_FragCoord.x, iResolution.y - gl_FragCoord.y);
    vec4 color = vec4(0.0);
    mainImage(color, at);
    vec3 shown = mix(wallpaper(at).rgb, color.rgb, clamp(color.a, 0.0, 1.0));
    malaysia_color = vec4(clamp(shown, 0.0, 1.0), 1.0);
}
";
const MEMORY_MAIN: &str = "
void main() {
    vec4 memory = vec4(0.0);
    mainMemory(memory, vec2(gl_FragCoord.x, iResolution.y - gl_FragCoord.y));
    malaysia_color = memory;
}
";

pub struct Custom {
    device: wgpu::Device,
    queue: wgpu::Queue,
    vertex: wgpu::ShaderModule,
    image: wgpu::ShaderModule,
    memory: Option<wgpu::RenderPipeline>,
    sources: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    frame: wgpu::Buffer,
    drawn: Option<(wgpu::RenderPipeline, wgpu::TextureFormat)>,
}

pub struct Layers {
    size: (u32, u32),
    pub wallpaper: wgpu::TextureView,
    memories: [wgpu::TextureView; 2],
    sources: [wgpu::BindGroup; 2],
    before: Vec<Frame>,
    pointer: Option<[f32; 2]>,
    drawn: u32,
    time: f32,
}

fn code(source: &str, main: &str) -> String {
    format!("{PRELUDE}{source}{main}")
}

fn remembers(source: &str) -> bool {
    source.contains("mainMemory")
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

impl Custom {
    pub fn read(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sampler: &wgpu::Sampler,
        file: &Path,
    ) -> Result<Custom, Box<dyn Error>> {
        Custom::new(device, queue, sampler, &std::fs::read_to_string(file)?)
    }

    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sampler: &wgpu::Sampler,
        source: &str,
    ) -> Result<Custom, Box<dyn Error>> {
        let module = |code, stage| glsl_module(device, code, stage);
        let fragment = |main| module(code(source, main), wgpu::naga::ShaderStage::Fragment);
        let sources = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture_entry(2),
                texture_entry(3),
            ],
        });
        let mut custom = Custom {
            device: device.clone(),
            queue: queue.clone(),
            vertex: module(VERTEX.into(), wgpu::naga::ShaderStage::Vertex)?,
            image: fragment(IMAGE_MAIN)?,
            memory: None,
            layout: device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&sources)],
                immediate_size: 0,
            }),
            sources,
            sampler: sampler.clone(),
            frame: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: size_of::<[f32; FRAME_VALUES]>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            drawn: None,
        };
        checked(device, || custom.pipeline(&custom.image, SNAPSHOT))?;
        if remembers(source) {
            let memory = fragment(MEMORY_MAIN)?;
            custom.memory = Some(checked(device, || custom.pipeline(&memory, REMEMBERED))?);
        }
        Ok(custom)
    }

    fn pipeline(
        &self,
        fragment: &wgpu::ShaderModule,
        format: wgpu::TextureFormat,
    ) -> wgpu::RenderPipeline {
        self.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&self.layout),
                vertex: wgpu::VertexState {
                    module: &self.vertex,
                    entry_point: None,
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: fragment,
                    entry_point: None,
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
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
            self.drawn = Some((self.pipeline(&self.image, format), format));
        }
    }

    pub fn fit(&self, above: &mut Above, size: (u32, u32)) {
        let Some((_, format)) = &self.drawn else {
            return;
        };
        if above
            .layers
            .as_ref()
            .is_some_and(|layers| layers.size == size)
        {
            return;
        }
        let texture = |(width, height), format| {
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
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let remembered = match self.memory {
            Some(_) => size,
            None => (1, 1),
        };
        let wallpaper = texture(size, *format);
        let memories = [(); 2].map(|()| texture(remembered, REMEMBERED));
        let sources = std::array::from_fn(|index| {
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
                        resource: wgpu::BindingResource::TextureView(&wallpaper),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&memories[index]),
                    },
                ],
            })
        });
        above.layers = Some(Layers {
            size,
            wallpaper,
            memories,
            sources,
            before: Vec::new(),
            pointer: None,
            drawn: 0,
            time: 0.0,
        });
    }

    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        above: &mut Above,
        delta: f32,
    ) {
        let (Some((image, _)), Some(layers)) = (&self.drawn, &mut above.layers) else {
            return;
        };
        layers.time += delta;
        let values = frame_values(layers, above.size, &above.frames, above.pointer, delta);
        self.queue
            .write_buffer(&self.frame, 0, values.map(f32::to_ne_bytes).as_flattened());
        let moves = delta > 0.0 || layers.drawn == 0;
        if let Some(memory) = self.memory.as_ref().filter(|_| moves) {
            let last = layers.drawn as usize % 2;
            encode(
                encoder,
                &layers.memories[1 - last],
                memory,
                &layers.sources[last],
            );
        }
        layers.drawn += u32::from(moves);
        encode(
            encoder,
            view,
            image,
            &layers.sources[layers.drawn as usize % 2],
        );
        layers.before.clone_from(&above.frames);
        layers.pointer = above.pointer;
    }
}

fn frame_values(
    layers: &Layers,
    size: [f32; 2],
    frames: &[Frame],
    pointer: Option<[f32; 2]>,
    delta: f32,
) -> [f32; FRAME_VALUES] {
    let scale = layers.size.0 as f32 / size[0].max(1.0);
    let height = layers.size.1 as f32;
    let area = |[left, top, width, tall]: [f32; 4]| {
        [
            left * scale,
            height - (top + tall) * scale,
            width * scale,
            tall * scale,
        ]
    };
    let speed = |now: [f32; 2], before: Option<[f32; 2]>| match before {
        Some(before) if delta > 0.0 => [
            (now[0] - before[0]) * scale / delta,
            (before[1] - now[1]) * scale / delta,
        ],
        _ => [0.0; 2],
    };
    let mut values = [0.0; FRAME_VALUES];
    values[..4].copy_from_slice(&[layers.size.0 as f32, height, 1.0, layers.time]);
    if let Some(now) = pointer {
        let [across, up] = speed(now, layers.pointer);
        values[4..8].copy_from_slice(&[now[0] * scale, height - now[1] * scale, across, up]);
    }
    let windows = frames.iter().filter(|frame| frame.id != DOCK);
    let count = windows.clone().count().min(MOST_WINDOWS);
    values[8..12].copy_from_slice(&[delta, scale, layers.drawn as f32, count as f32]);
    if let Some(dock) = frames.iter().find(|frame| frame.id == DOCK) {
        values[12..16].copy_from_slice(&area(dock.area));
    }
    let (areas, speeds) = values[16..].split_at_mut(4 * MOST_WINDOWS);
    let slots = areas.as_chunks_mut::<4>().0.iter_mut();
    for ((slot, moved), window) in slots.zip(speeds.as_chunks_mut::<4>().0).zip(windows) {
        let before = layers.before.iter().find(|before| before.id == window.id);
        let corner = |frame: &Frame| [frame.area[0], frame.area[1]];
        *slot = area(window.area);
        moved[..2].copy_from_slice(&speed(corner(window), before.map(corner)));
    }
    values
}

#[cfg(test)]
mod tests {
    use wgpu::naga::front::glsl::{Frontend, Options};
    use wgpu::naga::valid::{Capabilities, ValidationFlags, Validator};
    use wgpu::naga::{ShaderStage, TypeInner};

    use super::*;

    const README: &str = include_str!("../../../README.md");

    #[test]
    fn the_shaders_of_the_readme_compile_and_their_frame_is_as_large_as_the_values_written() {
        let examples: Vec<&str> = README
            .split("```glsl\n")
            .skip(1)
            .filter_map(|rest| Some(rest.split_once("```")?.0))
            .filter(|example| example.contains("void mainImage"))
            .collect();
        assert_eq!(
            examples.iter().filter(|example| remembers(example)).count(),
            1
        );
        for example in &examples {
            let mains = [IMAGE_MAIN, MEMORY_MAIN];
            for main in &mains[..1 + usize::from(remembers(example))] {
                let module = Frontend::default()
                    .parse(&Options::from(ShaderStage::Fragment), &code(example, main))
                    .unwrap();
                Validator::new(ValidationFlags::all(), Capabilities::empty())
                    .validate(&module)
                    .unwrap();
                let spans = module
                    .types
                    .iter()
                    .filter_map(|(_, kind)| match kind.inner {
                        TypeInner::Struct { span, .. } => Some(span as usize),
                        _ => None,
                    });
                assert_eq!(spans.max(), Some(size_of::<[f32; FRAME_VALUES]>()));
            }
        }
    }
}
