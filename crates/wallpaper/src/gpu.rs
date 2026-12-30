use std::error::Error;
use std::path::Path;
use std::ptr::NonNull;
use std::time::Instant;

use ferricast_core::{YuvColour, YuvMatrix};
use ferricast_player::{PixelFormat, RawFrame};
use libheif_rs::Plane;
use sctk::reexports::calloop::channel::Sender;
use sctk::reexports::client::protocol::wl_surface::WlSurface;
use sctk::reexports::client::{Connection, Proxy};
use wgpu::rwh::{RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle};

use config::{
    FluidInk, ShaderOptions, SnowDetail, SolarSystem, WallpaperAppearance, WallpaperScale,
    WallpaperShader, uv_window,
};
use shaders::{
    Above, BlackHole, Choices, Custom, Effect, Frame, Glsl, Ink, InkStage, Overlay, Presence, Rain,
    SNAPSHOT, SolarDisplay, adding, clearing, connect, encode, render_pipeline, snapshot,
    snapshot_in,
};

use crate::solar::{self, Scene};
use crate::workshop::{Finished, Made, Maker, Wanted, Workshop};

type YuvToRgb = [[f32; 4]; 3];

pub enum Picture<'a> {
    Still(&'a Plane<&'a [u8]>),
    Video {
        frame: &'a RawFrame,
        color: YuvColour,
    },
}

const INK_THUMBNAIL_ROWS: u32 = 48;
const SNAPSHOT_REDUCTION: f32 = 4.0;
const SNAPSHOT_WINDOW: Frame = Frame {
    id: 1,
    area: [320.0, 220.0, 640.0, 360.0],
};
const SNAPSHOT_FRAMES: usize = 90;
const SNAPSHOT_STEP: f32 = 1.0 / 30.0;
const LONGEST_ADVANCE: f32 = 0.1;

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
    format: Option<wgpu::TextureFormat>,
    pipeline: Option<wgpu::RenderPipeline>,
    bind_group: Option<wgpu::BindGroup>,
    shader: Option<Glsl>,
    pub ink: Option<Ink>,
    pub solar: Option<Box<Scene>>,
    effects: Vec<Effect>,
    grounds: Vec<Option<wgpu::TextureView>>,
    advanced: Instant,
    has_drawn: bool,
    pub overlay_shown: WallpaperShader,
    weather_shown: WallpaperShader,
    pub still: bool,
    pub workshop: Workshop,
}

impl Gpu {
    pub fn new(picture: Picture, finished: Sender<Finished>) -> Result<Self, Box<dyn Error>> {
        let (instance, adapter, device, queue) = connect()?;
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
        let maker = Maker {
            device: device.clone(),
            queue: queue.clone(),
            sampler: sampler.clone(),
        };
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
            format: None,
            pipeline: None,
            bind_group: None,
            shader: None,
            ink: None,
            solar: None,
            effects: Vec::new(),
            grounds: Vec::new(),
            advanced: Instant::now(),
            has_drawn: false,
            overlay_shown: WallpaperShader::None,
            weather_shown: WallpaperShader::None,
            still: false,
            workshop: Workshop::new(maker, finished)?,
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
        self.solar = None;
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
        self.solar = None;
        self.drop_picture();
    }

    fn drop_picture(&mut self) {
        self.source = Source::Still(texture(&self.device, wgpu::TextureFormat::Rgba8Unorm, 1, 1));
        self.bind_group = None;
    }

    pub fn awaits(
        &mut self,
        wanted: &Wanted,
        make: impl FnOnce(&Maker) -> Made + Send + 'static,
    ) -> bool {
        let format = self.format.filter(|_| self.has_drawn);
        format.is_some_and(|format| self.workshop.awaits(wanted, format, make))
    }

    pub fn receive(&mut self, wanted: Wanted, format: wgpu::TextureFormat, made: Box<Made>) {
        self.workshop.receive(wanted, made, (format, self.format));
    }

