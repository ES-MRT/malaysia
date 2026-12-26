use std::error::Error;
use std::path::Path;
use std::pin::pin;
use std::ptr::NonNull;
use std::task::{Context, Poll, Waker};
use std::time::Instant;

use ferricast_core::{YuvColour, YuvMatrix};
use ferricast_player::{PixelFormat, RawFrame};
use libheif_rs::Plane;
use sctk::reexports::client::protocol::wl_surface::WlSurface;
use sctk::reexports::client::{Connection, Proxy};
use wgpu::rwh::{RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle};

use malaysia_config::{FluidInk, Snow, WallpaperScale, WallpaperShader, uv_window};
use malaysia_design::SHADER_THUMBNAIL;

use crate::above::{Above, Frame, Overlay};
use crate::custom::Custom;
use crate::ink::{Ink, THUMBNAIL_ROWS};
use crate::snow::SnowPainter;

type YuvToRgb = [[f32; 4]; 3];

pub enum Picture<'a> {
    Still(&'a Plane<&'a [u8]>),
    Video {
        frame: &'a RawFrame,
        color: YuvColour,
    },
}

pub const SHADER_VERTEX: &str = "#version 450
void main() {
    vec2 corner = vec2(float((gl_VertexIndex << 1) & 2), float(gl_VertexIndex & 2));
    gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}
";
const SHADER_PRELUDE: &str = "#version 450
layout(set = 0, binding = 0) uniform Frame { vec3 iResolution; float iTime; };
layout(location = 0) out vec4 malaysia_color;
";
pub const SNAPSHOT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const SNAPSHOT_REDUCTION: f32 = 4.0;
const SNAPSHOT_WINDOW: Frame = Frame {
    id: 1,
    area: [320.0, 220.0, 640.0, 360.0],
};
const SNAPSHOT_FRAMES: usize = 90;
const SNAPSHOT_STEP: f32 = 1.0 / 30.0;
const SHADER_MAIN: &str = "
void main() {
    vec4 color = vec4(0.0);
    mainImage(color, vec2(gl_FragCoord.x, iResolution.y - gl_FragCoord.y));
    malaysia_color = vec4(clamp(color.rgb, 0.0, 1.0), 1.0);
}
";

struct Shader {
    vertex: wgpu::ShaderModule,
    fragment: wgpu::ShaderModule,
    frame: wgpu::Buffer,
    drawn: Option<(wgpu::RenderPipeline, wgpu::BindGroup)>,
    started: Instant,
}

enum Source {
    Still(wgpu::Texture),
    Video {
        luma: wgpu::Texture,
        chroma: wgpu::Texture,
    },
}

pub struct Gpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    source: Source,
    color: Option<wgpu::Color>,
    sampler: wgpu::Sampler,
    uniforms: wgpu::Buffer,
    window: [f32; 4],
    pub scale: WallpaperScale,
    pub crop: Option<[f32; 4]>,
    pipeline: Option<wgpu::RenderPipeline>,
    bind_group: Option<wgpu::BindGroup>,
    shader: Option<Shader>,
    ink: Option<Ink>,
    overlay: Option<Overlay>,
    overlay_shown: WallpaperShader,
    pub still: bool,
}

impl Gpu {
    pub fn new(picture: Picture) -> Result<Self, Box<dyn Error>> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = ready(instance.request_adapter(&Default::default()))
            .ok_or("the adapter request is pending")??;
        let info = adapter.get_info();
        tracing::info!(adapter = %info.name, driver = %info.driver, "vulkan adapter");
        let (device, queue) = ready(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features: adapter.features() & wgpu::Features::TEXTURE_FORMAT_16BIT_NORM,
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .ok_or("the device request is pending")??;
        let (source, color) = source(&device, &queue, &picture)?;
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: size_of::<[[f32; 4]; 4]>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        write_color(&queue, &uniforms, color);
        let mut gpu = Self {
            instance,
            adapter,
            device,
            queue,
            source,
            color: None,
            sampler,
            uniforms,
            window: [0.0; 4],
            scale: WallpaperScale::default(),
            crop: None,
            pipeline: None,
            bind_group: None,
            shader: None,
            ink: None,
            overlay: None,
            overlay_shown: WallpaperShader::None,
            still: false,
        };
        if let Picture::Video { frame, .. } = picture {
            gpu.show(frame);
        }
        Ok(gpu)
    }

