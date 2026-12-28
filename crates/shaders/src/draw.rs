use std::error::Error;
use std::pin::pin;
use std::sync::LazyLock;
use std::task::{Context, Poll, Waker};

pub(crate) const VERTEX: &str = "#version 450
void main() {
    vec2 corner = vec2(float((gl_VertexIndex << 1) & 2), float(gl_VertexIndex & 2));
    gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}
";
pub const SNAPSHOT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const PIXEL: usize = 4;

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

pub fn clearing<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    color: wgpu::Color,
) -> wgpu::RenderPass<'e> {
    loading(encoder, view, wgpu::LoadOp::Clear(color))
}

pub fn adding<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
) -> wgpu::RenderPass<'e> {
    loading(encoder, view, wgpu::LoadOp::Load)
}

fn loading<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

pub(crate) fn glsl_module(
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

pub(crate) fn glsl_pipeline(
    device: &wgpu::Device,
    layout: Option<&wgpu::PipelineLayout>,
    vertex: &wgpu::ShaderModule,
    fragment: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout,
        vertex: wgpu::VertexState {
            module: vertex,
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

pub(crate) fn checked<T>(device: &wgpu::Device, create: impl FnOnce() -> T) -> Result<T, String> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let created = create();
    match ready(scope.pop()).flatten() {
        Some(error) => Err(format!("the shader does not compile: {error}")),
        None => Ok(created),
    }
}

pub fn ready<T>(future: impl Future<Output = T>) -> Option<T> {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => Some(value),
        Poll::Pending => None,
    }
}

pub fn render_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: Option<&wgpu::PipelineLayout>,
    fragment: &str,
    formats: &[wgpu::TextureFormat],
) -> wgpu::RenderPipeline {
    let targets: Vec<_> = formats
        .iter()
        .map(|format| Some((*format).into()))
        .collect();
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
            targets: &targets,
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

pub fn preview_gpu() -> Option<&'static (wgpu::Device, wgpu::Queue)> {
    static GPU: LazyLock<Option<(wgpu::Device, wgpu::Queue)>> = LazyLock::new(|| {
        connect()
            .inspect_err(|error| tracing::warn!(%error, "the wallpapers have no preview"))
            .ok()
            .map(|(.., device, queue)| (device, queue))
    });
    GPU.as_ref()
}

pub fn connect()
-> Result<(wgpu::Instance, wgpu::Adapter, wgpu::Device, wgpu::Queue), Box<dyn Error>> {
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
    Ok((instance, adapter, device, queue))
}

pub fn desk(
    (width, height): (u32, u32),
    areas: &[([u32; 4], f32)],
    mut picture: impl FnMut(usize, (u32, u32)) -> Result<Vec<u8>, Box<dyn Error>>,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let stride = width as usize * PIXEL;
    let mut desk = vec![0; stride * height as usize];
    for (display, &([x, y, across, down], radius)) in areas.iter().enumerate() {
        let picture = picture(display, (across, down))?;
        let rows = desk.chunks_mut(stride).skip(y as usize);
        let own = picture.chunks(across as usize * PIXEL).zip(0..);
        for (row, (own, line)) in rows.zip(own) {
            let start = x as usize * PIXEL;
            let round = corner_inset(line.min(down - 1 - line), radius) * PIXEL;
            let (left, right) = (round, own.len() - round);
            row[start + left..start + right].copy_from_slice(&own[left..right]);
        }
    }
    Ok(desk)
}

fn corner_inset(line: u32, radius: f32) -> usize {
    let away = (radius - line as f32 - 0.5).max(0.0);
    (radius - (radius * radius - away * away).max(0.0).sqrt()).round() as usize
}

pub fn snapshot(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    size: (u32, u32),
    draw: impl FnMut(&mut wgpu::CommandEncoder, &wgpu::TextureView),
) -> Result<Vec<u8>, Box<dyn Error>> {
    snapshot_in(SNAPSHOT, device, queue, size, 1, draw)
}

pub fn snapshot_in(
    format: wgpu::TextureFormat,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    (width, height): (u32, u32),
    frames: usize,
    mut draw: impl FnMut(&mut wgpu::CommandEncoder, &wgpu::TextureView),
) -> Result<Vec<u8>, Box<dyn Error>> {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let stride = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(stride * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let view = target.create_view(&Default::default());
    for _ in 1..frames {
        let mut encoder = device.create_command_encoder(&Default::default());
        draw(&mut encoder, &view);
        queue.submit([encoder.finish()]);
    }
    let mut encoder = device.create_command_encoder(&Default::default());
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
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely())?;
    let mapped = slice.get_mapped_range()?;
    Ok(mapped
        .chunks(stride as usize)
        .flat_map(|row| &row[..width as usize * 4])
        .copied()
        .collect())
}

pub(crate) fn sources_layout(device: &wgpu::Device, fields: u32) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::all(),
        ty,
        count: None,
    };
    let frame = wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let field = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    };
    let filtering = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
    let mut entries = vec![entry(0, frame), entry(1, filtering)];
    entries.extend((2..2 + fields).map(|binding| entry(binding, field)));
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &entries,
    })
}

pub(crate) fn bind_sources(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    frame: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    fields: &[&wgpu::TextureView],
) -> wgpu::BindGroup {
    let fields = fields
        .iter()
        .map(|field| wgpu::BindingResource::TextureView(field));
    let resources = [
        frame.as_entire_binding(),
        wgpu::BindingResource::Sampler(sampler),
    ];
    let entries: Vec<_> = (0..)
        .zip(resources.into_iter().chain(fields))
        .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &entries,
    })
}

pub(crate) fn field(
    device: &wgpu::Device,
    (width, height): (u32, u32),
    mip_level_count: u32,
    format: wgpu::TextureFormat,
    written: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: written | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

pub(crate) fn fill(queue: &wgpu::Queue, picture: &wgpu::TextureView, pixels: &[u8]) {
    let texture = picture.texture();
    queue.write_texture(
        texture.as_image_copy(),
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(texture.width() * 4),
            rows_per_image: None,
        },
        texture.size(),
    );
}

#[derive(Clone)]
pub(crate) struct Pass {
    pub pipeline: wgpu::RenderPipeline,
    pub sources: wgpu::BindGroup,
    pub target: wgpu::TextureView,
}

pub(crate) fn refill(encoder: &mut wgpu::CommandEncoder, pass: &Pass) {
    let mut drawn = adding(encoder, &pass.target);
    drawn.set_pipeline(&pass.pipeline);
    drawn.set_bind_group(0, &pass.sources, &[]);
    drawn.draw(0..3, 0..1);
}
