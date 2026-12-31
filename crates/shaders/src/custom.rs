use std::error::Error;

use config::{ShaderOptions, WallpaperShader};
use image::imageops::FilterType;

use crate::draw::{
    SNAPSHOT, VERTEX, bind_sources, checked, encode, field, fill, glsl_module, glsl_pipeline,
    preview_gpu, snapshot, sources_layout,
};
use crate::options::{MOST_OPTIONS, ShaderOption, declared, written};
use crate::overlay::{Above, Frame, Presence};
use crate::snow::DOCK;

const MOST_WINDOWS: usize = 32;
const OPTIONS_AT: usize = 20 + 8 * MOST_WINDOWS;
const PRESENCE_AT: usize = OPTIONS_AT + 4 * MOST_OPTIONS;
const FRAME_VALUES: usize = PRESENCE_AT + 4;
const REMEMBERED: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const STAGE_DESK_WIDTH: f32 = 1280.0;
const PRELUDE: &str = include_str!("custom.glsl");
const IMAGE_MAIN: &str = "
void main() {
    vec2 at = vec2(gl_FragCoord.x, iResolution.y - gl_FragCoord.y);
    vec4 color = vec4(0.0);
    mainImage(color, at);
    vec3 shown = mix(wallpaper(at).rgb, color.rgb, clamp(color.a, 0.0, 1.0) * malaysia_presence);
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
    shader: WallpaperShader,
    device: wgpu::Device,
    queue: wgpu::Queue,
    vertex: wgpu::ShaderModule,
    program: String,
    image: Option<wgpu::ShaderModule>,
    memory: Option<wgpu::RenderPipeline>,
    sources: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    frame: wgpu::Buffer,
    drawn: Option<(wgpu::RenderPipeline, wgpu::TextureFormat)>,
    source: String,
    options: Vec<ShaderOption>,
    values: Vec<[f32; 4]>,
    pub dated: bool,
}

pub struct Layers {
    size: (u32, u32),
    pub wallpaper: wgpu::TextureView,
    memories: [wgpu::TextureView; 2],
    sources: [wgpu::BindGroup; 2],
    before: Vec<Frame>,
    pointer: Option<[f32; 2]>,
    drawn: u32,
    time: f64,
}

fn code(program: &str, main: &str) -> String {
    format!("{PRELUDE}{program}{main}")
}

fn remembers(source: &str) -> bool {
    source.contains("mainMemory")
}

impl Custom {
    pub fn read(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sampler: &wgpu::Sampler,
        shader: &WallpaperShader,
        stored: &ShaderOptions,
    ) -> Result<Custom, Box<dyn Error>> {
        let source = written(shader)?;
        let sources = sources_layout(device, 2);
        let mut custom = Custom {
            shader: shader.clone(),
            device: device.clone(),
            queue: queue.clone(),
            vertex: glsl_module(device, VERTEX.into(), wgpu::naga::ShaderStage::Vertex)?,
            program: String::new(),
            image: None,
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
            options: declared(&source, stored).1,
            values: vec![[0.0; 4]; MOST_OPTIONS],
            dated: source.contains("iDate"),
            source,
        };
        custom.choose(stored)?;
        Ok(custom)
    }

    pub fn choose(&mut self, stored: &ShaderOptions) -> Result<(), Box<dyn Error>> {
        for (value, option) in self.values.iter_mut().zip(&self.options) {
            let [first, second, third] = option.value(stored);
            *value = [first, second, third, 0.0];
        }
        let program = declared(&self.source, stored).0;
        if self.program == program {
            return Ok(());
        }
        self.program = program;
        let fragment = |main| {
            let code = code(&self.program, main);
            glsl_module(&self.device, code, wgpu::naga::ShaderStage::Fragment)
        };
        let format = self.drawn.as_ref().map(|(_, format)| *format);
        let image = fragment(IMAGE_MAIN)?;
        let shown = checked(&self.device, || {
            self.pipeline(&image, format.unwrap_or(SNAPSHOT))
        })?;
        let memory = match remembers(&self.source) {
            true => {
                let memory = fragment(MEMORY_MAIN)?;
                Some(checked(&self.device, || {
                    self.pipeline(&memory, REMEMBERED)
                })?)
            }
            false => None,
        };
        (self.image, self.memory) = (Some(image), memory);
        self.drawn = format.map(|format| (shown, format));
        Ok(())
    }

    fn pipeline(
        &self,
        fragment: &wgpu::ShaderModule,
        format: wgpu::TextureFormat,
    ) -> wgpu::RenderPipeline {
        glsl_pipeline(
            &self.device,
            Some(&self.layout),
            &self.vertex,
            fragment,
            format,
        )
    }

    pub fn formatted(&self) -> bool {
        self.drawn.is_some()
    }

    pub fn set_format(&mut self, format: wgpu::TextureFormat) {
        let drawn = self.drawn.as_ref().map(|(_, drawn)| *drawn);
        if let Some(image) = self.image.as_ref().filter(|_| drawn != Some(format)) {
            self.drawn = Some((self.pipeline(image, format), format));
        }
    }