    pub fn set_shader(&mut self, path: &Path, source: &str) -> Result<(), Box<dyn Error>> {
        let shader = match self.workshop.take(&Wanted::Shader(path.to_owned())) {
            Some(Made::Shader(shader)) => shader?,
            _ => Glsl::new(&self.device, &self.queue, source)?,
        };
        self.shader = Some(shader);
        self.ink = None;
        self.solar = None;
        Ok(())
    }

    pub fn set_ink(&mut self, ink: &FluidInk, scheme_dark: bool) {
        self.ink
            .get_or_insert_with(|| match self.workshop.take(&Wanted::Ink) {
                Some(Made::Ink(ink)) => *ink,
                _ => Ink::new(&self.device, &self.queue, &self.sampler, None),
            })
            .show(ink, scheme_dark);
        self.shader = None;
        self.solar = None;
        self.drop_picture();
    }

    pub fn set_solar(&mut self, options: &SolarSystem, dark: bool) -> Result<(), String> {
        if self.solar.is_none() {
            let mut scene = match self.workshop.take(&Wanted::Solar) {
                Some(Made::Solar(scene)) => scene?,
                _ => Box::new(Scene::new(&self.device, &self.queue)?),
            };
            scene.solar.show(options, dark);
            scene.solar.universe.jump();
            self.solar = Some(scene);
            self.shader = None;
            self.ink = None;
            self.drop_picture();
        } else if let Some(scene) = &mut self.solar {
            scene.solar.show(options, dark);
        }
        Ok(())
    }

    pub fn animated(&self) -> bool {
        self.shader.is_some()
            || self.ink.is_some()
            || self.solar.is_some()
            || !self.effects.is_empty()
    }

    fn overlays(&self) -> impl Iterator<Item = &Overlay> {
        self.effects.iter().map(|effect| &effect.overlay)
    }

    fn chosen(&self) -> impl Iterator<Item = &Effect> {
        let effects = self.effects.iter();
        effects.filter(|effect| !effect.presence.leaving)
    }

    pub fn black_holes(&mut self) -> Option<&mut BlackHole> {
        let mut effects = self.effects.iter_mut();
        effects.find_map(|effect| match &mut effect.overlay {
            Overlay::BlackHole(hole) => Some(hole),
            _ => None,
        })
    }

    pub fn travels(&self) -> bool {
        self.overlays()
            .any(|overlay| matches!(overlay, Overlay::BlackHole(hole) if hole.swarms.travels()))
    }

    pub fn follows_windows(&self) -> bool {
        self.overlays()
            .any(|overlay| !matches!(overlay, Overlay::BlackHole(_)))
            || self
                .solar
                .as_ref()
                .is_some_and(|scene| scene.follows_pointer())
            || self.ink.as_ref().is_some_and(|ink| ink.follows_pointer())
    }

    pub fn snow_with_windows(&self) -> bool {
        self.overlays()
            .any(|overlay| matches!(overlay, Overlay::Snow(snow) if snow.options.with_windows))
    }

    pub fn rain_over_windows(&self) -> bool {
        self.overlays()
            .any(|overlay| matches!(overlay, Overlay::Rain(glass) if glass.options.over_windows))
    }

    pub fn detail(&self) -> Option<SnowDetail> {
        let wanted = self
            .effects
            .iter()
            .rev()
            .find_map(|effect| match &effect.overlay {
                Overlay::Snow(snow) => Some(snow.options.detail),
                Overlay::Rain(glass) => Some(glass.options.detail),
                _ => None,
            });
        let holes = |overlay: &Overlay| matches!(overlay, Overlay::BlackHole(_));
        let judged = self.solar.is_some() || self.ink.is_some() || self.overlays().any(holes);
        wanted.or(judged.then_some(SnowDetail::Automatic))
    }

    pub fn follows_pointer(&self) -> bool {
        self.overlays().any(|overlay| match overlay {
            Overlay::Snow(snow) => snow.options.follows_pointer,
            Overlay::Rain(glass) => glass.options.follows_pointer,
            Overlay::Custom(_) => true,
            Overlay::BlackHole(_) => false,
        })
    }

