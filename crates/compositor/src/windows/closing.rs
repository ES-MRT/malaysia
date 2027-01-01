use std::iter;
use std::time::Duration;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::{self, OutputDamageTracker};
use smithay::backend::renderer::element::texture::{TextureBuffer, TextureRenderElement};
use smithay::backend::renderer::element::utils::RescaleRenderElement;
use smithay::backend::renderer::element::{Element as _, Kind};
use smithay::backend::renderer::gles::{GlesError, GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Bind, Color32F, Offscreen};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Physical, Point, Rectangle, Size, Transform};

use crate::effects::{Glass, Placement, round_edges, scaled_glass};
use crate::spring::spring;
use crate::state::{Element, State};
use crate::windows::frame::{Window, shown};
use crate::windows::mosaic::{concealed, tab_bar_below};
use crate::windows::sheet::{eased, is_alert, settle_presenting, sheet_parent};
use crate::workspaces::full_screen::is_full_screen;

#[derive(Clone, Copy)]
enum Dismissal {
    Alert,
    Sheet,
    Window,
}

pub struct Closing {
    texture: TextureBuffer<GlesTexture>,
    glass: Option<Glass>,
    area: Rectangle<i32, Logical>,
    centre: Point<i32, Physical>,
    dismissal: Dismissal,
    started: Duration,
}

fn window_left(elapsed: Duration) -> f32 {
    let (left, _) = spring(
        f64::from(design::WINDOW_CLOSE_OMEGA),
        f64::from(design::WINDOW_CLOSE_DAMPING),
        1.0,
        0.0,
        elapsed.as_secs_f64(),
    );
    left as f32
}

impl Closing {
    fn running(&self, now: Duration) -> bool {
        let elapsed = now.saturating_sub(self.started);
        let longest = match self.dismissal {
            Dismissal::Alert => ctdesign::GLASS_ALERT_DISMISS_MS,
            Dismissal::Sheet => {
                ctdesign::GLASS_SHEET_FADE_OUT_MS.max(ctdesign::GLASS_SHEET_SLIDE_OUT_MS)
            }
            Dismissal::Window => return window_left(elapsed) * f32::from(u8::MAX) >= 0.5,
        };
        elapsed.as_millis() < u128::from(longest)
    }

    pub fn elements(&self, scale: f64, now: Duration) -> impl Iterator<Item = Element> {
        let elapsed = now.saturating_sub(self.started);
        let (opacity, lift, factor) = match self.dismissal {
            Dismissal::Window => {
                let left = window_left(elapsed);
                let shrunk = design::WINDOW_CLOSE_SCALE;
                (left, 0.0, shrunk + (1.0 - shrunk) * left)
            }
            Dismissal::Alert => {
                let dismissed = eased(
                    elapsed,
                    ctdesign::GLASS_ALERT_DISMISS_MS,
                    ctdesign::GLASS_ALERT_DISMISS_CURVE,
                );
                let factor = 1.0 + (ctdesign::GLASS_ALERT_START_SCALE - 1.0) * dismissed;
                (1.0 - dismissed, 0.0, factor)
            }
            Dismissal::Sheet => {
                let faded = eased(
                    elapsed,
                    ctdesign::GLASS_SHEET_FADE_OUT_MS,
                    ctdesign::GLASS_SHEET_FADE_OUT_CURVE,
                );
                let slid = eased(
                    elapsed,
                    ctdesign::GLASS_SHEET_SLIDE_OUT_MS,
                    ctdesign::GLASS_SHEET_SLIDE_OUT_CURVE,
                );
                (1.0 - faded, ctdesign::GLASS_SHEET_OFFSET * slid, 1.0)
            }
        };
        let texture = TextureRenderElement::from_texture_buffer(
            self.area.loc.to_f64().to_physical(scale) - Point::from((0.0, f64::from(lift) * scale)),
            &self.texture,
            Some(opacity),
            None,
            Some(self.area.size),
            Kind::Unspecified,
        );
        let factor = f64::from(factor);
        let picture = RescaleRenderElement::from_element(texture, self.centre, factor);
        let glass = self
            .glass
            .as_ref()
            .map(|glass| scaled_glass(glass, self.centre, factor, opacity));
        iter::once(Element::Closing(picture)).chain(glass)
    }
}

pub fn snapshot(
    renderer: &mut GlesRenderer,
    elements: &[Element],
    size: Size<i32, Physical>,
    scale: f64,
) -> Result<GlesTexture, GlesError> {
    let mut texture: GlesTexture =
        renderer.create_buffer(Fourcc::Abgr8888, Size::from((size.w, size.h)))?;
    let mut tracker = OutputDamageTracker::new(size, scale, Transform::Normal);
    draw_into(renderer, &mut tracker, &mut texture, elements)?;
    Ok(texture)
}

