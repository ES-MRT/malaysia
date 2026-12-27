use std::collections::HashMap;
use std::fmt::Write;
use std::thread::{self, JoinHandle};

use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use ctdesign::{Font, Rgba};
use design::{
    SOLAR_SYSTEM_COUNTER_FONT, SOLAR_SYSTEM_MARK_INK, SOLAR_SYSTEM_NAME_FONT, SOLAR_SYSTEM_NAME_INK,
};
use shaders::{SolarLabel, SolarName};

use crate::localize::{LOADER, tr};

const MOST_WORDS: usize = 192;
const RING: &str = "ring";
const OWN_EARTH: &str = "own-earth";
const RING_RADIUS: f32 = 4.25;
const RING_HALF_WIDTH: f32 = 0.75;
const NAME_AT: [f32; 2] = [10.0, -7.0];
const HALO: f32 = 5.0;
const HALO_SPREAD: f32 = 1.5;
const COUNTER_RIGHT: f32 = 14.0;
const COUNTER_BOTTOM: f32 = 96.0;
const HINT_HALOS: usize = 4;
const DIGITS: &str = "0123456789";

type Quad = [[u8; 4]; 8];

struct Word {
    sources: wgpu::BindGroup,
    size: [f32; 2],
    advance: f32,
}

#[derive(Default)]
struct Sheet {
    scale: f32,
    known: HashMap<String, usize>,
    words: Vec<Word>,
}

struct Mask {
    ink: Vec<f32>,
    size: [usize; 2],
    advance: f32,
}

pub struct Labels {
    device: wgpu::Device,
    queue: wgpu::Queue,
    loading: Option<JoinHandle<FontSystem>>,
    fonts: Option<FontSystem>,
    glyphs: SwashCache,
    shader: wgpu::ShaderModule,
    sampler: wgpu::Sampler,
    pipeline: Option<wgpu::RenderPipeline>,
    placed: wgpu::Buffer,
    sheets: Vec<Sheet>,
    quads: Vec<Quad>,
    order: Vec<usize>,
    counted: String,
    own_earth: String,
}

impl Labels {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, own_earth: String) -> Labels {
        Labels {
            device: device.clone(),
            queue: queue.clone(),
            loading: Some(thread::spawn(FontSystem::new)),
            fonts: None,
            glyphs: SwashCache::new(),
            shader: device.create_shader_module(wgpu::include_wgsl!("labels.wgsl")),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            pipeline: None,
            placed: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: (MOST_WORDS * size_of::<Quad>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            sheets: Vec::new(),
            quads: Vec::new(),
            order: Vec::new(),
            counted: String::new(),
            own_earth,
        }
    }

    pub fn set_format(&mut self, format: wgpu::TextureFormat) {
        self.pipeline = Some(pipeline(&self.device, &self.shader, format));
        self.sheets.clear();
    }

    pub fn draw(
        &mut self,
        pass: &mut wgpu::RenderPass,
        labels: &[SolarLabel],
        (rushing, hint): (Option<f64>, Option<&str>),
        monitor: usize,
        (shape, scale): ([f32; 2], f32),
    ) {
        if labels.is_empty() && rushing.is_none() && hint.is_none() {
            return;
        }
        if self.loading.as_ref().is_some_and(JoinHandle::is_finished) {
            self.fonts = self.loading.take().and_then(|loading| loading.join().ok());
        }
        if self.fonts.is_none() {
            return;
        }
        if self.sheets.len() <= monitor {
            self.sheets.resize_with(monitor + 1, Sheet::default);
        }
        if self.sheets[monitor].scale != scale {
            self.sheets[monitor] = Sheet {
                scale,
                ..Sheet::default()
            };
        }
        self.quads.clear();
        self.order.clear();
        for label in labels {
            if label.ringed {
                self.put(monitor, RING, label.at, shape);
            }
            if label.named {
                let name = match label.name {
                    SolarName::Named(name) => name,
                    SolarName::OwnEarth => OWN_EARTH,
                };
                self.put(monitor, name, label.at, shape);
            }
        }
        if let Some(rushing) = rushing {
            self.count(monitor, rushing, shape);
        }
        if let Some(hint) = hint {
            self.put_hint(monitor, hint, shape);
        }
        let Some(pipeline) = self.pipeline.as_ref().filter(|_| !self.quads.is_empty()) else {
            return;
        };
        self.quads.truncate(MOST_WORDS);
        self.queue
            .write_buffer(&self.placed, 0, self.quads.as_flattened().as_flattened());
        pass.set_pipeline(pipeline);
        pass.set_vertex_buffer(0, self.placed.slice(..));
        for (quad, word) in (0..self.quads.len() as u32).zip(&self.order) {
            pass.set_bind_group(0, &self.sheets[monitor].words[*word].sources, &[]);
            pass.draw(0..4, quad..quad + 1);
        }
    }

