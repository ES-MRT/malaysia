use std::time::Duration;

use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::texture::{TextureBuffer, TextureRenderElement};
use smithay::backend::renderer::gles::GlesTexture;
use smithay::desktop::layer_map_for_output;
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Physical, Point, Size, Transform};

use crate::capture::transformed_size;
use crate::layers::GREETINGS_DESKTOP_WAIT;
use crate::state::{Element, State};
use crate::wallpaper::is_on_lock;
use crate::windows::closing::snapshot;

const WAIT_MAX: Duration = Duration::from_millis(design::THEME_FADE_WAIT_MS);
pub const DURATION: Duration = Duration::from_millis(ctdesign::DURATION_SLOW_MS);

pub type Picture = (Output, TextureBuffer<GlesTexture>, Size<i32, Logical>);

pub struct ThemeFade {
    duration: Duration,
    pictures: Vec<Picture>,
    undrawn: Vec<WlSurface>,
    held_since: Duration,
    wait_max: Duration,
    fading_since: Option<Duration>,
    held: bool,
}

impl ThemeFade {
    fn opacity(&self, now: Duration) -> f32 {
        self.fading_since.map_or(1.0, |since| {
            let faded = now.saturating_sub(since).as_secs_f32() / self.duration.as_secs_f32();
            1.0 - ctdesign::ease_in_out(faded.min(1.0))
        })
    }

    fn advance(&mut self, now: Duration) -> bool {
        if self.held {
            return true;
        }
        let waited = now.saturating_sub(self.held_since) >= self.wait_max;
        if self.fading_since.is_none() && (self.undrawn.is_empty() || waited) {
            self.fading_since = Some(now);
        }
        self.opacity(now) > 0.0
    }

    pub fn hold(&mut self) {
        self.held = true;
    }

    pub fn release(&mut self, now: Duration, awaited: Option<WlSurface>) {
        self.held = false;
        self.held_since = now;
        self.wait_max = GREETINGS_DESKTOP_WAIT;
        self.undrawn.clear();
        self.undrawn.extend(awaited);
    }

    pub fn drawn(&mut self, surface: &WlSurface) {
        self.undrawn.retain(|undrawn| undrawn != surface);
    }

    pub fn element(&self, output: &Output, now: Duration) -> Option<Element> {
        let picture = self.pictures.iter().find(|(shown, ..)| shown == output)?;
        Some(picture_element(
            picture,
            Point::default(),
            self.opacity(now),
        ))
    }
}

pub fn picture_element(
    (_, picture, area): &Picture,
    offset: Point<i32, Physical>,
    opacity: f32,
) -> Element {
    Element::Faded(TextureRenderElement::from_texture_buffer(
        offset.to_f64(),
        picture,
        Some(opacity),
        None,
        Some(*area),
        Kind::Unspecified,
    ))
}

impl State {
    pub fn start_theme_fade(&mut self, duration: Duration) {
        if self.lock.locked() || self.theme_fade.is_some() {
            return;
        }
        let now = self.start_time.elapsed();
        let mut undrawn: Vec<WlSurface> = self
            .shown_windows()
            .filter_map(|window| {
                window
                    .toplevel()
                    .map(|toplevel| toplevel.wl_surface().clone())
            })
            .collect();
        for output in self.outputs() {
            let layers = layer_map_for_output(output);
            let layers = layers.layers().filter(|layer| !is_on_lock(layer));
            undrawn.extend(layers.map(|layer| layer.wl_surface().clone()));
        }
        let outputs: Vec<Output> = self.outputs().cloned().collect();
        let pictures = outputs
            .into_iter()
            .filter_map(|output| {
                self.push_scene(&output, now);
                let picture = self.picture_of(&output);
                self.frame_elements.clear();
                picture
            })
            .collect();
        self.theme_fade = Some(ThemeFade {
            duration,
            pictures,
            undrawn,
            held_since: now,
            wait_max: WAIT_MAX,
            fading_since: None,
            held: false,
        });
    }

    pub fn picture_of(&mut self, output: &Output) -> Option<Picture> {
        let scale = output.current_scale().fractional_scale();
        let size = transformed_size(output)?;
        let renderer = self.backend.renderer();
        let texture = snapshot(renderer, &self.frame_elements, size, scale)
            .inspect_err(|error| tracing::warn!(%error, "the screen has no picture to change from"))
            .ok()?;
        let picture = TextureBuffer::from_texture(renderer, texture, 1, Transform::Normal, None);
        let area = size.to_f64().to_logical(scale).to_i32_round();
        Some((output.clone(), picture, area))
    }

    pub fn advance_theme_fade(&mut self, now: Duration) {
        let running = self
            .theme_fade
            .as_mut()
            .is_some_and(|fade| fade.advance(now));
        if running && !self.lock.locked() {
            self.needs_redraw = true;
        } else {
            self.theme_fade = None;
        }
    }
}