    pub fn blustery(&self, above: &Above) -> bool {
        self.effects.iter().any(|effect| match &effect.overlay {
            Overlay::Snow(painter) => {
                let snow = above.snow.as_ref();
                snow.is_some_and(|snow| snow.drifting(&painter.options))
            }
            Overlay::Rain(_) => above.rain.as_ref().is_some_and(Rain::flowing),
            Overlay::BlackHole(_) | Overlay::Custom(_) => {
                effect.presence.leaving || effect.presence.part < 1.0
            }
        })
    }

    pub fn set_overlay(&mut self, chosen: &Choices) -> bool {
        let shown = (&self.overlay_shown, &self.weather_shown);
        let changed = shown != (&chosen.shader, &chosen.weather);
        if changed {
            self.overlay_shown.clone_from(&chosen.shader);
            self.weather_shown.clone_from(&chosen.weather);
            for effect in &mut self.effects {
                effect.presence.leaving = true;
            }
        }
        let made = |shader: &WallpaperShader| self.workshop.has(&Wanted::Effect(shader.clone()));
        let arrived = chosen.shown().any(made);
        if changed || arrived {
            for shader in chosen.shown() {
                if changed || self.workshop.has(&Wanted::Effect(shader.clone())) {
                    self.enter(chosen, shader);
                }
            }
            self.effects.sort_by_key(|effect| match effect.shader {
                WallpaperShader::BlackHole => 0,
                WallpaperShader::Snow => 2,
                _ => 1,
            });
        }
        let effects = self.effects.iter_mut();
        for effect in effects.filter(|effect| !effect.presence.leaving) {
            effect.overlay.choose(chosen);
        }
        changed || arrived
    }

    fn enter(&mut self, chosen: &Choices, shader: &WallpaperShader) {
        let mut shown = self.effects.iter_mut();
        if let Some(effect) = shown.find(|effect| effect.shader == *shader) {
            effect.presence.leaving = false;
            return;
        }
        let wanted = Wanted::Effect(shader.clone());
        let (choices, entering) = (chosen.clone(), shader.clone());
        let make = move |maker: &Maker| {
            let (device, queue) = (&maker.device, &maker.queue);
            Made::Effect(
                Overlay::new(device, queue, &maker.sampler, &choices, &entering).map(Box::new),
            )
        };
        if self.awaits(&wanted, make) {
            return;
        }
        let gpu = (&self.device, &self.queue);
        let mut overlay = match self.workshop.take(&wanted) {
            Some(Made::Effect(overlay)) => overlay.map(|overlay| *overlay),
            _ => Overlay::new(gpu.0, gpu.1, &self.sampler, chosen, shader),
        };
        if let Some(Overlay::BlackHole(hole)) = &mut overlay
            && !self.has_drawn
        {
            hole.swarms.settle();
        }
        self.effects.extend(overlay.map(|overlay| Effect {
            shader: shader.clone(),
            overlay,
            presence: match self.has_drawn {
                true => Presence::ENTERING,
                false => Presence::WHOLE,
            },
        }));
    }

    pub fn covers_wallpaper(&self) -> bool {
        self.chosen().any(
            |effect| matches!(&effect.overlay, Overlay::BlackHole(hole) if hole.swarms.covers()),
        )
    }

    pub fn stop_transitions(&mut self) -> Vec<WallpaperShader> {
        let mut stopped = Vec::new();
        self.effects.retain_mut(|effect| {
            if effect.presence != Presence::WHOLE {
                stopped.push(effect.shader.clone());
            }
            let kept = !effect.presence.leaving;
            if let Overlay::BlackHole(hole) = &mut effect.overlay {
                hole.swarms.settle();
            }
            effect.presence = Presence::WHOLE;
            kept
        });
        stopped
    }

    pub fn take_gone(&mut self) -> Vec<WallpaperShader> {
        let gone = self.effects.extract_if(.., |effect| effect.presence.gone());
        gone.map(|effect| effect.shader).collect()
    }

