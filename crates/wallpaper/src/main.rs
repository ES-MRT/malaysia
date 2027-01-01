mod detail;
mod drawn;
mod dynamic;
mod explore;
mod gpu;
mod labels;
mod localize {
    ctappearance::localize!();
}
mod notices;
mod portal;
mod power;
mod solar;
mod thumbnails;
mod workshop;

use std::error::Error;
use std::hash::{BuildHasher, RandomState};
use std::io::{BufWriter, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime};

use config::{
    Change, Moment, ShaderOptions, ShuffleEvery, SnowDetail, WallpaperScale, WallpaperShader,
    WallpaperSpot, display_identity, pick,
};
use design::SHADER_THUMBNAIL;
use ferricast_core::{AutoSelect, BackendSelection, Codec, CodecTarget, YuvColour};
use ferricast_player::{Clock, Due, Player};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, Rgba, RgbaImage};
use libheif_rs::{ColorSpace, HeifContext, LibHeif, Plane, RgbChroma};
use limitless::client::backdrop::limitless_backdrop_v1::limitless_backdrop_manager_v1::LimitlessBackdropManagerV1;
use limitless::client::backdrop::limitless_backdrop_v1::limitless_backdrop_v1::{
    Event as BackdropEvent, LimitlessBackdropV1,
};
use limitless::client::style::limitless_window_style_v1::limitless_window_style_v1::LimitlessWindowStyleV1;
use sctk::compositor::{CompositorHandler, CompositorState, FrameCallbackData};
use sctk::dispatch2::Dispatch2;
use sctk::output::{OutputHandler, OutputInfo, OutputState};
use sctk::reexports::calloop::channel::{self, Event};
use sctk::reexports::calloop::generic::Generic;
use sctk::reexports::calloop::timer::{TimeoutAction, Timer};
use sctk::reexports::calloop::{EventLoop, Interest, LoopHandle, Mode, PostAction};
use sctk::reexports::calloop_wayland_source::WaylandSource;
use sctk::reexports::client::globals::registry_queue_init;
use sctk::reexports::client::protocol::wl_output::{Transform, WlOutput};
use sctk::reexports::client::protocol::wl_surface::WlSurface;
use sctk::reexports::client::{Connection, Proxy, QueueHandle};
use sctk::reexports::protocols::wp::viewporter::client::wp_viewport::WpViewport;
use sctk::reexports::protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use sctk::registry::{ProvidesRegistryState, RegistryState};
use sctk::shell::WaylandSurface;
use sctk::shell::wlr_layer::{
    Anchor, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
};
use sctk::{delegate_dispatch2, delegate_registry, registry_handlers};
use shaders::{Above, BURIED, CELL, Choices, Glsl};
use tracing_subscriber::filter::Targets;
use tracing_subscriber::prelude::*;

use crate::detail::Judge;
use crate::drawn::Drawn;
use crate::explore::{Explorer, Explores, Seat};
use crate::gpu::{Gpu, Picture, video_rgba};
use crate::localize::tr;
use crate::notices::Notices;
use crate::portal::Request;
use crate::workshop::{Finished, Made, Maker, Wanted};

const LATE_FRAME_LIMIT: Duration = Duration::from_millis(50);
const CALM_FRAMES_PER_SECOND: f32 = 30.0;
const LOW_FRAMES_PER_SECOND: f32 = 20.0;
const EXPLORED_FRAMES_PER_SECOND: f32 = 60.0;
const UNKNOWN_REFRESH: f32 = 60.0;
const MINIATURE_WIDTH: u32 = 320;
const THUMBNAIL: (u32, u32) = (320, 200);
const SELECTION_DOMAIN: &str = "wallpaper";
const ENERGY_DOMAIN: &str = "energy";
const DISPLAYS_DOMAIN: &str = "displays";
const SHUFFLE_CHECK: Duration = Duration::from_secs(60);
const STILL_QUIET: Duration = Duration::from_millis(400);
const LOOK_LASTS: u16 = 15;
const OWN_DESKTOP: &str = "MALAYSIA_WALLPAPER_DESKTOP";
const OWN_DISPLAY: &str = "MALAYSIA_WALLPAPER_DISPLAY";
const OWN_ON_LOCK: &str = "MALAYSIA_WALLPAPER_ON_LOCK";
const LEAVES_AFTER: Duration = Duration::from_secs(3);
const DRAWS_AGAIN_AFTER: Duration = Duration::from_secs(1);
const SCENE_REST: Duration = Duration::from_secs(1);

struct OwnWallpaper {
    spot: WallpaperSpot,
    child: Child,
    stream: UnixStream,
    drawn: bool,
}

impl OwnWallpaper {
    fn start(spot: WallpaperSpot) -> std::io::Result<OwnWallpaper> {
        let (stream, given) = UnixStream::pair()?;
        stream.set_nonblocking(true)?;
        let desktop = spot.desktop.map(|desktop| desktop.to_string());
        let on_lock = spot.on_lock.then(|| "1".to_owned());
        let own = [
            (OWN_DESKTOP, desktop),
            (OWN_DISPLAY, spot.display.clone()),
            (OWN_ON_LOCK, on_lock),
        ];
        let own = own.into_iter();
        let child = Command::new(std::env::current_exe()?)
            .args(std::env::args_os().skip(1))
            .envs(own.filter_map(|(key, value)| Some((key, value?))))
            .stdin(Stdio::from(OwnedFd::from(given)))
            .spawn()?;
        Ok(OwnWallpaper {
            spot,
            child,
            stream,
            drawn: false,
        })
    }

    fn runs(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn has_drawn(&mut self) -> bool {
        self.drawn = self.drawn || matches!(self.stream.read(&mut [0]), Ok(1));
        self.drawn
    }
}

impl Drop for OwnWallpaper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

static ONE_PASS_AT_A_TIME: Mutex<()> = Mutex::new(());

struct Wallpaper {
    target: wgpu::Surface<'static>,
    layer: LayerSurface,
    viewport: WpViewport,
    output: WlOutput,
    size: (u32, u32),
    pixels: Option<(u32, u32)>,
    destination: (u32, u32),
    buffer: (u32, u32),
    awaiting_frame: bool,
    outdated: bool,
    refresh: f32,
    drawn_at: Instant,
    judge: Judge,
    rested_at: Instant,
    stirred: bool,
    above: Above,
    backdrop: Option<LimitlessBackdropV1>,
    explored: bool,
}

impl Wallpaper {
    fn configured(&self) -> bool {
        self.size.0 > 0 && self.size.1 > 0
    }

    fn buffer_size(&self) -> (u32, u32) {
        self.pixels.unwrap_or(self.size)
    }

    fn due_in(&self, animated: bool) -> Option<Duration> {
        let waits = self.configured() && !self.awaiting_frame && (animated || self.outdated);
        waits.then(|| match self.stirred && !self.outdated {
            true => Duration::ZERO,
            false => self.rested_at.saturating_duration_since(Instant::now()),
        })
    }

    fn pace(&self, travels: bool) -> Pace {
        let frames = match self.above.detail {
            SnowDetail::Low => LOW_FRAMES_PER_SECOND,
            _ if self.explored || travels => EXPLORED_FRAMES_PER_SECOND,
            _ => CALM_FRAMES_PER_SECOND,
        };
        pace(self.refresh, frames)
    }

    fn choose_detail(&mut self, wanted: Option<SnowDetail>, most: SnowDetail) {
        let now = Instant::now();
        let detail = match wanted {
            Some(SnowDetail::Automatic) => {
                self.judge
                    .level(now - self.drawn_at, self.refresh, most, now)
            }
            wanted => wanted.unwrap_or_default(),
        };
        if detail != std::mem::replace(&mut self.above.detail, detail) {
            tracing::info!(?detail, "the detail changed");
        }
    }

    fn stale(&self) -> bool {
        self.outdated || (self.destination, self.buffer) != (self.size, self.buffer_size())
    }

