use std::sync::atomic::Ordering;
use std::time::Duration;

use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::texture::{TextureBuffer, TextureRenderElement};
use smithay::backend::renderer::gles::GlesTexture;
use smithay::desktop::layer_map_for_output;
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, Size, Transform};

use crate::capture::transformed_size;
use crate::spring::REDUCED_MOTION;
use crate::state::{Element, State};
use crate::windows::closing::snapshot;

const WAIT_MAX: Duration = Duration::from_millis(malaysia_design::THEME_FADE_WAIT_MS);
pub const DURATION: Duration = Duration::from_millis(ctdesign::DURATION_SLOW_MS);

pub struct ThemeFade {
    duration: Duration,
    pictures: Vec<(Output, TextureBuffer<GlesTexture>, Size<i32, Logical>)>,
    undrawn: Vec<WlSurface>,
    held_since: Duration,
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
        let waited = now.saturating_sub(self.held_since) >= WAIT_MAX;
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
        self.undrawn.clear();
        self.undrawn.extend(awaited);
    }

    pub fn drawn(&mut self, surface: &WlSurface) {
        self.undrawn.retain(|undrawn| undrawn != surface);
    }

    pub fn element(&self, output: &Output, now: Duration) -> Option<Element> {
        let (_, picture, area) = self.pictures.iter().find(|(shown, ..)| shown == output)?;
        Some(Element::Faded(TextureRenderElement::from_texture_buffer(
            Point::default(),
            picture,
            Some(self.opacity(now)),
            None,
            Some(*area),
            Kind::Unspecified,
        )))
    }
}

impl State {
    pub fn start_theme_fade(&mut self, duration: Duration) {
        if REDUCED_MOTION.load(Ordering::Relaxed) || self.lock.locked() || self.theme_fade.is_some()
        {
            return;
        }
        let now = self.start_time.elapsed();
        let mut undrawn: Vec<WlSurface> = self.desktops[self.current_desktop]
            .elements()
            .filter_map(|window| {
                window
                    .toplevel()
                    .map(|toplevel| toplevel.wl_surface().clone())
            })
            .collect();
        for output in self.outputs() {
            let layers = layer_map_for_output(output);
            undrawn.extend(layers.layers().map(|layer| layer.wl_surface().clone()));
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
            fading_since: None,
            held: false,
        });
    }

    fn picture_of(
        &mut self,
        output: &Output,
    ) -> Option<(Output, TextureBuffer<GlesTexture>, Size<i32, Logical>)> {
        let scale = output.current_scale().fractional_scale();
        let size = transformed_size(output)?;
        let renderer = self.backend.renderer();
        let texture = snapshot(renderer, &self.frame_elements, size, scale)
            .inspect_err(|error| tracing::warn!(%error, "the appearance changes without a fade"))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn once_every_surface_has_drawn_the_old_picture_fades_out_over_the_slow_duration() {
        let mut fade = ThemeFade {
            duration: DURATION,
            pictures: Vec::new(),
            undrawn: Vec::new(),
            held_since: Duration::ZERO,
            fading_since: None,
            held: false,
        };
        assert!(fade.advance(Duration::ZERO));
        assert_eq!(fade.opacity(Duration::ZERO), 1.0);
        assert!(fade.advance(DURATION / 2));
        assert_eq!(fade.opacity(DURATION / 2), 0.5);
        assert!(!fade.advance(DURATION));
    }
}