    fn advance(&mut self) {
        let now = Instant::now();
        let delta = (now - std::mem::replace(&mut self.advanced, now)).as_secs_f32();
        if !self.still {
            for effect in &mut self.effects {
                effect.advance(delta.min(LONGEST_ADVANCE));
            }
        }
    }

    pub fn follows_clock(&self) -> bool {
        self.chosen()
            .any(|effect| matches!(&effect.overlay, Overlay::Custom(custom) if custom.dated))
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
        let changed = self.format.replace(format) != Some(format);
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
        self.give_format(format, changed);
    }

    fn give_format(&mut self, format: wgpu::TextureFormat, to_all: bool) {
        self.pipeline
            .get_or_insert_with(|| pipeline(&self.device, &self.source, format));
        let shader = self.shader.as_mut();
        if let Some(shader) = shader.filter(|shader| to_all || !shader.formatted()) {
            shader.set_format(format);
        }
        let ink = self.ink.as_mut();
        if let Some(ink) = ink.filter(|ink| to_all || !ink.formatted()) {
            ink.set_format(format);
        }
        let scene = self.solar.as_mut();
        if let Some(scene) = scene.filter(|scene| to_all || !scene.formatted()) {
            scene.set_format(format);
        }
        let effects = self.effects.iter_mut();
        for effect in effects.filter(|effect| to_all || !effect.overlay.formatted()) {
            effect.overlay.set_format(format);
        }
    }

    fn formatted(&self) -> bool {
        self.pipeline.is_some()
            && self.shader.as_ref().is_none_or(Glsl::formatted)
            && self.ink.as_ref().is_none_or(Ink::formatted)
            && self.solar.as_ref().is_none_or(|scene| scene.formatted())
            && self.overlays().all(Overlay::formatted)
    }

    pub fn draw(
        &mut self,
        (target, output): (&wgpu::Surface, u32),
        size: (u32, u32),
        above: &mut Above,
        committing: impl FnOnce(),
    ) -> bool {
        self.advance();
        if let Some(format) = self.format.filter(|_| !self.formatted()) {
            self.give_format(format, false);
        }
        if !self.formatted() {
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
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.paint(&mut encoder, &shown, output, size, above);
        self.queue.submit([encoder.finish()]);
        committing();
        self.queue.present(frame);
        self.has_drawn = true;
        true
    }

    pub fn scene(
        &mut self,
        output: u32,
        size: (u32, u32),
        above: &mut Above,
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        let format = self.format.filter(|_| self.formatted());
        let format = format.ok_or("nothing is drawn yet")?;
        let reversed = match format {
            wgpu::TextureFormat::Bgra8Unorm => true,
            wgpu::TextureFormat::Rgba8Unorm => false,
            other => return Err(format!("the display takes {other:?}").into()),
        };
        let (device, queue) = (self.device.clone(), self.queue.clone());
        let still = std::mem::replace(&mut self.still, true);
        let pixels = snapshot_in(format, &device, &queue, size, 1, |encoder, shown| {
            self.paint(encoder, shown, output, size, above);
        });
        self.still = still;
        let mut pixels = pixels?;
        if reversed {
            let (pixels, _) = pixels.as_chunks_mut::<4>();
            pixels.iter_mut().for_each(|pixel| pixel.swap(0, 2));
        }
        Ok(pixels)
    }

    fn paint(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        shown: &wgpu::TextureView,
        output: u32,
        size: (u32, u32),
        above: &mut Above,
    ) {
        let Some(pipeline) = &self.pipeline else {
            return;
        };
        let mut grounds = std::mem::take(&mut self.grounds);
        let effects = self.effects.iter();
        grounds.extend(effects.map(|effect| effect.overlay.ground(above, size, output)));
        let over = |index: usize| grounds[index..].iter().flatten().next().unwrap_or(shown);
        let view = over(0);
        let pass = match (&mut self.ink, &mut self.solar, &mut self.shader, self.color) {
            (Some(ink), ..) => ink.draw(encoder, view, size, above, (output, self.still)),
            (None, Some(scene), ..) => scene.draw(encoder, view, size, above, (output, self.still)),
            (None, None, Some(shader), _) => {
                if !self.still {
                    shader.shown = shader.started.elapsed().as_secs_f32();
                }
                shader.draw(encoder, view, size, shader.shown)
            }
            (None, None, None, Some(color)) => Some(clearing(encoder, view, color)),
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
                Some(encode(encoder, view, pipeline, bind_group))
            }
        };
        let delta = above.delta(self.still);
        let mut pass = pass.map(wgpu::RenderPass::forget_lifetime);
        for (index, effect) in self.effects.iter_mut().enumerate() {
            let (view, presence) = (over(index + 1), effect.presence);
            if matches!(effect.overlay, Overlay::BlackHole(_)) && grounds[index].is_none() {
                continue;
            }
            let wallpaper = pass.take();
            match &mut effect.overlay {
                Overlay::Snow(painter) => {
                    let shape = above.size;
                    let snow = above.snowing(&painter.options, delta, presence);
                    let mut pass =
                        wallpaper.unwrap_or_else(|| adding(encoder, view).forget_lifetime());
                    painter.draw(&mut pass, shape, snow);
                }
                Overlay::Rain(glass) => {
                    drop(wallpaper);
                    glass.draw(encoder, view, above, delta, presence);
                }
                Overlay::BlackHole(hole) => {
                    drop(wallpaper);
                    if let Some(display) = hole.swarms.shown_on(output) {
                        hole.draw(encoder, view, above, display);
                    }
                }
                Overlay::Custom(custom) => {
                    drop(wallpaper);
                    custom.draw(encoder, view, above, delta, presence);
                }
            }
        }
        grounds.clear();
        self.grounds = grounds;
    }
}