    fn draw(&mut self, gpu: &mut Gpu, qh: &QueueHandle<App>) {
        if !self.configured() || self.awaiting_frame {
            return;
        }
        self.outdated = false;
        if self.destination != self.size {
            self.viewport
                .set_destination(self.size.0 as i32, self.size.1 as i32);
            self.destination = self.size;
        }
        let buffer = self.buffer_size();
        if buffer != self.buffer {
            gpu.configure(&self.target, buffer);
            self.buffer = buffer;
        }
        let surface = self.layer.wl_surface();
        let request_frame = || {
            surface.frame(qh, FrameCallbackData(surface.clone()));
        };
        self.above.size = [self.size.0 as f32, self.size.1 as f32];
        self.stirred = false;
        self.drawn_at = Instant::now();
        self.rested_at = self.drawn_at + self.pace(gpu.travels()).after_draw;
        let above = &mut self.above;
        let target = (&self.target, self.output.id().protocol_id());
        self.awaiting_frame = gpu.draw(target, buffer, above, request_frame) || {
            gpu.configure(&self.target, buffer);
            gpu.draw(target, buffer, above, request_frame)
        };
        if !self.awaiting_frame {
            self.outdated = true;
            self.rested_at = self.drawn_at + DRAWS_AGAIN_AFTER;
        }
        self.tell_piles(gpu.snow_with_windows());
        self.tell_drops(gpu.rain_over_windows());
    }

    fn tell_piles(&mut self, with_windows: bool) {
        let Some(backdrop) = &self.backdrop else {
            return;
        };
        let snow = self.above.snow.as_ref().filter(|_| with_windows);
        self.above.piles.tell(snow, |frame, cells| {
            backdrop.pile(frame as i32, CELL as u32, BURIED as u32, cells.to_vec());
        });
    }

    fn tell_drops(&mut self, over_windows: bool) {
        let Some(backdrop) = &self.backdrop else {
            return;
        };
        let rain = self.above.rain.as_ref().filter(|_| over_windows);
        self.above.drops.tell_drops(rain, |frame, drops| {
            let rained_on = u32::from(drops.is_some());
            backdrop.drops(frame as i32, rained_on, drops.unwrap_or_default().to_vec());
        });
    }

    fn follow_backdrop(
        &mut self,
        manager: Option<&LimitlessBackdropManagerV1>,
        followed: bool,
        qh: &QueueHandle<App>,
    ) {
        if !followed {
            self.leave_backdrop();
        } else if self.backdrop.is_none() {
            let surface = self.layer.wl_surface();
            self.backdrop =
                manager.map(|manager| manager.get_backdrop(surface, qh, Follows(surface.clone())));
        }
    }

    fn leave_backdrop(&mut self) {
        if let Some(backdrop) = self.backdrop.take() {
            backdrop.destroy();
            self.above.piles.clear();
            self.above.drops.clear();
        }
    }
}

impl Drop for Wallpaper {
    fn drop(&mut self) {
        self.leave_backdrop();
    }
}

struct Video {
    player: Player,
    clock: Clock,
}

struct App {
    registry: RegistryState,
    outputs: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    viewporter: WpViewporter,
    gpu: Gpu,
    video: Option<Video>,
    motion_reduced: bool,
    paused: bool,
    fallback: Option<PathBuf>,
    shown: Option<PathBuf>,
    shown_reduced: Option<((u32, u32), u32)>,
    shown_dark: bool,
    shown_color: Option<[u8; 3]>,
    shown_drawn: Option<(Drawn, bool)>,
    notices: Notices,
    options: ShaderOptions,
    remembered: Remembered,
    still_due: Instant,
    on_battery: bool,
    most_detail: SnowDetail,
    dynamic: bool,
    shuffle: Option<String>,
    wallpapers: Vec<Wallpaper>,
    spot: WallpaperSpot,
    remembering: bool,
    covered: bool,
    connection: Connection,
    timers: LoopHandle<'static, App>,
    window_style: Option<LimitlessWindowStyleV1>,
    backdrops: Option<LimitlessBackdropManagerV1>,
    own_spots: Vec<OwnWallpaper>,
    leaving: bool,
    scene_saved: Option<Instant>,
    seat: Option<Seat>,
    explorer: Option<Explorer>,
    parent: Option<UnixStream>,
}

#[derive(Default, PartialEq)]
struct Remembered {
    shader: WallpaperShader,
    ground: Option<SystemTime>,
    options: ShaderOptions,
    moment: u16,
}

impl App {
    fn animated(&self) -> bool {
        let moving = self.video.is_some() || self.gpu.animated();
        let still = (self.motion_reduced || self.paused) && self.explorer.is_none();
        moving && !still
    }

    fn next_draw(&self) -> Option<Duration> {
        let animated = self.animated();
        let due = |wallpaper: &Wallpaper| wallpaper.due_in(animated);
        self.wallpapers.iter().filter_map(due).min()
    }

    fn next_frame(&mut self) {
        let animated = self.animated();
        let Some(video) = self.video.as_mut().filter(|_| animated) else {
            return;
        };
        let mut rewound = false;
        loop {
            match video.player.next_frame().and_then(|frame| {
                frame
                    .map(|frame| frame.into_cpu().map_err(Into::into))
                    .transpose()
            }) {
                Ok(Some(frame)) => {
                    if video.clock.wait_for(frame.timestamp_us) != Due::Late {
                        self.gpu.show(&frame);
                        return;
                    }
                    continue;
                }
                Err(error) if !rewound => tracing::warn!(%error, "the video starts again"),
                Ok(None) if !rewound => {}
                _ => break,
            }
            match video.player.rewind() {
                Ok(()) => video.clock = Clock::new(LATE_FRAME_LIMIT),
                Err(error) => {
                    tracing::warn!(%error, "the video stops");
                    break;
                }
            }
            rewound = true;
        }
        tracing::warn!("the video stops; the last frame stays");
        self.video = None;
    }

