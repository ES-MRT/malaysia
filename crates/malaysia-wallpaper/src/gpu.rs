use std::error::Error;
use std::pin::pin;
use std::ptr::NonNull;
use std::task::{Context, Poll, Waker};

use ferricast_core::{YuvColour, YuvMatrix};
use ferricast_player::RawFrame;
use libheif_rs::Plane;
use sctk::reexports::client::protocol::wl_surface::WlSurface;
use sctk::reexports::client::{Connection, Proxy};
use wgpu::rwh::{RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle};

use malaysia_config::{WallpaperScale, uv_window};

pub enum Picture<'a> {
    Still(&'a Plane<&'a [u8]>),
    Video {
        frame: &'a RawFrame,
        color: YuvColour,
    },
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
    sampler: wgpu::Sampler,
    uniforms: wgpu::Buffer,
    window: [f32; 4],
    pub scale: WallpaperScale,
    pub crop: Option<[f32; 4]>,
    pipeline: Option<wgpu::RenderPipeline>,
    bind_group: Option<wgpu::BindGroup>,
}

impl Gpu {
    pub fn new(picture: Picture) -> Result<Self, Box<dyn Error>> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = ready(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            ..Default::default()
        }))
        .ok_or("the adapter request is pending")??;
        let info = adapter.get_info();
        tracing::info!(adapter = %info.name, driver = %info.driver, "vulkan adapter");
        let (device, queue) = ready(adapter.request_device(&wgpu::DeviceDescriptor {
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
            sampler,
            uniforms,
            window: [0.0; 4],
            scale: WallpaperScale::default(),
            crop: None,
            pipeline: None,
            bind_group: None,
        };
        if let Picture::Video { frame, .. } = picture {
            gpu.show(frame);
        }
        Ok(gpu)
    }

    pub fn set_picture(&mut self, picture: Picture) -> Result<(), Box<dyn Error>> {
        let (source, color) = source(&self.device, &self.queue, &picture)?;
        self.source = source;
        write_color(&self.queue, &self.uniforms, color);
        self.pipeline = None;
        self.bind_group = None;
        if let Picture::Video { frame, .. } = picture {
            self.show(frame);
        }
        Ok(())
    }

    pub fn show(&mut self, frame: &RawFrame) {
        if let Source::Video { luma, .. } = &self.source
            && (luma.width(), luma.height()) != (frame.width, frame.height)
        {
            self.source = planes(&self.device, frame);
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
    }

    pub fn draw(
        &mut self,
        target: &wgpu::Surface,
        size: (u32, u32),
        committing: impl FnOnce(),
    ) -> bool {
        let Some(pipeline) = &self.pipeline else {
            return false;
        };
        let frame = match target.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            status => {
                tracing::warn!(?status, "no surface texture");
                return false;
            }
        };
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
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &*bind_group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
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
) -> Result<(Source, Option<YuvColour>), Box<dyn Error>> {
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
            (Source::Still(still), None)
        }
        Picture::Video { frame, color } => (planes(device, frame), Some(*color)),
    })
}

fn write_color(queue: &wgpu::Queue, uniforms: &wgpu::Buffer, color: Option<YuvColour>) {
    let Some(color) = color else {
        return;
    };
    for (column, values) in (1..).zip(yuv_to_rgb(color)) {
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
    let (stride, matrix) = (frame.stride as usize, yuv_to_rgb(color));
    let chroma = stride * frame.height as usize;
    let byte = |at: usize| f32::from(frame.data.get(at).copied().unwrap_or(0)) / 255.0;
    let rgba = (0..frame.height as usize)
        .step_by(step as usize)
        .flat_map(|row| {
            (0..frame.width as usize)
                .step_by(step as usize)
                .map(move |x| (row, x))
        })
        .flat_map(|(row, x)| {
            let uv = chroma + row / 2 * stride + x / 2 * 2;
            let yuv = [byte(row * stride + x), byte(uv), byte(uv + 1), 1.0];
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

fn yuv_to_rgb(color: YuvColour) -> [[f32; 4]; 3] {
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
    [
        (0.0, 2.0 * (1.0 - kr)),
        (-2.0 * kb * (1.0 - kb) / kg, -2.0 * kr * (1.0 - kr) / kg),
        (2.0 * (1.0 - kb), 0.0),
    ]
    .map(|(cb, cr)| {
        let (cb, cr) = (cb * chroma, cr * chroma);
        [luma, cb, cr, -luma * black - (cb + cr) * 128.0 / 255.0]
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

fn planes(device: &wgpu::Device, frame: &RawFrame) -> Source {
    let (width, height) = (frame.width, frame.height);
    Source::Video {
        luma: texture(device, wgpu::TextureFormat::R8Unorm, width, height),
        chroma: texture(
            device,
            wgpu::TextureFormat::Rg8Unorm,
            width.div_ceil(2),
            height.div_ceil(2),
        ),
    }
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
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: None,
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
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
        yuv_to_rgb(color).map(|row| row[0] * yuv[0] + row[1] * yuv[1] + row[2] * yuv[2] + row[3])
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
}
