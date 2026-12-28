use std::cell::LazyCell;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use smithay::backend::renderer::gles::{GlesError, GlesMapping, GlesRenderer, GlesTexture};
use smithay::backend::renderer::utils::draw_render_elements;
use smithay::backend::renderer::{Bind, Color32F, ExportMem, Frame, Offscreen, Renderer, Texture};
use smithay::desktop::{Space, layer_map_for_output};
use smithay::output::Output;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{DisplayHandle, Resource};
use smithay::utils::{Logical, Physical, Point, Rectangle, Size, Transform};

use super::wallpapers;
use crate::displays::output_geometry;
use crate::protocols::focus::send_wallpaper;
use crate::spring::REDUCED_MOTION;
use crate::state::State;
use crate::windows::frame::Window;
use crate::workspaces::full_screen::desktop_of;

const POINTS_PER_TEXEL: i32 = 32;
const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);
const RESTLESS_SAMPLES: u8 = 3;
const BEHIND_PATH: &str = "/org/malaysia/WindowTint";
const BEHIND_INTERFACE: &str = "org.malaysia.WindowTint1";

pub struct Sample {
    origin: Point<i32, Logical>,
    width: i32,
    height: i32,
    rgba: Vec<u8>,
    taken: Instant,
    resample_timed: bool,
    tinted: Vec<Tinted>,
    stepped: Duration,
    following: bool,
    restless: u8,
}

#[derive(Default)]
pub struct Reading {
    texture: Option<GlesTexture>,
    mapping: Option<GlesMapping>,
    origin: Point<i32, Logical>,
    restless: u8,
}

#[derive(Debug, PartialEq)]
enum Look {
    Keep,
    Read,
    Renew,
}

fn look(changed: bool, fresh: bool, restless: bool) -> Look {
    match (fresh, changed, restless) {
        (true, ..) | (false, false, false) => Look::Keep,
        (false, true, true) => Look::Renew,
        (false, true, false) | (false, false, true) => Look::Read,
    }
}

struct Tinted {
    window: Window,
    frame: Option<Rectangle<i32, Logical>>,
    target: Option<u32>,
    shown: Option<[f32; 3]>,
}

fn channels(rgb: u32) -> [f32; 3] {
    let [_, red, green, blue] = rgb.to_be_bytes();
    [red, green, blue].map(f32::from)
}

fn packed(shown: [f32; 3]) -> u32 {
    let [red, green, blue] = shown.map(|channel| channel.round() as u32);
    red << 16 | green << 8 | blue
}

fn follow(shown: [f32; 3], target: [f32; 3], elapsed: Duration) -> [f32; 3] {
    let pace = Duration::from_millis(ctdesign::DURATION_FAST_MS);
    let left = (-elapsed.as_secs_f32() / pace.as_secs_f32()).exp();
    std::array::from_fn(|channel| target[channel] + (shown[channel] - target[channel]) * left)
}

fn publish_behind(
    bus: &Option<zbus::blocking::Connection>,
    display: &DisplayHandle,
    surface: &WlSurface,
    rgb: u32,
) {
    let pid = surface
        .client()
        .and_then(|client| client.get_credentials(display).ok())
        .map(|credentials| credentials.pid as u32);
    let (Some(bus), Some(pid)) = (bus, pid) else {
        return;
    };
    if let Err(error) = bus.emit_signal(
        None::<zbus::names::BusName>,
        BEHIND_PATH,
        BEHIND_INTERFACE,
        "Behind",
        &(pid, rgb),
    ) {
        tracing::warn!(%error, "the wallpaper behind a window was not published");
    }
}

fn texels(points: i32) -> i32 {
    (points + POINTS_PER_TEXEL - 1) / POINTS_PER_TEXEL
}