    fn show(&mut self, path: &Path, dark: bool, qh: &QueueHandle<App>) -> bool {
        let displays = self.displays();
        self.gpu.workshop.settle();
        let opened = match config::is_shader(path) {
            true => open_shader(&mut self.gpu, path).map(|()| (None, None, false)),
            false => open(path, dark, |picture| {
                let Picture::Still(plane) = picture else {
                    return self.gpu.set_picture(picture).map(|()| None);
                };
                let whole = (plane.width, plane.height);
                let by = reduction(whole, &displays);
                if by == 1 {
                    self.gpu.set_picture(picture)?;
                } else {
                    let small = reduced(plane, by);
                    let (width, height) = small.dimensions();
                    let plane = rgba_plane(small.as_raw(), width, height);
                    self.gpu.set_picture(Picture::Still(&plane))?;
                }
                Ok(Some((whole, by)))
            }),
        };
        match opened {
            Ok((reduced, video, dynamic)) => {
                self.shown_reduced = reduced;
                self.video = video;
                self.hold_still();
                self.shown = Some(path.to_owned());
                self.shown_color = None;
                self.shown_drawn = None;
                self.shown_dark = dark;
                self.dynamic = dynamic;
                self.redraw(qh);
                true
            }
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "the wallpaper is not shown");
                false
            }
        }
    }

    fn displays(&self) -> Vec<(u32, u32)> {
        match self.gpu.scale {
            WallpaperScale::Center | WallpaperScale::Custom => Vec::new(),
            _ => self.wallpapers.iter().map(Wallpaper::buffer_size).collect(),
        }
    }

    fn sharpen(&mut self, qh: &QueueHandle<App>) {
        let displays = self.displays();
        let coarse = self
            .shown_reduced
            .is_some_and(|(whole, by)| reduction(whole, &displays) < by);
        if let Some(path) = self.shown.clone().filter(|_| coarse) {
            self.show(&path, self.shown_dark, qh);
        }
        self.remember_shader(false);
    }

    fn remember_shader(&mut self, settled: bool) {
        let Some(miniature) = config::wallpaper_miniature_path().filter(|_| self.remembering)
        else {
            return;
        };
        let written = std::fs::metadata(&miniature).and_then(|metadata| metadata.modified());
        let now = Remembered {
            shader: self.gpu.overlay_shown.clone(),
            ground: written.ok(),
            options: self.options.clone(),
            moment: match self.gpu.follows_clock() {
                true => config::local_minute().0 / LOOK_LASTS,
                false => 0,
            },
        };
        let before = &self.remembered;
        let same_scene = (&before.shader, before.ground) == (&now.shader, now.ground);
        if *before == now || (same_scene && !settled) {
            return;
        }
        let written = |shader: &WallpaperShader| {
            matches!(shader, WallpaperShader::Sun | WallpaperShader::File(_))
        };
        if written(&before.shader) || written(&now.shader) {
            let (shader, options) = (now.shader.clone(), now.options.clone());
            self.gpu.workshop.keep(move |maker| {
                if let Err(error) = remember_under_shader(maker, &shader, &options, &miniature) {
                    tracing::warn!(%error, "the menu bar ink does not follow the shader");
                }
            });
        }
        self.remembered = now;
    }

    fn restyle(&mut self, scheme_changed: bool, qh: &QueueHandle<App>) {
        self.motion_reduced = config::appearance().reduced_motion;
        self.hold_still();
        if self.gpu.still && self.stop_transitions() {
            self.redraw(qh);
        }
        if scheme_changed || self.gpu.covers_wallpaper() != self.covered {
            self.select(qh);
        }
    }

    fn hold_still(&mut self) {
        self.gpu.still = self.motion_reduced || self.paused;
        if let Some(video) = &self.video {
            match self.gpu.still {
                true => video.clock.pause(),
                false => video.clock.resume(),
            }
        }
    }

    fn stop_transitions(&mut self) -> bool {
        let stopped = self.gpu.stop_transitions();
        self.forget(&stopped);
        !stopped.is_empty()
    }

    fn forget(&mut self, effects: &[WallpaperShader]) {
        for wallpaper in &mut self.wallpapers {
            effects
                .iter()
                .for_each(|shader| wallpaper.above.forget(shader));
        }
    }

    fn follow_transitions(&mut self, qh: &QueueHandle<App>) {
        let gone = self.gpu.take_gone();
        if !gone.is_empty() {
            self.forget(&gone);
            self.follow_backdrops(qh);
            self.redraw(qh);
        }
        if self.gpu.covers_wallpaper() != self.covered {
            self.select(qh);
        }
    }

    fn redraw(&mut self, qh: &QueueHandle<App>) {
        for wallpaper in &mut self.wallpapers {
            wallpaper.outdated = true;
            if self.spot.on_lock {
                (wallpaper.buffer, wallpaper.awaiting_frame) = ((0, 0), false);
            }
            wallpaper.draw(&mut self.gpu, qh);
        }
    }

    fn show_color(&mut self, color: [u8; 3], qh: &QueueHandle<App>) {
        let [red, green, blue] = color;
        self.gpu.set_color(color);
        self.gpu
            .workshop
            .keep(move |_| remember_wallpaper(&rgba_plane(&[red, green, blue, 255], 1, 1)));
        self.video = None;
        self.shown = None;
        self.shown_color = Some(color);
        self.shown_drawn = None;
        self.dynamic = false;
        self.redraw(qh);
    }

    fn shuffle_now(&mut self) {
        if self.spot.chosen() != self.spot {
            return;
        }
        let selection = config::Wallpaper::load_with_default(&self.spot, None);
        let previous = selection.choice();
        let seed = RandomState::new().hash_one(SystemTime::now());
        if let Some(pool) = selection.shuffle.as_deref()
            && let Some(choice) = pick(&selection.shuffle_pool(), previous.as_ref(), seed)
            && let Err(error) =
                config::Wallpaper::store_shuffled(&self.spot, pool, previous.as_ref(), &choice)
        {
            tracing::warn!(%error, "the shuffled wallpaper is not kept");
        }
    }

    fn shuffle_when_due(&mut self, qh: &QueueHandle<App>) {
        if self.shuffle.is_none() {
            return;
        }
        let selection = config::Wallpaper::load_on(&self.spot);
        let periodic = selection.shuffle_every != ShuffleEvery::Login;
        if periodic && selection.shuffle_due(SystemTime::now()) {
            self.shuffle_now();
            self.select(qh);
        }
    }

    fn is_shared(&self) -> bool {
        self.spot == WallpaperSpot::default()
    }

    fn draws(&self, spot: &WallpaperSpot, output: &WlOutput) -> bool {
        let Some(info) = self.outputs.info(output) else {
            return false;
        };
        let here = WallpaperSpot {
            desktop: spot.desktop,
            display: info.name.map(|connector| display_identity(&connector)),
            on_lock: spot.on_lock,
        };
        here.chosen() == *spot
    }

    fn wants(&self, spot: &WallpaperSpot) -> bool {
        self.outputs
            .outputs()
            .any(|output| self.draws(spot, &output))
    }

    fn follow_outputs(&mut self, qh: &QueueHandle<App>) {
        match remembers(&self.spot) == self.remembering {
            true => self.follow_spots(qh),
            false => self.select(qh),
        }
    }

    fn follow_spots(&mut self, qh: &QueueHandle<App>) {
        let outputs: Vec<WlOutput> = self.outputs.outputs().collect();
        for output in &outputs {
            let covered = self.wallpapers.iter().any(|shown| shown.output == *output);
            if !covered && self.draws(&self.spot, output) {
                self.cover(output, qh);
            }
        }
        if self.is_shared() {
            self.start_spots();
        }
        let left = self
            .wallpapers
            .iter()
            .any(|shown| !self.draws(&self.spot, &shown.output));
        let unwanted = self.own_spots.iter().any(|own| !self.wants(&own.spot));
        if (left || unwanted) && !std::mem::replace(&mut self.leaving, true) {
            let leaving = Timer::from_duration(LEAVES_AFTER);
            let waiting = self.timers.insert_source(leaving, |_, _, app: &mut App| {
                let mut own_spots = std::mem::take(&mut app.own_spots);
                own_spots.retain_mut(|own| own.runs() && app.wants(&own.spot));
                app.own_spots = own_spots;
                let all_drawn = app.own_spots.iter_mut().all(OwnWallpaper::has_drawn);
                if !all_drawn {
                    return TimeoutAction::ToDuration(LEAVES_AFTER);
                }
                app.leaving = false;
                app.leave_spots();
                TimeoutAction::Drop
            });
            if let Err(error) = waiting {
                self.leaving = false;
                tracing::warn!(error = %error.error, "a wallpaper stays under the one that took its place");
            }
        }
    }

    fn start_spots(&mut self) {
        self.own_spots.retain_mut(OwnWallpaper::runs);
        for spot in config::Wallpaper::own_spots() {
            let running = self.own_spots.iter().any(|own| own.spot == spot);
            if running || !self.wants(&spot) {
                continue;
            }
            match OwnWallpaper::start(spot) {
                Ok(own) => self.own_spots.push(own),
                Err(error) => {
                    tracing::warn!(%error, "a wallpaper of its own is not shown")
                }
            }
        }
    }

    fn tell_parent(&mut self) {
        let mut shown = self.wallpapers.iter();
        if self.wallpapers.is_empty() || shown.any(|shown| shown.buffer == (0, 0)) {
            return;
        }
        if let Some(mut parent) = self.parent.take()
            && let Err(error) = parent.write_all(&[1])
        {
            tracing::warn!(%error, "the shared wallpaper stays under this one");
        }
    }

    fn save_scene(&mut self) {
        let rests = |saved: Instant| saved.elapsed() < SCENE_REST;
        if self.scene_saved.is_some_and(rests) {
            return;
        }
        self.scene_saved = Some(Instant::now());
        for own in &mut self.own_spots {
            if let Err(error) = own.stream.write_all(&[1]) {
                tracing::warn!(%error, "a wallpaper of its own is not saved");
            }
        }
        let desktop = config::current_desktop();
        let several = self.outputs.outputs().count() > 1;
        let mut offers = config::offers();
        for wallpaper in self
            .wallpapers
            .iter_mut()
            .filter(|shown| shown.configured())
        {
            let connector = self.outputs.info(&wallpaper.output).and_then(|it| it.name);
            let here = WallpaperSpot {
                desktop,
                display: connector.as_deref().map(display_identity),
                on_lock: false,
            };
            if here.chosen() != self.spot {
                continue;
            }
            let display = connector.filter(|_| several).map(|connector| {
                offers
                    .remove(&connector)
                    .map_or(connector, |offer| offer.name)
            });
            let size = wallpaper.buffer_size();
            let output = wallpaper.output.id().protocol_id();
            let pixels = self.gpu.scene(output, size, &mut wallpaper.above);
            let pixels = match pixels {
                Ok(pixels) => pixels,
                Err(error) => {
                    tracing::warn!(%error, "the wallpaper is not saved");
                    continue;
                }
            };
            std::thread::spawn(move || {
                if let Err(error) = store_scene(pixels, size, display) {
                    tracing::warn!(%error, "the wallpaper is not saved");
                }
            });
        }
    }

    fn leave_spots(&mut self) {
        let mut wallpapers = std::mem::take(&mut self.wallpapers);
        wallpapers.retain(|shown| self.draws(&self.spot, &shown.output));
        self.wallpapers = wallpapers;
        self.tell_displays();
    }

    fn cover(&mut self, output: &WlOutput, qh: &QueueHandle<App>) {
        let layer = self.layer_shell.create_layer_surface(
            qh,
            self.compositor.create_surface(qh),
            Layer::Background,
            Some("malaysia-wallpaper"),
            Some(output),
        );
        layer.set_anchor(Anchor::all());
        layer.set_exclusive_zone(-1);
        let desktop = match self.spot.on_lock {
            true => Some(config::LOCK_DESKTOP),
            false => self.spot.desktop,
        };
        if let (Some(style), Some(desktop)) = (&self.window_style, desktop) {
            style.set_desktop(layer.wl_surface(), desktop);
        }
        layer.commit();
        let target = match self.gpu.surface(&self.connection, layer.wl_surface()) {
            Ok(target) => target,
            Err(error) => {
                tracing::error!(%error, "no Vulkan surface");
                return;
            }
        };
        let viewport = self
            .viewporter
            .get_viewport(layer.wl_surface(), qh, NoEvents);
        let info = self.outputs.info(output);
        let pixels = info.as_ref().and_then(mode_pixels);
        let mut wallpaper = Wallpaper {
            target,
            layer,
            viewport,
            output: output.clone(),
            size: (0, 0),
            pixels,
            destination: (0, 0),
            buffer: (0, 0),
            awaiting_frame: false,
            outdated: false,
            refresh: output_refresh(info.as_ref()),
            drawn_at: Instant::now(),
            judge: Judge::new(Instant::now()),
            rested_at: Instant::now(),
            stirred: false,
            above: Above::default(),
            backdrop: None,
            explored: false,
        };
        wallpaper.follow_backdrop(self.backdrops.as_ref(), self.gpu.follows_windows(), qh);
        self.wallpapers.push(wallpaper);
    }

    fn select(&mut self, qh: &QueueHandle<App>) {
        self.show_chosen(qh);
        self.light_holes(qh);
        if self.gpu.solar.is_none() {
            self.stop_exploring();
        }
        self.remember_shader(false);
    }

    fn light_holes(&mut self, qh: &QueueHandle<App>) {
        let still = self.gpu.still;
        if let Some(hole) = self.gpu.black_holes()
            && hole.swarms.set_wallpaper_light(wallpaper_light())
            && still
        {
            hole.swarms.settle();
            self.redraw(qh);
        }
    }

    fn show_chosen(&mut self, qh: &QueueHandle<App>) {
        self.follow_spots(qh);
        let remembers = remembers(&self.spot);
        if remembers && !self.remembering {
            (self.shown, self.shown_color, self.shown_drawn) = (None, None, None);
        }
        self.remembering = remembers;
        let mut chosen = chosen(self.fallback.as_deref(), &self.spot);
        if chosen.shuffle != self.shuffle {
            self.shuffle = chosen.shuffle.clone();
            let selection = config::Wallpaper::load_on(&self.spot);
            if self.shuffle.is_some() && selection.shuffle_due(SystemTime::now()) {
                self.shuffle_now();
                chosen = crate::chosen(self.fallback.as_deref(), &self.spot);
            }
        }
        self.options.clone_from(&chosen.overlay.options);
        self.paused = chosen.paused;
        self.hold_still();
        let with_windows = self.gpu.snow_with_windows();
        let changed = self.gpu.set_overlay(&chosen.overlay);
        self.tell_displays();
        if chosen.overlay.black_hole.now.is_some()
            && let Err(error) = config::Wallpaper::forget_hole_event(&self.spot)
        {
            tracing::warn!(%error, "what the black holes were asked in Settings happens again");
        }
        if self.gpu.still {
            self.stop_transitions();
        }
        self.covered = self.gpu.covers_wallpaper();
        if self.covered {
            (chosen.color, chosen.drawn) = (Some([0, 0, 0]), None);
        }
        if changed {
            self.follow_backdrops(qh);
            self.redraw(qh);
        } else if self.gpu.still {
            self.redraw(qh);
        } else if with_windows != self.gpu.snow_with_windows() {
            self.draw_ready(qh);
        }
        if let Some(drawn) = chosen.drawn {
            self.show_drawn(drawn, chosen.dark, qh);
            return;
        }
        let scale = match chosen.color {
            Some(_) => WallpaperScale::Stretch,
            None => chosen.scale,
        };
        let reframed = (scale, chosen.crop) != (self.gpu.scale, self.gpu.crop);
        self.gpu.scale = scale;
        self.gpu.crop = chosen.crop;
        if let Some(color) = chosen.color {
            match self.shown_color != Some(color) {
                true => self.show_color(color, qh),
                false if reframed => self.redraw(qh),
                false => {}
            }
            return;
        }
        match chosen.path {
            Some(path)
                if self.shown.as_ref() != Some(&path)
                    || (self.dynamic && self.shown_dark != chosen.dark) =>
            {
                if config::is_shader(&path) && self.awaits_shader(&path) {
                    return;
                }
                let nothing_shown = self.shown.is_none()
                    && self.shown_color.is_none()
                    && self.shown_drawn.is_none();
                if !self.show(&path, chosen.dark, qh) && nothing_shown {
                    self.show_color([0, 0, 0], qh);
                }
            }
            _ if reframed => {
                self.redraw(qh);
                self.sharpen(qh);
            }
            _ => {}
        }
    }

    fn awaits_shader(&mut self, path: &Path) -> bool {
        let source = path.to_owned();
        self.gpu
            .awaits(&Wanted::Shader(path.to_owned()), move |maker| {
                let shader = std::fs::read_to_string(source).map_err(|error| error.to_string());
                Made::Shader(shader.and_then(|shader| {
                    Glsl::new(&maker.device, &maker.queue, &shader)
                        .map_err(|error| error.to_string())
                }))
            })
    }

    fn draw_ready(&mut self, qh: &QueueHandle<App>) {
        for wallpaper in &mut self.wallpapers {
            wallpaper.draw(&mut self.gpu, qh);
        }
    }

    fn draw_due(&mut self, qh: &QueueHandle<App>) {
        let animated = self.animated();
        for wallpaper in &mut self.wallpapers {
            if wallpaper.due_in(animated) == Some(Duration::ZERO) {
                wallpaper.draw(&mut self.gpu, qh);
            }
        }
    }
}