    pub fn set_picture(&mut self, picture: Picture) -> Result<(), Box<dyn Error>> {
        let (source, color) = source(&self.device, &self.queue, &picture)?;
        self.source = source;
        self.color = None;
        write_color(&self.queue, &self.uniforms, color);
        self.pipeline = None;
        self.bind_group = None;
        self.shader = None;
        self.ink = None;
        if let Picture::Video { frame, .. } = picture {
            self.show(frame);
        }
        Ok(())
    }

    pub fn set_color(&mut self, color: [u8; 3]) {
        let [r, g, b] = color.map(|part| f64::from(part) / 255.0);
        self.color = Some(wgpu::Color { r, g, b, a: 1.0 });
        self.shader = None;
        self.ink = None;
        self.drop_picture();
    }

    fn drop_picture(&mut self) {
        self.source = Source::Still(texture(&self.device, wgpu::TextureFormat::Rgba8Unorm, 1, 1));
        self.bind_group = None;
    }

    pub fn set_shader(&mut self, source: &str) -> Result<(), Box<dyn Error>> {
        self.shader = Some(shader(&self.device, source)?);
        self.ink = None;
        Ok(())
    }

    pub fn set_ink(&mut self, ink: &FluidInk, dark: bool) {
        self.ink
            .get_or_insert_with(|| Ink::new(&self.device, &self.queue, &self.sampler, false))
            .show(ink, dark);
        self.shader = None;
        self.drop_picture();
    }

    pub fn animated(&self) -> bool {
        self.shader.is_some() || self.ink.is_some() || self.overlay.is_some()
    }

    pub fn overlaid(&self) -> bool {
        self.overlay.is_some()
    }

    pub fn snow_with_windows(&self) -> bool {
        matches!(&self.overlay, Some(Overlay::Snow(snow)) if snow.options.with_windows)
    }

    pub fn follows_pointer(&self) -> bool {
        match &self.overlay {
            Some(Overlay::Snow(snow)) => snow.options.follows_pointer,
            overlay => overlay.is_some(),
        }
    }

    pub fn blustery(&self, above: &Above) -> bool {
        match (&self.overlay, &above.snow) {
            (Some(Overlay::Snow(painter)), Some(snow)) => snow.drifting(&painter.options),
            _ => false,
        }
    }

    pub fn set_overlay(&mut self, shader: &WallpaperShader, options: &Snow) -> bool {
        if self.overlay_shown == *shader {
            if let Some(Overlay::Snow(snow)) = &mut self.overlay {
                snow.options.clone_from(options);
            }
            return false;
        }
        self.overlay_shown.clone_from(shader);
        self.overlay = match shader {
            WallpaperShader::None => None,
            WallpaperShader::Snow => Some(Overlay::Snow(SnowPainter::new(
                &self.device,
                &self.queue,
                options,
            ))),
            WallpaperShader::File(file) => self
                .custom(file)
                .inspect_err(|error| {
                    tracing::warn!(file = %file.display(), %error, "the shader is not shown")
                })
                .ok()
                .map(Overlay::Custom),
        };
        true
    }

    fn custom(&self, file: &Path) -> Result<Custom, Box<dyn Error>> {
        let source = std::fs::read_to_string(file)?;
        Custom::new(&self.device, &self.queue, &self.sampler, &source)
    }

    pub fn custom_snapshot(
        &self,
        file: &Path,
        size: (u32, u32),
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        let mut custom = self.custom(file)?;
        custom.set_format(SNAPSHOT);
        let mut above = Above {
            size: [
                size.0 as f32 * SNAPSHOT_REDUCTION,
                size.1 as f32 * SNAPSHOT_REDUCTION,
            ],
            frames: vec![SNAPSHOT_WINDOW],
            ..Above::default()
        };
        custom.fit(&mut above, size);
        let wallpaper = above.layers.as_ref().ok_or("no layers")?.wallpaper.clone();
        let [r, g, b] = SHADER_THUMBNAIL.map(f64::from);
        let mut pixels = Vec::new();
        for _ in 0..SNAPSHOT_FRAMES {
            pixels = self.snapshot(size, |encoder, view| {
                clearing(encoder, &wallpaper, wgpu::Color { r, g, b, a: 1.0 });
                custom.draw(encoder, view, &mut above, SNAPSHOT_STEP);
            })?;
        }
        Ok(pixels)
    }

