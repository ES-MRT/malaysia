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
use smithay::desktop::{LayerMap, Space, layer_map_for_output};
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{DisplayHandle, Resource};
use smithay::utils::{Logical, Physical, Point, Rectangle, Size, Transform};

use super::wallpapers;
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
    let count = ((right - left) * (bottom - top)) as u32;
    if count == 0 {
        return None;
    }
    let mut sums = [0u32; 3];
    for row in top..bottom {
        let start = ((row * width + left) * 4) as usize;
        let end = ((row * width + right) * 4) as usize;
        for texel in rgba[start..end].as_chunks::<4>().0 {
            for (sum, &channel) in sums.iter_mut().zip(texel) {
                *sum += u32::from(channel);
            }
        }
    }
    let [red, green, blue] = sums.map(|sum| (sum + count / 2) / count);
    Some(red << 16 | green << 8 | blue)
}

fn read(
    renderer: &mut GlesRenderer,
    layers: &LayerMap,
    desktop: Option<u32>,
    output: Size<i32, Logical>,
    kept: &mut Option<GlesTexture>,
) -> Result<Option<GlesMapping>, GlesError> {
    let scale = 1.0 / f64::from(POINTS_PER_TEXEL);
    let elements: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = wallpapers(layers, desktop)
        .flat_map(|(surface, geometry)| {
            let location: Point<i32, Physical> = geometry.loc.to_physical_precise_round(scale);
            render_elements_from_surface_tree(
                renderer,
                surface,
                location,
                scale,
                1.0,
                Kind::Unspecified,
            )
        })
        .collect();
    if elements.is_empty() {
        return Ok(None);
    }
    let (width, height) = (texels(output.w), texels(output.h));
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
    frame.clear(Color32F::BLACK, &[whole])?;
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
                    let restless = stale
                        .as_ref()
                        .filter(|stale| stale.resample_timed)
                        .map_or(0, |stale| stale.restless.saturating_add(1));
                    let mut tinted = stale.map_or_else(Vec::new, |stale| stale.tinted);
                    tinted.iter_mut().for_each(|tinted| tinted.frame = None);
                    self.wallpaper_sample = Some(Sample {
                        tinted,
                        restless,
                        ..sample
                    });
                }
                Err(error) => tracing::warn!(%error, "wallpaper sample failed"),
            }
        }
        let fresh = |sample: &Sample| sample.taken.elapsed() < SAMPLE_INTERVAL;
        if self.wallpaper_changed && !self.wallpaper_sample.as_ref().is_some_and(fresh) {
            self.wallpaper_changed = false;
            let output = self.desktops[self.current_desktop]
                .output_geometry(&self.output)
                .map_or_else(Size::default, |geometry| geometry.size);
            let layers = layer_map_for_output(&self.output);
            let reading = &mut self.wallpaper_reading;
            match read(
                self.backend.renderer(),
                &layers,
                self.shown_desktop,
                output,
                &mut reading.texture,
            ) {
                Ok(Some(mapping)) => {
                    reading.mapping = Some(mapping);
                    self.needs_redraw = true;
                }
                Ok(None) => self.wallpaper_sample = None,
                Err(error) => tracing::warn!(%error, "wallpaper sample failed"),
            }
        }
        let Some(sample) = &mut self.wallpaper_sample else {
            return;
        };
        if self.wallpaper_changed && !std::mem::replace(&mut sample.resample_timed, true) {
            let stale_in = SAMPLE_INTERVAL.saturating_sub(sample.taken.elapsed());
            let resample = Timer::from_duration(stale_in);
            if let Err(error) = self.loop_handle.insert_source(resample, |_, _, state| {
                state.needs_redraw = true;
                TimeoutAction::Drop
            }) {
                tracing::warn!(%error, "wallpaper resample timer failed");
            }
        }
        if sample.restless >= RESTLESS_SAMPLES && !sample.resample_timed && !fresh(sample) {
            sample.restless = 0;
            sample
                .tinted
                .iter_mut()
                .for_each(|tinted| tinted.frame = None);
        }
        let restless = sample.restless >= RESTLESS_SAMPLES;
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
                let target =
                    steady.or_else(|| average(&sample.rgba, sample.width, sample.height, frame));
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
        let shown = desktop_of(&self.desktops, self.current_desktop);
        if shown == self.shown_desktop {
            return;
        }
        self.shown_desktop = shown;
        self.wallpaper_changed = true;
        if let Err(error) = malaysia_config::publish_current_desktop(shown) {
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
}