fn mode_pixels(info: &OutputInfo) -> Option<(u32, u32)> {
    let mode = info.modes.iter().find(|mode| mode.current)?;
    let (width, height) = (mode.dimensions.0 as u32, mode.dimensions.1 as u32);
    Some(match info.transform {
        Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270 => {
            (height, width)
        }
        _ => (width, height),
    })
}

struct Pace {
    after_draw: Duration,
    after_frame: Duration,
}

fn pace(refresh: f32, frames_per_second: f32) -> Pace {
    let refreshes = (refresh / frames_per_second).round().max(1.0);
    let short_of = |part| Duration::from_secs_f32((refreshes - part) / refresh);
    Pace {
        after_draw: short_of(0.1),
        after_frame: short_of(0.9),
    }
}

fn output_refresh(info: Option<&OutputInfo>) -> f32 {
    info.and_then(|info| info.modes.iter().find(|mode| mode.current))
        .map(|mode| mode.refresh_rate as f32 / 1000.0)
        .filter(|refresh| *refresh > 0.0)
        .unwrap_or(UNKNOWN_REFRESH)
}

fn wallpaper_of<'a>(
    wallpapers: &'a mut [Wallpaper],
    surface: &WlSurface,
) -> Option<&'a mut Wallpaper> {
    wallpapers
        .iter_mut()
        .find(|wallpaper| wallpaper.layer.wl_surface() == surface)
}

fn top_luma(plane: &Plane<&[u8]>) -> f32 {
    let rows = (plane.height * 3 / 100).max(1) as usize;
    let (sum, count) = (0..rows)
        .flat_map(|row| {
            (0..plane.width as usize)
                .step_by(4)
                .map(move |x| row * plane.stride + x * 4)
        })
        .filter_map(|at| plane.data.get(at..at + 3))
        .fold((0.0, 0u32), |(sum, count), rgb| {
            let luma = 0.2126 * f32::from(rgb[0])
                + 0.7152 * f32::from(rgb[1])
                + 0.0722 * f32::from(rgb[2]);
            (sum + luma / 255.0, count + 1)
        });
    sum / count.max(1) as f32
}

fn sampled_rgba8(plane: &Plane<&[u8]>) -> Vec<u8> {
    let step = |length: u32| (length as usize / 256).max(1);
    (0..plane.height as usize)
        .step_by(step(plane.height))
        .flat_map(|row| {
            (0..plane.width as usize)
                .step_by(step(plane.width))
                .map(move |x| row * plane.stride + x * 4)
        })
        .filter_map(|at| plane.data.get(at..at + 3))
        .flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255])
        .collect()
}