    pub fn shader_snapshot(
        &self,
        source: &str,
        size: (u32, u32),
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        let shader = shader(&self.device, source)?;
        let (pipeline, bind_group) = shader_pipeline(&self.device, &shader, SNAPSHOT);
        write_frame(&self.queue, &shader.frame, size, 0.0);
        self.snapshot(size, |encoder, view| {
            encode(encoder, view, &pipeline, &bind_group);
        })
    }

    pub fn ink_snapshots(
        &self,
        shown: &FluidInk,
        size: (u32, u32),
    ) -> Result<[Vec<u8>; 2], Box<dyn Error>> {
        let mut ink = Ink::new(&self.device, &self.queue, &self.sampler, true);
        ink.show(shown, false);
        ink.set_format(SNAPSHOT);
        ink.fit(size.0 as f32 / size.1 as f32, THUMBNAIL_ROWS);
        let mut shot = |dark| {
            ink.show(shown, dark);
            self.snapshot(size, |encoder, view| {
                ink.picture(encoder, view, size);
            })
        };
        Ok([shot(false)?, shot(true)?])
    }

    fn snapshot(
        &self,
        (width, height): (u32, u32),
        draw: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::TextureView),
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SNAPSHOT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let stride = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(stride * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let view = target.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        draw(&mut encoder, &view);
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(height),
                },
            },
            size,
        );
        self.queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        let mapped = slice.get_mapped_range()?;
        Ok(mapped
            .chunks(stride as usize)
            .flat_map(|row| &row[..width as usize * 4])
            .copied()
            .collect())
    }

    pub fn show(&mut self, frame: &RawFrame) {
        if let Source::Video { luma, .. } = &self.source
            && (luma.width(), luma.height()) != (frame.width, frame.height)
            && let Ok(resized) = planes(&self.device, frame)
        {
            self.source = resized;
            self.bind_group = None;
        }
        let Source::Video { luma, chroma } = &self.source else {
            return;
        };
        let (luma_bytes, chroma_bytes) = frame
            .data
            .split_at(frame.stride as usize * frame.height as usize);
        write(&self.queue, luma, luma_bytes, frame.stride);
        write(&self.queue, chroma, chroma_bytes, frame.stride);
    }

    pub fn surface(
        &self,
        connection: &Connection,
        surface: &WlSurface,
    ) -> Result<wgpu::Surface<'static>, wgpu::CreateSurfaceError> {
        let display =
            NonNull::new(connection.backend().display_ptr().cast()).expect("a connected display");
        let window = NonNull::new(surface.id().as_ptr().cast()).expect("a live surface");
        unsafe {
            self.instance
                .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                    raw_display_handle: Some(RawDisplayHandle::Wayland(WaylandDisplayHandle::new(
                        display,
                    ))),
                    raw_window_handle: RawWindowHandle::Wayland(WaylandWindowHandle::new(window)),
                })
        }
    }

    pub fn configure(&mut self, target: &wgpu::Surface, size: (u32, u32)) {
        let capabilities = target.get_capabilities(&self.adapter);
        let Some(format) = capabilities
            .formats
            .first()
            .map(|format| format.remove_srgb_suffix())
        else {
            tracing::warn!("the surface has no format");
            return;
        };
        target.configure(
            &self.device,
            &wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format,
                color_space: wgpu::SurfaceColorSpace::Auto,
                width: size.0,
                height: size.1,
                present_mode: wgpu::PresentMode::Fifo,
                desired_maximum_frame_latency: 2,
                alpha_mode: wgpu::CompositeAlphaMode::Opaque,
                view_formats: Vec::new(),
            },
        );
        self.pipeline
            .get_or_insert_with(|| pipeline(&self.device, &self.source, format));
        if let Some(shader) = &mut self.shader {
            shader.drawn = Some(shader_pipeline(&self.device, shader, format));
        }
        if let Some(ink) = &mut self.ink {
            ink.set_format(format);
        }
        if let Some(overlay) = &mut self.overlay {
            overlay.set_format(format);
        }
    }

    pub fn draw(
        &mut self,
        target: &wgpu::Surface,
        size: (u32, u32),
        above: &mut Above,
        committing: impl FnOnce(),
    ) -> bool {
        let Some(pipeline) = &self.pipeline else {
            return false;
        };
        if self
            .shader
            .as_ref()
            .is_some_and(|shader| shader.drawn.is_none())
            || self.ink.as_ref().is_some_and(|ink| !ink.formatted())
            || self
                .overlay
                .as_ref()
                .is_some_and(|overlay| !overlay.formatted())
        {
            return false;
        }
        let frame = match target.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            status => {
                tracing::warn!(?status, "no surface texture");
                return false;
            }
        };
        let shown = frame.texture.create_view(&Default::default());
        let view = match &self.overlay {
            Some(Overlay::Custom(custom)) => {
                custom.fit(above, size);
                match &above.layers {
                    Some(layers) => layers.wallpaper.clone(),
                    None => shown.clone(),
                }
            }
            _ => shown.clone(),
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let pass = match (&mut self.ink, &self.shader, self.color) {
            (Some(ink), ..) => ink.draw(&mut encoder, &view, size, self.still),
            (
                None,
                Some(Shader {
                    frame: uniforms,
                    drawn: Some((pipeline, bind_group)),
                    started,
                    ..
                }),
                _,
            ) => {
                write_frame(&self.queue, uniforms, size, started.elapsed().as_secs_f32());
                Some(encode(&mut encoder, &view, pipeline, bind_group))
            }
            (None, None, Some(color)) => Some(clearing(&mut encoder, &view, color)),
            _ => {
                let picture = match &self.source {
                    Source::Still(picture) | Source::Video { luma: picture, .. } => picture,
                };
                let window = uv_window(
                    self.scale,
                    self.crop,
                    (picture.width(), picture.height()),
                    size,
                );
                if window != self.window {
                    self.queue.write_buffer(
                        &self.uniforms,
                        0,
                        window.map(f32::to_ne_bytes).as_flattened(),
                    );
                    self.window = window;
                }
                let bind_group = self.bind_group.get_or_insert_with(|| {
                    bind_group(
                        &self.device,
                        pipeline,
                        &self.source,
                        &self.sampler,
                        &self.uniforms,
                    )
                });
                Some(encode(&mut encoder, &view, pipeline, bind_group))
            }
        };
        let delta = above.delta(self.still);
        match &mut self.overlay {
            Some(Overlay::Snow(painter)) => {
                let shape = above.size;
                let snow = above.snowing(&painter.options, delta);
                pass.into_iter()
                    .for_each(|mut pass| painter.draw(&mut pass, shape, snow));
            }
            Some(Overlay::Custom(custom)) => {
                drop(pass);
                custom.draw(&mut encoder, &shown, above, delta);
            }
            None => drop(pass),
        }
        self.queue.submit([encoder.finish()]);
        committing();
        self.queue.present(frame);
        true
    }
}