    fn put(&mut self, monitor: usize, name: &str, at: [f32; 2], shape: [f32; 2]) {
        let Some(index) = self.word(monitor, name) else {
            return;
        };
        let sheet = &self.sheets[monitor];
        let (scale, size) = (sheet.scale, sheet.words[index].size);
        let corner: [f32; 2] = std::array::from_fn(|side| {
            let start = match name == RING {
                true => at[side] - size[side] / 2.0,
                false => at[side] + NAME_AT[side] - HALO,
            };
            (start * scale).round() / scale
        });
        let ink = match name == RING {
            true => SOLAR_SYSTEM_MARK_INK,
            false => SOLAR_SYSTEM_NAME_INK,
        };
        self.quads.push(quad(corner, size, shape, ink));
        self.order.push(index);
    }

    fn put_hint(&mut self, monitor: usize, hint: &str, shape: [f32; 2]) {
        let Some(index) = self.word(monitor, hint) else {
            return;
        };
        let size = self.sheets[monitor].words[index].size;
        let corner = [
            (shape[0] - size[0]) / 2.0,
            shape[1] - COUNTER_BOTTOM - size[1],
        ];
        let drawn = quad(corner, size, shape, SOLAR_SYSTEM_NAME_INK);
        self.quads.extend([drawn; HINT_HALOS]);
        self.order.extend([index; HINT_HALOS]);
    }

    fn count(&mut self, monitor: usize, rushing: f64, shape: [f32; 2]) {
        let mut counted = std::mem::take(&mut self.counted);
        write_count(&mut counted, rushing, tr!("thousands"), tr!("decimal"));
        let mut right = shape[0] - COUNTER_RIGHT;
        let mut letter = [0; 4];
        let mut digit = 0.0;
        for wide in DIGITS.chars() {
            if let Some(index) = self.word(monitor, wide.encode_utf8(&mut letter)) {
                digit = f32::max(digit, self.sheets[monitor].words[index].advance);
            }
        }
        let bottom = shape[1] - COUNTER_BOTTOM - SOLAR_SYSTEM_COUNTER_FONT.line_height as f32;
        for shown in counted.chars().rev() {
            let shown = shown.encode_utf8(&mut letter);
            let Some(index) = self.word(monitor, shown) else {
                continue;
            };
            let word = &self.sheets[monitor].words[index];
            let advance = match DIGITS.contains(&*shown) {
                true => digit,
                false => word.advance,
            };
            right -= advance;
            let corner = [right + (advance - word.advance) / 2.0 - HALO, bottom - HALO];
            self.quads
                .push(quad(corner, word.size, shape, SOLAR_SYSTEM_NAME_INK));
            self.order.push(index);
        }
        self.counted = counted;
    }

    fn word(&mut self, monitor: usize, name: &str) -> Option<usize> {
        let sheet = &self.sheets[monitor];
        if let Some(index) = sheet.known.get(name) {
            return Some(*index);
        }
        let scale = sheet.scale;
        let mask = match name {
            RING => ring(scale),
            OWN_EARTH => self.mask(&self.own_earth.clone(), SOLAR_SYSTEM_NAME_FONT, scale)?,
            name if name.chars().count() == 1 => {
                self.mask(name, SOLAR_SYSTEM_COUNTER_FONT, scale)?
            }
            name => self.mask(&LOADER.get(name), SOLAR_SYSTEM_NAME_FONT, scale)?,
        };
        let word = self.upload(&mask, scale);
        let sheet = &mut self.sheets[monitor];
        sheet.words.push(word);
        sheet.known.insert(name.to_owned(), sheet.words.len() - 1);
        Some(sheet.words.len() - 1)
    }

    fn mask(&mut self, text: &str, font: Font, scale: f32) -> Option<Mask> {
        let fonts = self.fonts.as_mut().filter(|fonts| !fonts.db().is_empty())?;
        let line = font.line_height as f32 * scale;
        let mut buffer = Buffer::new(fonts, Metrics::new(font.size as f32 * scale, line));
        buffer.set_size(None, None);
        let attrs = Attrs::new()
            .family(Family::Name(font.family))
            .weight(Weight(font.weight));
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(fonts, false);
        let long = buffer.layout_runs().next()?.line_w;
        let halo = (HALO * scale).ceil() as usize;
        let size = [
            long.ceil() as usize + 2 * halo,
            line.ceil() as usize + 2 * halo,
        ];
        let mut ink = vec![0.0; size[0] * size[1]];
        let white = Color::rgb(255, 255, 255);
        buffer.draw(fonts, &mut self.glyphs, white, |x, y, _, _, color| {
            let place = [x, y].map(|part| usize::try_from(part + halo as i32).ok());
            if let [Some(x), Some(y)] = place
                && x < size[0]
                && y < size[1]
            {
                let covered = f32::from(color.a()) / 255.0;
                let dot: &mut f32 = &mut ink[y * size[0] + x];
                *dot = dot.max(covered);
            }
        });
        Some(Mask {
            ink,
            size,
            advance: long / scale,
        })
    }