struct Chosen {
    shuffle: Option<String>,
    path: Option<PathBuf>,
    color: Option<[u8; 3]>,
    drawn: Option<Drawn>,
    dark: bool,
    scale: WallpaperScale,
    crop: Option<[f32; 4]>,
    paused: bool,
    overlay: Choices,
}

fn chosen(fallback: Option<&Path>, spot: &WallpaperSpot) -> Chosen {
    let default = fallback.map(Path::to_owned);
    let selection = config::Wallpaper::load_with_default(spot, default.clone());
    let path = selection
        .picture
        .clone()
        .filter(|picture| picture.is_file())
        .or(default);
    let scheme_dark = config::appearance().scheme.is_dark();
    let dark = match selection.solar().is_some() || selection.ink().is_some() {
        true => scheme_dark,
        false => selection.dark(scheme_dark),
    };
    let options = selection.written_options(&selection.shader);
    let weather = selection.weather().cloned().unwrap_or_default();
    Chosen {
        color: selection.color.or(path.is_none().then_some([0, 0, 0])),
        path,
        drawn: selection
            .solar()
            .map(|solar| Drawn::Solar(Box::new(solar.clone())))
            .or_else(|| selection.ink().map(|ink| Drawn::Ink(ink.clone()))),
        dark,
        scale: selection.scale,
        crop: selection.crop,
        paused: selection.is_paused(),
        shuffle: selection.shuffle,
        overlay: Choices {
            weather,
            shader: selection.shader,
            snow: selection.snow,
            rain: selection.rain,
            black_hole: selection.black_hole,
            options,
        },
    }
}

fn make_all_thumbnails(maker: &Maker) {
    let selection = config::Wallpaper::load();
    let mut shown = selection.gallery();
    let own = config::Wallpaper::own_spots().into_iter();
    let spots = own.chain([WallpaperSpot::default()]);
    shown.extend(spots.filter_map(|spot| config::Wallpaper::load_on(&spot).picture));
    let shaders = shown.iter().filter(|file| config::is_shader(file));
    let wallpapers = shaders.map(|file| (file, false));
    let overlays = config::shaders();
    let mut made = false;
    for (shader, overlay) in wallpapers.chain(overlays.iter().map(|file| (file, true))) {
        match make_shader_thumbnail(maker, shader, overlay) {
            Ok(made_one) => made |= made_one,
            Err(error) => {
                tracing::warn!(file = %shader.display(), %error, "the shader has no thumbnail")
            }
        }
    }
    shown.extend(overlays);
    let collections = selection.collections.iter();
    let folders = collections.flat_map(|collection| &collection.folders);
    let mut folders = folders.chain(&selection.folders);
    make_thumbnails(shown, made, folders.all(|folder| folder.is_dir()));
}

fn make_shader_thumbnail(
    maker: &Maker,
    file: &Path,
    overlay: bool,
) -> Result<bool, Box<dyn Error>> {
    let Some(paths) = config::thumbnail_path(file, false)
        .zip(config::frame_path(file, false))
        .filter(|(small, frame)| !small.exists() || !frame.exists())
    else {
        return Ok(false);
    };
    let (width, height) = THUMBNAIL;
    let pixels = match overlay {
        true => {
            let [red, green, blue] = SHADER_THUMBNAIL.map(|part| (part * 255.0).round() as u8);
            let ground = RgbaImage::from_pixel(width, height, Rgba([red, green, blue, 255]));
            let ground = rgba_plane(ground.as_raw(), width, height);
            let shader = WallpaperShader::File(file.to_owned());
            maker.custom_snapshot(&shader, &ShaderOptions::new(), &ground)?
        }
        false => maker.shader_snapshot(&std::fs::read_to_string(file)?, THUMBNAIL)?,
    };
    let still = RgbaImage::from_raw(width, height, pixels).ok_or("the snapshot is short")?;
    store_pictures(&paths, &(still.clone(), still))?;
    Ok(true)
}

fn open_shader(gpu: &mut Gpu, path: &Path) -> Result<(), Box<dyn Error>> {
    let source = std::fs::read_to_string(path)?;
    gpu.set_shader(path, &source)?;
    gpu.workshop.keep(move |maker| {
        let (width, height) = THUMBNAIL;
        match maker.shader_snapshot(&source, THUMBNAIL) {
            Ok(seen) => remember_wallpaper(&rgba_plane(&seen, width, height)),
            Err(error) => {
                tracing::warn!(%error, "the menu bar ink and the window tint keep their last values")
            }
        }
    });
    Ok(())
}

fn make_thumbnails(shown: Vec<PathBuf>, mut made: bool, all_listed: bool) {
    let spawned = std::thread::Builder::new()
        .name("wallpaper thumbnails".into())
        .spawn(move || {
            let _pass = ONE_PASS_AT_A_TIME.lock();
            for file in shown.iter().filter(|file| !config::is_shader(file)) {
                match make_thumbnail(file) {
                    Ok(made_one) => made |= made_one,
                    Err(error) => {
                        tracing::warn!(file = %file.display(), %error, "the wallpaper has no thumbnail")
                    }
                }
            }
            if made
                && let Some(path) = config::thumbnails_made_path()
                && let Err(error) = ctappearance::replace_file(&path, b"", 0o644)
            {
                tracing::warn!(%error, "Settings shows the new thumbnails when it opens again");
            }
            let made_path = config::thumbnails_made_path().filter(|_| all_listed);
            if let Some(folder) = made_path.as_deref().and_then(Path::parent)
                && let Err(error) = thumbnails::forget_others(folder, &shown)
            {
                tracing::warn!(%error, "thumbnails of wallpapers that are gone stay on the disk");
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "the wallpapers get no thumbnails");
    }
}

fn make_thumbnail(file: &Path) -> Result<bool, Box<dyn Error>> {
    let paths = |dark| config::thumbnail_path(file, dark).zip(config::frame_path(file, dark));
    let Some(light) = paths(false).filter(|(small, frame)| !small.exists() || !frame.exists())
    else {
        return Ok(false);
    };
    let still = with_still(file, false, |plane, dynamic| Ok((pictures(plane), dynamic)))?;
    let shown = match still {
        Some((shown, dynamic)) => {
            if let Some(dark) = paths(true).filter(|_| dynamic)
                && let Some(dark_shown) = with_still(file, true, |plane, _| Ok(pictures(plane)))?
            {
                store_pictures(&dark, &dark_shown)?;
            }
            shown
        }
        None => {
            let mut player = Player::open(file)?;
            let frame = player
                .next_frame()?
                .ok_or("the video has no frame")?
                .into_cpu()?;
            let height = player.video().height as usize;
            let color = player
                .video()
                .colour
                .map_or_else(|| YuvColour::guess(height), |colour| colour.yuv(height));
            let (rgba, width, height) = video_rgba(&frame, color);
            pictures(&rgba_plane(&rgba, width, height))
        }
    };
    store_pictures(&light, &shown)?;
    Ok(true)
}

fn pictures(plane: &Plane<&[u8]>) -> (RgbaImage, RgbaImage) {
    (thumbnail(plane), miniature(plane))
}

fn store_pictures(
    (small_path, frame_path): &(PathBuf, PathBuf),
    (small, frame): &(RgbaImage, RgbaImage),
) -> Result<(), Box<dyn Error>> {
    store_png(small_path, small)?;
    store_png(frame_path, frame)
}

fn own_spot() -> WallpaperSpot {
    WallpaperSpot {
        desktop: std::env::var(OWN_DESKTOP)
            .ok()
            .and_then(|desktop| desktop.parse().ok()),
        display: std::env::var(OWN_DISPLAY).ok(),
        on_lock: std::env::var_os(OWN_ON_LOCK).is_some(),
    }
}

fn remembers(spot: &WallpaperSpot) -> bool {
    WallpaperSpot::main_display().chosen() == *spot
}

static WALLPAPER_LIGHT: AtomicU32 = AtomicU32::new(packed(config::HOLE_LIGHT));

const fn packed([red, green, blue]: [u8; 3]) -> u32 {
    u32::from_be_bytes([0, red, green, blue])
}

fn wallpaper_light() -> [u8; 3] {
    let [_, light @ ..] = WALLPAPER_LIGHT.load(Ordering::Relaxed).to_be_bytes();
    light
}

fn remember_wallpaper(plane: &Plane<&[u8]>) {
    let light = config::hole_light(&sampled_rgba8(plane));
    WALLPAPER_LIGHT.store(packed(light), Ordering::Relaxed);
    if !remembers(&own_spot()) {
        return;
    }
    if let Err(error) = store_miniature(plane) {
        tracing::warn!(%error, "Settings keeps the last miniature of the wallpaper");
    }
    remember_colors(plane);
}

fn remember_colors(plane: &Plane<&[u8]>) {
    let dominant = ctappearance::backdrop::dominant_from_pixels(&sampled_rgba8(plane));
    if let Err(error) = ctappearance::store_wallpaper_state(top_luma(plane), dominant) {
        tracing::warn!(%error, "the menu bar ink and the window tint keep their last values: the wallpaper state was not written");
    }
}

fn remember_under_shader(
    maker: &Maker,
    shader: &WallpaperShader,
    options: &ShaderOptions,
    miniature: &Path,
) -> Result<(), Box<dyn Error>> {
    let (width, height) = THUMBNAIL;
    let ground = image::open(miniature)?.into_rgba8();
    let ground = thumbnail(&rgba_plane(
        ground.as_raw(),
        ground.width(),
        ground.height(),
    ));
    let ground = rgba_plane(ground.as_raw(), width, height);
    let seen = maker.custom_snapshot(shader, options, &ground).ok();
    remember_colors(&rgba_plane(
        seen.as_deref().unwrap_or(ground.data),
        width,
        height,
    ));
    Ok(())
}

fn miniature(plane: &Plane<&[u8]>) -> RgbaImage {
    let width = MINIATURE_WIDTH.min(plane.width.max(1));
    let height =
        (u64::from(plane.height) * u64::from(width) / u64::from(plane.width.max(1))).max(1) as u32;
    resampled(plane, (0, 0, plane.width, plane.height), (width, height))
}

fn thumbnail(plane: &Plane<&[u8]>) -> RgbaImage {
    let (width, height) = (u64::from(plane.width), u64::from(plane.height));
    let (wide, high) = (u64::from(THUMBNAIL.0), u64::from(THUMBNAIL.1));
    let (shown_width, shown_height) = if width * high > height * wide {
        (height * wide / high, height)
    } else {
        (width, width * high / wide)
    };
    let window = (
        ((width - shown_width) / 2) as u32,
        ((height - shown_height) / 2) as u32,
        shown_width.max(1) as u32,
        shown_height.max(1) as u32,
    );
    resampled(plane, window, THUMBNAIL)
}

fn resampled(
    plane: &Plane<&[u8]>,
    (left, top, width, height): (u32, u32, u32, u32),
    size: (u32, u32),
) -> RgbaImage {
    RgbaImage::from_fn(size.0, size.1, |x, y| {
        let source_x =
            left as usize + (u64::from(x) * u64::from(width) / u64::from(size.0)) as usize;
        let source_y =
            top as usize + (u64::from(y) * u64::from(height) / u64::from(size.1)) as usize;
        let at = source_y * plane.stride + source_x * 4;
        match plane.data.get(at..at + 3) {
            Some(rgb) => Rgba([rgb[0], rgb[1], rgb[2], 255]),
            None => Rgba([0, 0, 0, 255]),
        }
    })
}

fn store_miniature(plane: &Plane<&[u8]>) -> Result<(), Box<dyn Error>> {
    let path = config::wallpaper_miniature_path().ok_or("XDG_RUNTIME_DIR is not set")?;
    store_png(&path, &miniature(plane))
}

fn store_png(path: &Path, image: &RgbaImage) -> Result<(), Box<dyn Error>> {
    if let Some(folder) = path.parent() {
        ctappearance::create_private_dir(folder)?;
    }
    let mut png = Vec::new();
    image.write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)?;
    ctappearance::replace_file(path, &png, 0o644)?;
    Ok(())
}