fn source(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    picture: &Picture,
) -> Result<(Source, Option<YuvToRgb>), Box<dyn Error>> {
    let (width, height) = match picture {
        Picture::Still(plane) => (plane.width, plane.height),
        Picture::Video { frame, .. } => (frame.width, frame.height),
    };
    if width.max(height) > device.limits().max_texture_dimension_2d {
        return Err("the picture is larger than the GPU's textures".into());
    }
    Ok(match picture {
        Picture::Still(plane) => {
            let still = texture(
                device,
                wgpu::TextureFormat::Rgba8Unorm,
                plane.width,
                plane.height,
            );
            write(queue, &still, plane.data, plane.stride as u32);
            queue.submit([]);
            device.poll(wgpu::PollType::wait_indefinitely())?;
            (Source::Still(still), None)
        }
        Picture::Video { frame, color } => (
            planes(device, frame)?,
            Some(yuv_to_rgb(*color, frame.format)),
        ),
    })
}

pub fn encode<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    bind_group: &wgpu::BindGroup,
) -> wgpu::RenderPass<'e> {
    let mut pass = clearing(encoder, view, wgpu::Color::BLACK);
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bind_group, &[]);
    pass.draw(0..3, 0..1);
    pass
}

fn clearing<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    color: wgpu::Color,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(color),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

pub fn glsl_module(
    device: &wgpu::Device,
    code: String,
    stage: wgpu::naga::ShaderStage,
) -> Result<wgpu::ShaderModule, String> {
    checked(device, || {
        device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Glsl {
                shader: code.into(),
                stage,
                defines: &[],
            },
        })
    })
}

pub fn checked<T>(device: &wgpu::Device, create: impl FnOnce() -> T) -> Result<T, String> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let created = create();
    match ready(scope.pop()).flatten() {
        Some(error) => Err(format!("the shader does not compile: {error}")),
        None => Ok(created),
    }
}