fn average(rgba: &[u8], width: i32, height: i32, frame: Rectangle<i32, Logical>) -> Option<u32> {
    let left = frame.loc.x.div_euclid(POINTS_PER_TEXEL).clamp(0, width);
    let top = frame.loc.y.div_euclid(POINTS_PER_TEXEL).clamp(0, height);
    let right = texels(frame.loc.x + frame.size.w).clamp(left, width);
    let bottom = texels(frame.loc.y + frame.size.h).clamp(top, height);
    let mut count = 0;
    let mut sums = [0u32; 3];
    for row in top..bottom {
        let start = ((row * width + left) * 4) as usize;
        let end = ((row * width + right) * 4) as usize;
        for texel in rgba[start..end].as_chunks::<4>().0 {
            if texel[3] == 0 {
                continue;
            }
            count += 1;
            for (sum, &channel) in sums.iter_mut().zip(texel) {
                *sum += u32::from(channel);
            }
        }
    }
    if count == 0 {
        return None;
    }
    let [red, green, blue] = sums.map(|sum| (sum + count / 2) / count);
    Some(red << 16 | green << 8 | blue)
}

fn read<'a>(
    renderer: &mut GlesRenderer,
    displays: impl Iterator<Item = &'a Output>,
    all: Rectangle<i32, Logical>,
    desktop: Option<u32>,
    kept: &mut Option<GlesTexture>,
) -> Result<Option<GlesMapping>, GlesError> {
    let scale = 1.0 / f64::from(POINTS_PER_TEXEL);
    let mut elements: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = Vec::new();
    for display in displays {
        let layers = layer_map_for_output(display);
        let origin = output_geometry(display).loc - all.loc;
        for (surface, geometry) in wallpapers(&layers, desktop) {
            let location: Point<i32, Physical> =
                (origin + geometry.loc).to_physical_precise_round(scale);
            elements.extend(render_elements_from_surface_tree(
                renderer,
                surface,
                location,
                scale,
                1.0,
                Kind::Unspecified,
            ));
        }
    }
    if elements.is_empty() {
        return Ok(None);
    }
    let (width, height) = (texels(all.size.w), texels(all.size.h));
    let texture = match kept
        .take()
        .filter(|kept| kept.size() == Size::from((width, height)))
    {
        Some(texture) => texture,
        None => renderer.create_buffer(Fourcc::Abgr8888, Size::from((width, height)))?,
    };
    let texture = kept.insert(texture);
    let mut framebuffer = renderer.bind(texture)?;
    let whole = Rectangle::from_size(Size::from((width, height)));
    let mut frame = renderer.render(
        &mut framebuffer,
        Size::from((width, height)),
        Transform::Normal,
    )?;
    frame.clear(Color32F::TRANSPARENT, &[whole])?;
    draw_render_elements::<GlesRenderer, _, _>(&mut frame, scale, &elements, &[whole])?;
    drop(frame.finish()?);
    renderer
        .copy_framebuffer(
            &framebuffer,
            Rectangle::from_size(Size::from((width, height))),
            Fourcc::Abgr8888,
        )
        .map(Some)
}

fn sample(renderer: &mut GlesRenderer, mapping: &GlesMapping) -> Result<Sample, GlesError> {
    let size = mapping.size();
    Ok(Sample {
        origin: Point::default(),
        width: size.w,
        height: size.h,
        rgba: renderer.map_texture(mapping)?.to_vec(),
        taken: Instant::now(),
        resample_timed: false,
        tinted: Vec::new(),
        stepped: Duration::ZERO,
        following: false,
        restless: 0,
    })
}