fn store_scene(
    pixels: Vec<u8>,
    (width, height): (u32, u32),
    display: Option<String>,
) -> Result<(), Box<dyn Error>> {
    let picture = RgbaImage::from_raw(width, height, pixels).ok_or("the picture is short")?;
    let picture = DynamicImage::from(picture).into_rgb8();
    let Moment {
        date,
        time,
        evening,
    } = Moment::now();
    let name = tr!("scene", date = date, time = time, evening = evening);
    let name = match display {
        Some(display) => format!("{name} ({})", display.replace('/', "-")),
        None => name,
    };
    let folder = config::user_folder("DESKTOP", "Desktop").ok_or("there is no home folder")?;
    let (file, _) = config::create_named(&folder, &name, "png")?;
    picture.write_to(&mut BufWriter::new(file), ImageFormat::Png)?;
    Ok(())
}

fn with_still<T>(
    path: &Path,
    dark: bool,
    use_plane: impl FnOnce(&Plane<&[u8]>, bool) -> Result<T, Box<dyn Error>>,
) -> Result<Option<T>, Box<dyn Error>> {
    let heif = path.extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("heic") || extension.eq_ignore_ascii_case("heif")
    });
    if heif {
        let context = HeifContext::read_from_file(&path.to_string_lossy())?;
        let primary = context.primary_image_handle()?;
        let mut metadata = [0; 8];
        let count = primary.metadata_block_ids(&mut metadata, b"mime");
        let indexes = metadata[..count]
            .iter()
            .filter_map(|&id| primary.metadata(id).ok())
            .find_map(|xmp| dynamic::appearance_indexes(&xmp));
        let handle = match indexes {
            Some((light, dark_index)) => {
                let shown = if dark { dark_index } else { light };
                let id = *context
                    .image_ids()
                    .get(shown)
                    .ok_or("the dynamic picture has no image for this appearance")?;
                context.image_handle(id)?
            }
            None => primary,
        };
        Limits::default().reserve(u64::from(handle.width()) * u64::from(handle.height()) * 4)?;
        let image = LibHeif::new().decode(&handle, ColorSpace::Rgb(RgbChroma::Rgba), None)?;
        let plane = image.planes().interleaved.ok_or("no RGBA plane")?;
        return use_plane(&plane, indexes.is_some()).map(Some);
    }
    let raster = path.extension().is_some_and(|extension| {
        ["png", "jpg", "jpeg"]
            .iter()
            .any(|name| extension.eq_ignore_ascii_case(name))
    });
    if !raster {
        return Ok(None);
    }
    let mut decoder = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;
    Limits::default().reserve(decoder.total_bytes())?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    let image = image.into_rgba8();
    let (width, height) = image.dimensions();
    use_plane(&rgba_plane(image.as_raw(), width, height), false).map(Some)
}

fn reduction((width, height): (u32, u32), displays: &[(u32, u32)]) -> u32 {
    displays
        .iter()
        .filter_map(|&(wide, high)| Some(width.checked_div(wide)?.min(height.checked_div(high)?)))
        .min()
        .unwrap_or(1)
        .max(1)
}

fn reduced(plane: &Plane<&[u8]>, by: u32) -> RgbaImage {
    let (step, row) = (by as usize, by as usize * 4);
    RgbaImage::from_fn(plane.width / by, plane.height / by, |x, y| {
        let mut sums = [0; 4];
        for line in 0..step {
            let at = (y as usize * step + line) * plane.stride + x as usize * row;
            for pixel in plane.data[at..at + row].as_chunks::<4>().0 {
                for (sum, &part) in sums.iter_mut().zip(pixel) {
                    *sum += u32::from(part);
                }
            }
        }
        Rgba(sums.map(|sum| ((sum + by * by / 2) / (by * by)) as u8))
    })
}

fn rgba_plane(data: &[u8], width: u32, height: u32) -> Plane<&[u8]> {
    Plane {
        data,
        width,
        height,
        stride: width as usize * 4,
        bits_per_pixel: 32,
        storage_bits_per_pixel: 32,
    }
}