fn shader(device: &wgpu::Device, source: &str) -> Result<Shader, Box<dyn Error>> {
    let glsl = |code, stage| glsl_module(device, code, stage);
    Ok(Shader {
        vertex: glsl(SHADER_VERTEX.into(), wgpu::naga::ShaderStage::Vertex)?,
        fragment: glsl(
            format!("{SHADER_PRELUDE}{source}{SHADER_MAIN}"),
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
    })
}

fn shader_pipeline(
    device: &wgpu::Device,
    shader: &Shader,
    format: wgpu::TextureFormat,
) -> (wgpu::RenderPipeline, wgpu::BindGroup) {
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader.vertex,
            entry_point: None,
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader.fragment,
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
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: shader.frame.as_entire_binding(),
        }],
    });
    (pipeline, bind_group)
}

fn write_frame(
    queue: &wgpu::Queue,
    frame: &wgpu::Buffer,
    (width, height): (u32, u32),
    seconds: f32,
) {
    let values = [width as f32, height as f32, 1.0, seconds];
    queue.write_buffer(frame, 0, values.map(f32::to_ne_bytes).as_flattened());
}

fn write_color(queue: &wgpu::Queue, uniforms: &wgpu::Buffer, color: Option<YuvToRgb>) {
    let Some(color) = color else {
        return;
    };
    for (column, values) in (1..).zip(color) {
        queue.write_buffer(
            uniforms,
            column * size_of::<[f32; 4]>() as u64,
            values.map(f32::to_ne_bytes).as_flattened(),
        );
    }
}

fn ready<T>(future: impl Future<Output = T>) -> Option<T> {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => Some(value),
        Poll::Pending => None,
    }
}

pub fn video_rgba(frame: &RawFrame, color: YuvColour) -> (Vec<u8>, u32, u32) {
    let step = (frame.width.max(frame.height) / 256).max(1);
    let (stride, matrix) = (frame.stride as usize, yuv_to_rgb(color, frame.format));
    let chroma = stride * frame.height as usize;
    let bytes = match frame.format {
        PixelFormat::P010 => 2,
        _ => 1,
    };
    let sample = |at: usize| match frame.data.get(at..at + bytes) {
        Some(&[low, high]) => f32::from(u16::from_le_bytes([low, high])) / f32::from(u16::MAX),
        Some(&[byte]) => f32::from(byte) / 255.0,
        _ => 0.0,
    };
    let rgba = (0..frame.height as usize)
        .step_by(step as usize)
        .flat_map(|row| {
            (0..frame.width as usize)
                .step_by(step as usize)
                .map(move |x| (row, x))
        })
        .flat_map(|(row, x)| {
            let uv = chroma + row / 2 * stride + x / 2 * 2 * bytes;
            let yuv = [
                sample(row * stride + x * bytes),
                sample(uv),
                sample(uv + bytes),
                1.0,
            ];
            let channel = |row: [f32; 4]| {
                let value: f32 = row
                    .iter()
                    .zip(yuv)
                    .map(|(weight, value)| weight * value)
                    .sum();
                (value.clamp(0.0, 1.0) * 255.0).round() as u8
            };
            let [r, g, b] = matrix.map(channel);
            [r, g, b, 255]
        })
        .collect();
    (
        rgba,
        frame.width.div_ceil(step),
        frame.height.div_ceil(step),
    )
}

fn yuv_to_rgb(color: YuvColour, format: PixelFormat) -> YuvToRgb {
    let (kr, kb) = match color.matrix {
        YuvMatrix::Bt601 => (0.299, 0.114),
        YuvMatrix::Bt709 => (0.2126, 0.0722),
        YuvMatrix::Bt2020 => (0.2627, 0.0593),
    };
    let (luma, chroma, black) = if color.range.is_full() {
        (1.0, 1.0, 0.0)
    } else {
        (255.0 / 219.0, 255.0 / 224.0, 16.0 / 255.0)
    };
    let kg = 1.0 - kr - kb;
    let depth = match format {
        PixelFormat::P010 => 257.0 / 256.0,
        _ => 1.0,
    };
    [
        (0.0, 2.0 * (1.0 - kr)),
        (-2.0 * kb * (1.0 - kb) / kg, -2.0 * kr * (1.0 - kr) / kg),
        (2.0 * (1.0 - kb), 0.0),
    ]
    .map(|(cb, cr)| {
        let (cb, cr) = (cb * chroma, cr * chroma);
        let offset = -luma * black - (cb + cr) * 128.0 / 255.0;
        [luma * depth, cb * depth, cr * depth, offset]
    })
}