impl State {
    pub fn tint_windows(&mut self, now: Duration) {
        self.follow_shown_desktop();
        if !self.windows_tinted {
            self.wallpaper_sample = None;
            self.wallpaper_reading.mapping = None;
            return;
        }
        if let Some(mapping) = self.wallpaper_reading.mapping.take() {
            match sample(self.backend.renderer(), &mapping) {
                Ok(sample) => {
                    let stale = self.wallpaper_sample.take();
                    let mut tinted = stale.map_or_else(Vec::new, |stale| stale.tinted);
                    tinted.iter_mut().for_each(|tinted| tinted.frame = None);
                    self.wallpaper_sample = Some(Sample {
                        tinted,
                        origin: self.wallpaper_reading.origin,
                        restless: self.wallpaper_reading.restless,
                        ..sample
                    });
                }
                Err(error) => tracing::warn!(%error, "wallpaper sample failed"),
            }
        }
        let (fresh, restless, changed_while_fresh) =
            self.wallpaper_sample
                .as_ref()
                .map_or((false, 0, false), |sample| {
                    (
                        sample.taken.elapsed() < SAMPLE_INTERVAL,
                        sample.restless,
                        sample.resample_timed,
                    )
                });
        let changed = self.wallpaper_changed;
        match look(changed, fresh, restless >= RESTLESS_SAMPLES) {
            Look::Keep => {}
            Look::Renew => {
                self.wallpaper_changed = false;
                if let Some(sample) = &mut self.wallpaper_sample {
                    sample.taken = Instant::now();
                    sample.resample_timed = false;
                    sample
                        .tinted
                        .iter_mut()
                        .for_each(|tinted| tinted.frame = None);
                }
            }
            Look::Read => {
                self.wallpaper_changed = false;
                let mirrors = &self.mirrors;
                let displays = self
                    .frames
                    .iter()
                    .map(|frames| &frames.output)
                    .filter(|display| !mirrors.iter().any(|(mirror, _)| mirror == *display));
                let all = displays
                    .clone()
                    .map(output_geometry)
                    .reduce(|all, display| all.merge(display))
                    .unwrap_or_default();
                let reading = &mut self.wallpaper_reading;
                match read(
                    self.backend.renderer(),
                    displays,
                    all,
                    self.shown_desktop,
                    &mut reading.texture,
                ) {
                    Ok(Some(mapping)) => {
                        reading.mapping = Some(mapping);
                        reading.origin = all.loc;
                        reading.restless = match changed && changed_while_fresh {
                            true => restless.saturating_add(1),
                            false => 0,
                        };
                        self.needs_redraw = true;
                    }
                    Ok(None) => self.wallpaper_sample = None,
                    Err(error) => tracing::warn!(%error, "wallpaper sample failed"),
                }
            }
        }
        let Some(sample) = &mut self.wallpaper_sample else {
            return;
        };
        let restless = sample.restless >= RESTLESS_SAMPLES;
        if (self.wallpaper_changed || restless)
            && !std::mem::replace(&mut sample.resample_timed, true)
        {
            let stale_in = SAMPLE_INTERVAL.saturating_sub(sample.taken.elapsed());
            let resample = Timer::from_duration(stale_in);
            if let Err(error) = self.loop_handle.insert_source(resample, |_, _, state| {
                state.needs_redraw = true;
                TimeoutAction::Drop
            }) {
                tracing::warn!(%error, "wallpaper resample timer failed");
            }
        }
        let steady = LazyCell::new(|| {
            restless
                .then(ctappearance::load_dominant)
                .flatten()
                .map(|dominant| {
                    packed(
                        [dominant.r, dominant.g, dominant.b].map(|part| part * f32::from(u8::MAX)),
                    )
                })
        });
        let frames = || {
            self.desktops.iter().flat_map(|desktop| {
                desktop
                    .elements()
                    .filter_map(|window| Some((window, Space::element_geometry(desktop, window)?)))
            })
        };
        let following = std::mem::replace(&mut sample.following, false);
        let elapsed = now.saturating_sub(std::mem::replace(&mut sample.stepped, now));
        let reduced_motion = REDUCED_MOTION.load(Ordering::Relaxed);
        let mut kept = 0;
        for (window, frame) in frames() {
            let found = sample.tinted[kept..]
                .iter()
                .position(|tinted| tinted.window == *window)
                .unwrap_or_else(|| {
                    sample.tinted.push(Tinted {
                        window: window.clone(),
                        frame: None,
                        target: None,
                        shown: None,
                    });
                    sample.tinted.len() - 1 - kept
                });
            sample.tinted.swap(kept, kept + found);
            let tinted = &mut sample.tinted[kept];
            kept += 1;
            let moved = tinted.frame != Some(frame);
            if moved {
                tinted.frame = Some(frame);
                let behind = Rectangle::new(frame.loc - sample.origin, frame.size);
                let target =
                    steady.or_else(|| average(&sample.rgba, sample.width, sample.height, behind));
                if target != tinted.target
                    && let (Some(rgb), Some(toplevel)) = (target, window.toplevel())
                {
                    publish_behind(
                        &self.agent.bus,
                        &self.display_handle,
                        toplevel.wl_surface(),
                        rgb,
                    );
                }
                tinted.target = target;
            }
            let (Some(toplevel), Some(target)) = (window.toplevel(), tinted.target) else {
                continue;
            };
            let settled = tinted.shown.map(packed) == Some(target);
            if settled && !moved {
                continue;
            }
            let shown = match tinted.shown {
                Some(shown) if following && !reduced_motion => {
                    follow(shown, channels(target), elapsed)
                }
                Some(shown) if !reduced_motion => shown,
                _ => channels(target),
            };
            tinted.shown = Some(shown);
            send_wallpaper(toplevel.wl_surface(), packed(shown));
            sample.following |= packed(shown) != target;
        }
        sample.tinted.truncate(kept);
        self.needs_redraw |= sample.following;
    }