fn open<T>(
    path: &Path,
    dark: bool,
    use_picture: impl FnOnce(Picture) -> Result<T, Box<dyn Error>>,
) -> Result<(T, Option<Video>, bool), Box<dyn Error>> {
    let mut use_picture = Some(use_picture);
    let still = with_still(path, dark, |plane, dynamic| {
        let use_picture = use_picture.take().ok_or("the picture was already used")?;
        let shown = use_picture(Picture::Still(plane))?;
        remember_wallpaper(plane);
        Ok((shown, dynamic))
    })?;
    if let Some((shown, dynamic)) = still {
        return Ok((shown, None, dynamic));
    }
    let use_picture = use_picture.ok_or("the picture was already used")?;
    let mut player = Player::open(path)?;
    let first = player.next_frame()?.ok_or("the video has no frame")?;
    let video = player.video();
    let height = video.height as usize;
    let color = video
        .colour
        .map_or_else(|| YuvColour::guess(height), |colour| colour.yuv(height));
    let (frame, video) = match player.next_frame()? {
        Some(second) => {
            let clock = Clock::new(LATE_FRAME_LIMIT);
            (second, Some(Video { player, clock }))
        }
        None => (first, None),
    };
    let frame = frame.into_cpu()?;
    let shown = use_picture(Picture::Video {
        frame: &frame,
        color,
    })?;
    let (rgba, width, height) = video_rgba(&frame, color);
    remember_wallpaper(&rgba_plane(&rgba, width, height));
    Ok((shown, video, false))
}

fn main() -> Result<(), Box<dyn Error>> {
    config::follow_logs_setting();
    tracing_subscriber::fmt()
        .finish()
        .with("info,ferricast=warn".parse::<Targets>()?)
        .init();
    BackendSelection::set_override(
        CodecTarget::decode(Codec::H264),
        Some(AutoSelect::default().into()),
    );
    let fallback = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(config::default_wallpaper);
    let (finished, finishing) = channel::channel();
    let gpu = Gpu::new(Picture::Still(&rgba_plane(&[0, 0, 0, 255], 1, 1)), finished)?;
    let spot = own_spot();
    let shared = spot == WallpaperSpot::default();
    if shared {
        gpu.workshop.keep(|maker| {
            make_all_thumbnails(maker);
            drawn::make_thumbnails(maker);
        });
        gpu.workshop.settle();
    }
    let (heard, received) = channel::channel();
    let mut event_loop = EventLoop::try_new()?;
    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init(&connection)?;
    let qh = queue.handle();
    let shapes = globals.bind(&qh, 1..=1, NoEvents).ok();
    let seat = globals.bind(&qh, 5..=7, Explores).ok();
    let seat = seat.map(|seat| Seat::new(seat, shapes));
    let mut app = App {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &qh),
        compositor: CompositorState::bind(&globals, &qh)?,
        layer_shell: LayerShell::bind(&globals, &qh)?,
        viewporter: globals.bind(&qh, 1..=1, NoEvents)?,
        gpu,
        video: None,
        motion_reduced: config::appearance().reduced_motion,
        paused: false,
        fallback,
        shown: None,
        shown_reduced: None,
        shown_dark: false,
        shown_color: None,
        shown_drawn: None,
        notices: Notices::new(heard, solar::own_earth()),
        options: ShaderOptions::new(),
        remembered: Remembered::default(),
        still_due: Instant::now(),
        on_battery: false,
        most_detail: power::most_detail(false),
        dynamic: false,
        shuffle: None,
        wallpapers: Vec::new(),
        spot,
        remembering: false,
        covered: false,
        connection: connection.clone(),
        timers: event_loop.handle(),
        window_style: globals.bind(&qh, 5..=5, NoEvents).ok(),
        backdrops: globals.bind(&qh, 3..=3, NoEvents).ok(),
        own_spots: Vec::new(),
        leaving: false,
        scene_saved: None,
        seat,
        explorer: None,
        parent: None,
    };
    follow_preferences(&event_loop.handle(), qh.clone())?;
    queue.roundtrip(&mut app)?;
    app.select(&qh);
    WaylandSource::new(connection, queue)
        .insert(event_loop.handle())
        .map_err(|error| error.error)?;
    event_loop
        .handle()
        .insert_source(received, |event, _, app: &mut App| {
            if let (Event::Msg(heard), Some(scene)) = (event, &mut app.gpu.solar) {
                app.notices.hear(heard, &mut scene.solar.universe);
            }
        })
        .map_err(|error| error.error)?;
    let finished_qh = qh.clone();
    event_loop
        .handle()
        .insert_source(finishing, move |event, _, app: &mut App| {
            match event {
                Event::Msg(Finished::Made(wanted, format, made)) => {
                    app.gpu.receive(wanted, format, made);
                }
                Event::Msg(Finished::Kept) => {}
                Event::Closed => return,
            }
            app.select(&finished_qh);
            app.gpu.workshop.discard_unused();
        })
        .map_err(|error| error.error)?;
    if !shared {
        let parent = std::io::stdin().as_fd().try_clone_to_owned()?;
        let parent = UnixStream::from(parent);
        app.parent = Some(parent.try_clone()?);
        event_loop
            .handle()
            .insert_source(
                Generic::new(parent, Interest::READ, Mode::Level),
                |_, parent, app: &mut App| {
                    if !matches!((&**parent).read(&mut [0]), Ok(1)) {
                        std::process::exit(0);
                    }
                    app.save_scene();
                    Ok(PostAction::Continue)
                },
            )
            .map_err(|error| error.error)?;
    }
    let (requests, received) = channel::channel();
    let _portal = shared
        .then(|| portal::serve(requests))
        .transpose()
        .inspect_err(|error| tracing::warn!(%error, "no wallpaper portal"));
    let portal_qh = qh.clone();
    event_loop
        .handle()
        .insert_source(received, move |event, _, app: &mut App| {
            let (path, shown) = match event {
                Event::Msg(Request::Show(path, shown)) => (path, shown),
                Event::Msg(Request::SaveScene) => return app.save_scene(),
                Event::Closed => return,
            };
            let dark = chosen(None, &WallpaperSpot::default()).dark;
            let stored = app.show(&path, dark, &portal_qh)
                && config::Wallpaper::store_picture(&WallpaperSpot::default(), &path)
                    .inspect_err(
                        |error| tracing::warn!(%error, "the wallpaper is shown but not kept"),
                    )
                    .is_ok();
            let _ = shown.send(stored);
        })
        .map_err(|error| error.error)?;
    let (changes, received) = channel::channel();
    event_loop
        .handle()
        .insert_source(received, |event, _, app: &mut App| {
            if let Event::Msg(on_battery) = event {
                app.on_battery = on_battery;
                app.most_detail = power::most_detail(on_battery);
            }
        })
        .map_err(|error| error.error)?;
    power::follow(changes);
    let shuffle_qh = qh.clone();
    event_loop
        .handle()
        .insert_source(
            Timer::from_duration(SHUFFLE_CHECK),
            move |_, _, app: &mut App| {
                app.shuffle_when_due(&shuffle_qh);
                app.remember_shader(true);
                TimeoutAction::ToDuration(SHUFFLE_CHECK)
            },
        )
        .map_err(|error| error.error)?;
    loop {
        app.tell_parent();
        event_loop.dispatch(app.next_draw(), &mut app)?;
        app.follow_transitions(&qh);
        if app.next_draw() == Some(Duration::ZERO) {
            app.next_frame();
            event_loop.dispatch(Duration::ZERO, &mut app)?;
            app.draw_due(&qh);
            if let Some(scene) = &mut app.gpu.solar {
                app.notices.follow(&mut scene.solar.universe);
            }
        }
    }
}