pub fn draw_into(
    renderer: &mut GlesRenderer,
    tracker: &mut OutputDamageTracker,
    texture: &mut GlesTexture,
    elements: &[Element],
) -> Result<(), GlesError> {
    let mut framebuffer = renderer.bind(texture)?;
    tracker
        .render_output(
            renderer,
            &mut framebuffer,
            0,
            elements,
            Color32F::TRANSPARENT,
        )
        .map(drop)
        .map_err(|error| match error {
            damage::Error::Rendering(error) => error,
            damage::Error::OutputNoMode(_) => GlesError::UnknownSize,
        })
}

impl State {
    pub fn capture_closing(&mut self, surface: &WlSurface) {
        if self.modal_motion_held() || !shown(surface) || !self.backend.draws(&self.output) {
            return;
        }
        let Some(window) = self
            .window_for_surface(surface)
            .filter(|window| !concealed(window))
            .cloned()
        else {
            return;
        };
        let Some(geometry) = self
            .shown_desktop_of(&window)
            .and_then(|desktop| desktop.element_geometry(&window))
        else {
            return;
        };
        let dismissal = match sheet_parent(&window) {
            Some(_) if is_alert(&window) => Dismissal::Alert,
            Some(_) => Dismissal::Sheet,
            None if window.panel().is_some()
                || is_full_screen(&window)
                || tab_bar_below(&window).is_some() =>
            {
                return;
            }
            None => Dismissal::Window,
        };
        let scale = self.output.current_scale().fractional_scale();
        let Some((texture, area, glass)) =
            self.picture(&[(window.clone(), geometry)], false, true, scale)
        else {
            return;
        };
        let bounds = geometry.to_physical_precise_round(scale);
        let renderer = self.backend.renderer();
        self.closing.push(Closing {
            texture: TextureBuffer::from_texture(renderer, texture, 1, Transform::Normal, None),
            glass,
            area,
            centre: bounds.loc + bounds.size.downscale(2).to_point(),
            dismissal,
            started: self.start_time.elapsed(),
        });
    }

    pub fn picture(
        &mut self,
        windows: &[(Window, Rectangle<i32, Logical>)],
        main: bool,
        shadowed: bool,
        scale: f64,
    ) -> Option<(GlesTexture, Rectangle<i32, Logical>, Option<Glass>)> {
        let kept = |element: &Element| {
            !matches!(element, Element::Water(_))
                && (shadowed || !matches!(element, Element::Shadow(_) | Element::Pile(_)))
        };
        let (renderer, effects) = self.backend.renderer_and_effects();
        let mut drawn_at = |desktop_offset| {
            let mut elements = Vec::new();
            for (window, geometry) in windows {
                settle_presenting(window);
                let placement = Placement {
                    geometry: *geometry,
                    desktop_offset,
                    expansion: 1.0,
                    ringed: false,
                    title: None,
                    roundness: 1.0,
                };
                effects.push_window(renderer, window, placement, scale, main, &mut elements);
            }
            elements.retain(kept);
            elements
        };
        let mut elements = drawn_at(Point::default());
        let drawn = elements
            .iter()
            .map(|element| element.geometry(scale.into()))
            .reduce(|area, other| area.merge(other))
            .filter(|area| !area.is_empty())?;
        let logical = drawn.to_f64().to_logical(scale);
        let area = Rectangle::from_extremities(
            logical.loc.to_i32_floor(),
            (logical.loc + logical.size).to_i32_ceil(),
        );
        let texels = round_edges(area.to_f64().to_physical(scale));
        let alert = matches!(windows, [(window, _)] if is_alert(window));
        let glass = elements.drain(..).find_map(|element| match element {
            Element::Glass(glass) if alert => Some(glass),
            _ => None,
        });
        elements = drawn_at(texels.loc.upscale(-1));
        if glass.is_some() {
            elements.retain(|element| !matches!(element, Element::Glass(_)));
        }
        snapshot(renderer, &elements, texels.size, scale)
            .inspect_err(|error| tracing::warn!(%error, "window snapshot failed"))
            .ok()
            .map(|texture| (texture, area, glass))
    }

    pub fn advance_closing(&mut self, now: Duration) {
        self.closing.retain(|closing| closing.running(now));
        self.needs_redraw |= !self.closing.is_empty();
    }
}