    fn upload(&self, mask: &Mask, scale: f32) -> Word {
        let [width, height] = mask.size;
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: width as u32,
                height: height as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let bytes: Vec<u8> = mask
            .ink
            .iter()
            .zip(halo(mask, scale))
            .flat_map(|(ink, halo)| [*ink, halo].map(|part| (part * 255.0).round() as u8))
            .collect();
        self.queue.write_texture(
            texture.as_image_copy(),
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(2 * width as u32),
                rows_per_image: None,
            },
            texture.size(),
        );
        Word {
            sources: self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &sources_layout(&self.device),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(
                            &texture.create_view(&Default::default()),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            }),
            size: [width as f32 / scale, height as f32 / scale],
            advance: mask.advance,
        }
    }
}

fn quad(corner: [f32; 2], size: [f32; 2], shape: [f32; 2], ink: Rgba) -> Quad {
    let [width, height] = shape;
    [
        corner[0] / width * 2.0 - 1.0,
        1.0 - corner[1] / height * 2.0,
        size[0] / width * 2.0,
        -size[1] / height * 2.0,
        ink.r,
        ink.g,
        ink.b,
        ink.a,
    ]
    .map(f32::to_ne_bytes)
}

fn ring(scale: f32) -> Mask {
    let side = (2.0 * (RING_RADIUS + HALO) * scale).ceil() as usize;
    let center = side as f32 / 2.0;
    let ink = (0..side * side)
        .map(|dot| {
            let [x, y] = [dot % side, dot / side].map(|part| part as f32 + 0.5 - center);
            let off = (x.hypot(y) - RING_RADIUS * scale).abs();
            (RING_HALF_WIDTH * scale + 0.5 - off).clamp(0.0, 1.0)
        })
        .collect();
    Mask {
        ink,
        size: [side; 2],
        advance: 0.0,
    }
}

fn halo(mask: &Mask, scale: f32) -> Vec<f32> {
    let reach = (HALO * scale).ceil() as i32;
    let spread = HALO_SPREAD * scale;
    let mut weights: Vec<f32> = (-reach..=reach)
        .map(|away| (-0.5 * (away as f32 / spread).powi(2)).exp())
        .collect();
    let whole: f32 = weights.iter().sum();
    weights.iter_mut().for_each(|weight| *weight /= whole);
    let [width, height] = mask.size.map(|side| side as i32);
    let blurred = |ink: &[f32], [step_x, step_y]: [i32; 2]| -> Vec<f32> {
        (0..width * height)
            .map(|dot| {
                (-reach..=reach)
                    .zip(&weights)
                    .map(|(away, weight)| {
                        let (x, y) = (dot % width + away * step_x, dot / width + away * step_y);
                        match (0..width).contains(&x) && (0..height).contains(&y) {
                            true => ink[(y * width + x) as usize] * weight,
                            false => 0.0,
                        }
                    })
                    .sum()
            })
            .collect()
    };
    let mut soft = blurred(&blurred(&mask.ink, [1, 0]), [0, 1]);
    soft.iter_mut()
        .for_each(|part| *part = 1.0 - (1.0 - part.min(1.0)).powi(3));
    soft
}

fn write_count(counted: &mut String, rushing: f64, thousands: &str, decimal: &str) {
    counted.clear();
    counted.push('x');
    if rushing.is_infinite() {
        counted.push('∞');
        return;
    }
    let tenths = (rushing * 10.0).round() as u64;
    let whole = match tenths < 100 {
        true => tenths / 10,
        false => rushing.round() as u64,
    };
    let start = counted.len();
    let _ = write!(counted, "{whole}");
    let mut group = counted.len();
    while group > start + 3 {
        group -= 3;
        counted.insert_str(group, thousands);
    }
    if tenths < 100 && !tenths.is_multiple_of(10) {
        let _ = write!(counted, "{decimal}{}", tenths % 10);
    }
}

fn sources_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[
            entry(
                0,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                1,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ],
    })
}

fn pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&sources_layout(device))],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: None,
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Quad>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: None,
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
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
    })
}

#[cfg(test)]
mod tests {
    use super::write_count;

    #[test]
    fn a_count_below_ten_keeps_one_decimal_and_a_larger_one_groups_its_thousands() {
        let mut counted = String::new();
        for (rushing, shown) in [
            (1.0, "x1"),
            (1.46, "x1,5"),
            (9.96, "x10"),
            (999.6, "x1.000"),
            (1_234_567.0, "x1.234.567"),
            (f64::INFINITY, "x∞"),
        ] {
            write_count(&mut counted, rushing, ".", ",");
            assert_eq!(counted, shown);
        }
    }
}