fn follow_preferences(
    event_loop: &LoopHandle<'static, App>,
    qh: QueueHandle<App>,
) -> Result<(), Box<dyn Error>> {
    let mut dark = config::appearance().scheme.is_dark();
    let timers = event_loop.clone();
    event_loop.insert_source(
        config::changes(),
        move |event, _, app: &mut App| match event {
            Event::Msg(Change::Keys { domain, .. }) if domain == SELECTION_DOMAIN => {
                app.select(&qh);
                if app.is_shared() {
                    app.still_due = Instant::now() + STILL_QUIET;
                    let quiet = Timer::from_duration(STILL_QUIET);
                    let waiting = timers.insert_source(quiet, |_, _, app: &mut App| {
                        if app.still_due <= Instant::now() {
                            let shown = app.shown_drawn.clone();
                            app.gpu.workshop.keep(move |maker| {
                                make_all_thumbnails(maker);
                                drawn::make_thumbnails(maker);
                                if let Some((drawn, dark)) = shown {
                                    drawn.remember(maker, dark);
                                }
                            });
                            app.remember_shader(true);
                        }
                        TimeoutAction::Drop
                    });
                    if let Err(error) = waiting {
                        tracing::warn!(error = %error.error, "the animated wallpapers keep their last thumbnails");
                    }
                }
            }
            Event::Msg(Change::Keys { domain, .. }) if domain == ENERGY_DOMAIN => {
                app.most_detail = power::most_detail(app.on_battery);
            }
            Event::Msg(Change::Keys { domain, .. }) if domain == DISPLAYS_DOMAIN => {
                app.tell_displays();
                app.select(&qh);
            }
            Event::Msg(Change::Appearance(appearance)) => {
                let now_dark = appearance.config.color_scheme.is_dark();
                app.restyle(now_dark != dark, &qh);
                dark = now_dark;
            }
            _ => {}
        },
    )?;
    Ok(())
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: WlOutput) {
        self.follow_outputs(qh);
    }

    fn update_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, output: WlOutput) {
        self.follow_outputs(qh);
        let info = self.outputs.info(&output);
        let Some(wallpaper) = self
            .wallpapers
            .iter_mut()
            .find(|wallpaper| wallpaper.output == output)
        else {
            return;
        };
        wallpaper.pixels = info.as_ref().and_then(mode_pixels);
        wallpaper.refresh = output_refresh(info.as_ref());
        if wallpaper.stale() {
            wallpaper.draw(&mut self.gpu, qh);
        }
        self.tell_displays();
        self.sharpen(qh);
    }

    fn output_destroyed(&mut self, _: &Connection, qh: &QueueHandle<Self>, output: WlOutput) {
        self.wallpapers
            .retain(|wallpaper| wallpaper.output != output);
        self.tell_displays();
        let qh = qh.clone();
        self.timers
            .insert_idle(move |app: &mut App| app.follow_outputs(&qh));
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        self.wallpapers
            .retain(|wallpaper| wallpaper.layer.wl_surface() != layer.wl_surface());
    }

    fn configure(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        let Some(wallpaper) = wallpaper_of(&mut self.wallpapers, layer.wl_surface()) else {
            return;
        };
        let is_new = !wallpaper.configured();
        wallpaper.size = configure.new_size;
        if self.ink_awaits_displays() {
            return;
        }
        self.tell_displays();
        let whole_ink = is_new && self.gpu.ink.is_some();
        for wallpaper in &mut self.wallpapers {
            if whole_ink || wallpaper.layer.wl_surface() == layer.wl_surface() {
                wallpaper.draw(&mut self.gpu, qh);
            }
        }
        self.sharpen(qh);
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: i32,
    ) {
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, surface: &WlSurface, _: u32) {
        let Some(wallpaper) = wallpaper_of(&mut self.wallpapers, surface) else {
            return;
        };
        wallpaper.awaiting_frame = false;
        wallpaper.choose_detail(self.gpu.detail(), self.most_detail);
        let calm = self.video.is_none() && !self.gpu.blustery(&wallpaper.above);
        wallpaper.rested_at = match calm {
            true => wallpaper
                .rested_at
                .max(Instant::now() + wallpaper.pace(self.gpu.travels()).after_frame),
            false => Instant::now(),
        };
        if wallpaper.stale() {
            wallpaper.draw(&mut self.gpu, qh);
        }
    }

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
}

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![OutputState];
}

struct NoEvents;

impl<I: Proxy> Dispatch2<I, App> for NoEvents {
    fn event(&self, _: &mut App, _: &I, _: I::Event, _: &Connection, _: &QueueHandle<App>) {}
}

struct Follows(WlSurface);

impl Dispatch2<LimitlessBackdropV1, App> for Follows {
    fn event(
        &self,
        app: &mut App,
        _: &LimitlessBackdropV1,
        event: BackdropEvent,
        _: &Connection,
        _: &QueueHandle<App>,
    ) {
        let Some(wallpaper) = wallpaper_of(&mut app.wallpapers, &self.0) else {
            return;
        };
        match event {
            BackdropEvent::Frames { space, frames } => {
                wallpaper.above.read_frames(space, &frames);
                wallpaper.stirred = true;
            }
            BackdropEvent::Pointer { x, y } => {
                wallpaper.above.pointer = Some([x as f32, y as f32]);
                wallpaper.stirred |= app.gpu.follows_pointer();
            }
            _ => {}
        }
    }
}

delegate_registry!(App);
delegate_dispatch2!(App);

#[cfg(test)]
mod pace_and_size_tests {
    use super::*;

    #[test]
    fn a_calm_wallpaper_draws_on_the_refresh_nearest_to_thirty_a_second() {
        for (rate, refreshes) in [
            (24.0, 1.0),
            (60.0, 2.0),
            (59.94, 2.0),
            (120.0, 4.0),
            (144.0, 5.0),
        ] {
            let pace = pace(rate, CALM_FRAMES_PER_SECOND);
            let drawn = pace.after_draw.as_secs_f32() * rate;
            let shown = pace.after_frame.as_secs_f32() * rate;
            assert!(refreshes - 1.0 < shown && shown < drawn && drawn < refreshes);
        }
        let low = pace(60.0, LOW_FRAMES_PER_SECOND).after_draw.as_secs_f32() * 60.0;
        assert!(2.0 < low && low < 3.0);
    }

    #[test]
    fn a_picture_shrinks_by_whole_pixels_and_still_covers_the_largest_display() {
        let (laptop, desk) = ((1920, 1080), (3840, 2160));
        assert_eq!(reduction((6016, 6016), &[laptop]), 3);
        assert_eq!(reduction((6016, 6016), &[laptop, desk]), 1);
        assert_eq!(reduction((3840, 2100), &[laptop]), 1);
        assert_eq!(reduction((6016, 6016), &[]), 1);
        assert_eq!(reduction((6016, 6016), &[(0, 0)]), 1);
    }

    #[test]
    fn a_reduced_picture_averages_each_block_and_skips_the_padding_of_its_rows() {
        let data = [
            [0, 0, 0, 255],
            [100, 0, 0, 255],
            [8, 8, 8, 255],
            [9, 9, 9, 9],
            [0, 40, 0, 255],
            [100, 40, 0, 255],
            [8, 8, 8, 255],
            [9, 9, 9, 9],
        ];
        let plane = Plane {
            stride: 16,
            ..rgba_plane(data.as_flattened(), 3, 2)
        };
        let small = reduced(&plane, 2);
        assert_eq!(small.dimensions(), (1, 1));
        assert_eq!(small.get_pixel(0, 0).0, [50, 20, 0, 255]);
    }
}

#[cfg(test)]
mod bar_luma_tests {
    use super::*;

    #[test]
    fn the_bar_luma_reads_only_the_top_rows() {
        let (width, height) = (8, 100);
        let mut data = vec![0u8; width * height * 4];
        data[..width * 3 * 4].fill(255);
        assert!((top_luma(&rgba_plane(&data, width as u32, height as u32)) - 1.0).abs() < 1e-3);
        data[..width * 3 * 4].fill(0);
        assert_eq!(
            top_luma(&rgba_plane(&data, width as u32, height as u32)),
            0.0
        );
    }

    #[test]
    fn the_dominant_sample_is_small_and_opaque_whatever_the_picture() {
        let (width, height) = (1024, 600);
        let data = vec![9u8; width * height * 4];
        let sample = sampled_rgba8(&rgba_plane(&data, width as u32, height as u32));
        assert_eq!(sample.len() / 4, 256 * 300);
        assert!(sample.chunks(4).all(|pixel| pixel == [9, 9, 9, 255]));
    }

    #[test]
    fn the_miniature_keeps_the_pictures_shape_at_most_miniature_width_wide() {
        let data = vec![7u8; 1600 * 900 * 4];
        let small = miniature(&rgba_plane(&data, 1600, 900));
        assert_eq!(
            small.dimensions(),
            (MINIATURE_WIDTH, MINIATURE_WIDTH * 9 / 16)
        );
        assert!(small.pixels().all(|pixel| pixel.0 == [7, 7, 7, 255]));
        assert_eq!(
            miniature(&rgba_plane(&[1, 2, 3, 4], 1, 1)).dimensions(),
            (1, 1)
        );
    }

    #[test]
    fn a_thumbnail_is_the_middle_of_the_picture_at_the_thumbnails_shape() {
        let mut data = vec![0u8; 1600 * 900 * 4];
        for row in data.chunks_mut(1600 * 4) {
            row[..80 * 4].fill(255);
        }
        let small = thumbnail(&rgba_plane(&data, 1600, 900));
        assert_eq!(small.dimensions(), THUMBNAIL);
        assert!(small.pixels().all(|pixel| pixel.0 == [0, 0, 0, 255]));
        let single = thumbnail(&rgba_plane(&[1, 2, 3, 4], 1, 1));
        assert_eq!(single.get_pixel(0, 0).0, [1, 2, 3, 255]);
    }
}