    fn follow_shown_desktop(&mut self) {
        let shown = desktop_of(&self.desktops, self.current_on(&self.output));
        if shown == self.shown_desktop {
            return;
        }
        self.shown_desktop = shown;
        self.wallpaper_changed = true;
        if let Err(error) = config::publish_current_desktop(shown) {
            tracing::warn!(%error, "the Desktop shown is not published");
        }
    }

    pub fn retint_windows(&mut self) {
        if let Some(sample) = &mut self.wallpaper_sample {
            sample
                .tinted
                .iter_mut()
                .for_each(|tinted| tinted.frame = None);
        }
        self.needs_redraw = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shown_tint_nears_its_target_by_the_same_share_however_the_time_is_split_into_frames() {
        let (shown, target) = ([200.0, 100.0, 0.0], [100.0, 100.0, 255.0]);
        let frame = Duration::from_millis(8);
        let once = follow(shown, target, 2 * frame);
        let twice = follow(follow(shown, target, frame), target, frame);
        for (once, twice) in once.into_iter().zip(twice) {
            assert!((once - twice).abs() < 1e-3);
        }
        assert!(once[0] < shown[0] && once[0] > target[0]);
        assert_eq!(once[1], target[1]);
        assert!(once[2] > shown[2] && once[2] < target[2]);
        assert_eq!(
            packed(follow(shown, target, Duration::from_secs(5))),
            0x6464FF
        );
        assert_eq!(channels(0x6464FF), target);
    }

    #[test]
    fn average_is_the_mean_of_the_texels_a_frame_touches_and_nothing_off_the_wallpaper() {
        let rgba = [
            [10, 20, 30, 255],
            [30, 40, 50, 255],
            [50, 60, 70, 255],
            [200, 200, 200, 255],
        ]
        .concat();
        let frame = |x, width| Rectangle::new((x, 0).into(), (width, 10).into());
        assert_eq!(average(&rgba, 2, 2, frame(0, 33)), Some(0x141E28));
        assert_eq!(average(&rgba, 2, 2, frame(-40, 60)), Some(0x0A141E));
        assert_eq!(average(&rgba, 2, 2, frame(64, 10)), None);
    }

    #[test]
    fn a_window_reaching_past_its_display_is_tinted_by_the_wallpaper_it_covers_alone() {
        let rgba = [[10, 20, 30, 255], [0, 0, 0, 0], [200, 200, 200, 255]].concat();
        let frame = |x, width| Rectangle::new((x, 0).into(), (width, 10).into());
        assert_eq!(average(&rgba, 3, 1, frame(0, 64)), Some(0x0A141E));
        assert_eq!(average(&rgba, 3, 1, frame(0, 96)), Some(0x696E73));
        assert_eq!(average(&rgba, 3, 1, frame(32, 32)), None);
    }

    #[test]
    fn a_moving_wallpaper_is_not_read_again_until_it_rests() {
        let (changed, fresh, restless) = (true, true, true);
        assert_eq!(look(changed, !fresh, !restless), Look::Read);
        assert_eq!(look(changed, fresh, !restless), Look::Keep);
        assert_eq!(look(!changed, !fresh, !restless), Look::Keep);
        assert_eq!(look(changed, !fresh, restless), Look::Renew);
        assert_eq!(look(changed, fresh, restless), Look::Keep);
        assert_eq!(look(!changed, !fresh, restless), Look::Read);
    }
}