    pub fn fit(&self, above: &mut Above, size: (u32, u32)) {
        let Some((_, format)) = &self.drawn else {
            return;
        };
        if self.layers(above).is_some_and(|layers| layers.size == size) {
            return;
        }
        let texture = |size, format| {
            let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_DST;
            field(&self.device, size, 1, format, drawn).create_view(&Default::default())
        };
        let remembered = match self.memory {
            Some(_) => size,
            None => (1, 1),
        };
        let wallpaper = texture(size, *format);
        let memories = [(); 2].map(|()| texture(remembered, REMEMBERED));
        let sources = std::array::from_fn(|index| {
            bind_sources(
                &self.device,
                &self.sources,
                &self.frame,
                &self.sampler,
                &[&wallpaper, &memories[index]],
            )
        });
        let layers = Layers {
            size,
            wallpaper,
            memories,
            sources,
            before: Vec::new(),
            pointer: None,
            drawn: 0,
            time: 0.0,
        };
        above.layers.insert(self.shader.clone(), layers);
    }

    pub fn layers<'a>(&self, above: &'a Above) -> Option<&'a Layers> {
        above.layers.get(&self.shader)
    }

    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        above: &mut Above,
        delta: f32,
        presence: Presence,
    ) {
        let layers = above.layers.get_mut(&self.shader);
        let (Some((image, _)), Some(layers)) = (&self.drawn, layers) else {
            return;
        };
        layers.time += f64::from(delta);
        let mut values = frame_values(layers, above.size, &above.frames, above.pointer, delta);
        values[OPTIONS_AT..PRESENCE_AT].copy_from_slice(self.values.as_flattened());
        values[PRESENCE_AT] = presence.part;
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

pub struct CustomStage {
    custom: Custom,
    size: (u32, u32),
    above: Above,
}

impl CustomStage {
    pub fn new(
        shader: &WallpaperShader,
        options: &ShaderOptions,
        frames: Vec<Frame>,
        size: (u32, u32),
        wallpaper: &[u8],
        shown: (u32, u32),
    ) -> Option<CustomStage> {
        let (device, queue) = preview_gpu()?;
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let mut custom = Custom::read(device, queue, &sampler, shader, options)
            .inspect_err(|error| tracing::warn!(?shader, %error, "the shader has no preview"))
            .ok()?;
        custom.set_format(SNAPSHOT);
        let desk = STAGE_DESK_WIDTH / size.0 as f32;
        let on_the_desk = |frame: Frame| Frame {
            area: frame.area.map(|side| side * desk),
            ..frame
        };
        let mut above = Above {
            size: [size.0 as f32 * desk, size.1 as f32 * desk],
            frames: frames.into_iter().map(on_the_desk).collect(),
            ..Above::default()
        };
        custom.fit(&mut above, size);
        let ground = image::RgbaImage::from_raw(shown.0, shown.1, wallpaper.to_vec())?;
        let ground = image::imageops::resize(&ground, size.0, size.1, FilterType::Triangle);
        fill(queue, &custom.layers(&above)?.wallpaper, &ground);
        Some(CustomStage {
            custom,
            size,
            above,
        })
    }

    pub fn choose(&mut self, options: &ShaderOptions) {
        if let Err(error) = self.custom.choose(options) {
            tracing::warn!(%error, "the preview keeps the shader's last options");
        }
    }

    pub fn picture(&mut self, delta: f32) -> Result<Vec<u8>, Box<dyn Error>> {
        let (custom, above) = (&self.custom, &mut self.above);
        snapshot(&custom.device, &custom.queue, self.size, |encoder, view| {
            custom.draw(encoder, view, above, delta, Presence::WHOLE);
        })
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
    values[..4].copy_from_slice(&[layers.size.0 as f32, height, 1.0, layers.time as f32]);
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
    values[16..20].copy_from_slice(&config::local_date());
    let (areas, speeds) = values[20..OPTIONS_AT].split_at_mut(4 * MOST_WINDOWS);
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

    const GUIDE: &str = include_str!("../../../docs/shaders.md");

    #[test]
    fn the_shaders_of_the_guide_compile_and_their_frame_is_as_large_as_the_values_written() {
        let examples: Vec<&str> = GUIDE
            .split("```glsl\n")
            .skip(1)
            .filter_map(|rest| Some(rest.split_once("```")?.0))
            .filter(|example| example.contains("void mainImage"))
            .collect();
        assert_eq!(
            examples.iter().filter(|example| remembers(example)).count(),
            1
        );
        let sun = written(&WallpaperShader::Sun).unwrap();
        for example in examples.iter().chain([&&*sun]) {
            let mains = [IMAGE_MAIN, MEMORY_MAIN];
            let program = declared(example, &ShaderOptions::new()).0;
            for main in &mains[..1 + usize::from(remembers(example))] {
                let module = Frontend::default()
                    .parse(&Options::from(ShaderStage::Fragment), &code(&program, main))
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