fn texture(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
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
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn planes(device: &wgpu::Device, frame: &RawFrame) -> Result<Source, Box<dyn Error>> {
    let (luma, chroma) = match frame.format {
        PixelFormat::Nv12 => (wgpu::TextureFormat::R8Unorm, wgpu::TextureFormat::Rg8Unorm),
        PixelFormat::P010 => (
            wgpu::TextureFormat::R16Unorm,
            wgpu::TextureFormat::Rg16Unorm,
        ),
        other => return Err(format!("a {other:?} video cannot be shown").into()),
    };
    if !device.features().contains(luma.required_features()) {
        return Err("this GPU cannot show a 10-bit video".into());
    }
    let (width, height) = (frame.width, frame.height);
    Ok(Source::Video {
        luma: texture(device, luma, width, height),
        chroma: texture(device, chroma, width.div_ceil(2), height.div_ceil(2)),
    })
}

fn write(queue: &wgpu::Queue, texture: &wgpu::Texture, data: &[u8], stride: u32) {
    queue.write_texture(
        texture.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(stride),
            rows_per_image: None,
        },
        texture.size(),
    );
}

fn pipeline(
    device: &wgpu::Device,
    source: &Source,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let fragment = match source {
        Source::Still(_) => "still",
        Source::Video { .. } => "video",
    };
    let shader = device.create_shader_module(wgpu::include_wgsl!("wallpaper.wgsl"));
    render_pipeline(device, &shader, None, fragment, format)
}

pub fn render_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: Option<&wgpu::PipelineLayout>,
    fragment: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout,
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: None,
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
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

fn bind_group(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    source: &Source,
    sampler: &wgpu::Sampler,
    uniforms: &wgpu::Buffer,
) -> wgpu::BindGroup {
    let (picture, chroma, bindings) = match source {
        Source::Still(picture) => (picture, picture, 3),
        Source::Video { luma, chroma } => (luma, chroma, 4),
    };
    let picture = picture.create_view(&Default::default());
    let chroma = chroma.create_view(&Default::default());
    let entries = [
        wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(&picture),
        },
        wgpu::BindGroupEntry {
            binding: 1,
            resource: wgpu::BindingResource::Sampler(sampler),
        },
        wgpu::BindGroupEntry {
            binding: 2,
            resource: uniforms.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: 3,
            resource: wgpu::BindingResource::TextureView(&chroma),
        },
    ];
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries[..bindings],
    })
}

#[cfg(test)]
mod tests {
    use ferricast_core::{ColourRange, Damage, YuvColour, YuvMatrix};
    use ferricast_player::{PixelFormat, RawFrame};

    use super::{video_rgba, yuv_to_rgb};

    fn rgb(color: YuvColour, yuv: [f32; 3]) -> [f32; 3] {
        yuv_to_rgb(color, PixelFormat::Nv12)
            .map(|row| row[0] * yuv[0] + row[1] * yuv[1] + row[2] * yuv[2] + row[3])
    }

    #[test]
    fn full_range_grey_keeps_its_luma() {
        let color = YuvColour {
            matrix: YuvMatrix::Bt709,
            range: ColourRange::Full,
        };
        let grey = rgb(color, [0.4, 128.0 / 255.0, 128.0 / 255.0]);
        assert!(grey.iter().all(|channel| (channel - 0.4).abs() < 1e-5));
    }

    #[test]
    fn a_limited_range_white_video_frame_samples_as_opaque_white() {
        let frame = RawFrame {
            width: 2,
            height: 2,
            stride: 2,
            format: PixelFormat::Nv12,
            data: vec![235, 235, 235, 235, 128, 128].into(),
            timestamp_us: 0,
            colour: None,
            hdr: None,
            damage: Damage::Full,
        };
        assert_eq!(
            video_rgba(&frame, YuvColour::guess(2)),
            (vec![255; 16], 2, 2)
        );
    }

    #[test]
    fn a_ten_bit_white_video_frame_samples_as_opaque_white() {
        let (white, grey) = ((940u16 << 6).to_le_bytes(), (512u16 << 6).to_le_bytes());
        let frame = RawFrame {
            width: 2,
            height: 2,
            stride: 4,
            format: PixelFormat::P010,
            data: [white, white, white, white, grey, grey].concat().into(),
            timestamp_us: 0,
            colour: None,
            hdr: None,
            damage: Damage::Full,
        };
        assert_eq!(
            video_rgba(&frame, YuvColour::guess(2)),
            (vec![255; 16], 2, 2)
        );
    }
}