impl Maker {
    pub fn custom_snapshot(
        &self,
        shader: &WallpaperShader,
        options: &ShaderOptions,
        ground: &Plane<&[u8]>,
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        let size = (ground.width, ground.height);
        let mut custom = Custom::read(&self.device, &self.queue, &self.sampler, shader, options)?;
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
        let layers = custom.layers(&above).ok_or("no layers")?;
        write(
            &self.queue,
            layers.wallpaper.texture(),
            ground.data,
            ground.stride as u32,
        );
        let (device, queue, frames) = (&self.device, &self.queue, SNAPSHOT_FRAMES);
        snapshot_in(SNAPSHOT, device, queue, size, frames, |encoder, view| {
            custom.draw(encoder, view, &mut above, SNAPSHOT_STEP, Presence::WHOLE);
        })
    }

    pub fn shader_snapshot(
        &self,
        source: &str,
        size: (u32, u32),
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        let mut shader = Glsl::new(&self.device, &self.queue, source)?;
        shader.set_format(SNAPSHOT);
        snapshot(&self.device, &self.queue, size, |encoder, view| {
            shader.draw(encoder, view, size, 0.0);
        })
    }

    pub fn ink_snapshots(
        &self,
        shown: &FluidInk,
        size: (u32, u32),
    ) -> Result<[Vec<u8>; 2], Box<dyn Error>> {
        let gpu = (&self.device, &self.queue);
        let shown = FluidInk {
            appearance: WallpaperAppearance::Automatic,
            ..shown.clone()
        };
        let displays = vec![SolarDisplay::alone(size)];
        let mut stage = InkStage::new(gpu, &shown, displays, false, INK_THUMBNAIL_ROWS);
        let mut shot = |dark| {
            stage.ink.show(&shown, dark);
            stage.picture(0, size)
        };
        Ok([shot(false)?, shot(true)?])
    }

    pub fn solar_snapshots(
        &self,
        shown: &SolarSystem,
        size: (u32, u32),
    ) -> Result<[Vec<u8>; 2], Box<dyn Error>> {
        solar::snapshots(&self.device, &self.queue, shown, size)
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
    render_pipeline(device, &shader, None, fragment, &[format])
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
