use std::time::Duration;

use malaysia_config::MinimizeEffect;
use smithay::backend::renderer::element::Id;
use smithay::backend::renderer::gles::{GlesTexProgram, GlesTexture};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::desktop::{LayerMap, WindowSurfaceType};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{IsAlive, Logical, Point, Rectangle, SERIAL_COUNTER, Size};

use crate::effects::Genie;
use crate::state::{Element, State};
use crate::windows::frame::Window;
use crate::windows::sheet::{progress, sheet_parent};
use crate::workspaces::desktops::send_changed_state;
use crate::workspaces::full_screen::is_full_screen;

const DURATION: u32 = ctdesign::DOCK_MINIMIZE_MS as u32;

pub struct Minimized {
    pub window: Window,
    location: Point<i32, Logical>,
    picture: GlesTexture,
    area: Rectangle<i32, Logical>,
    slot: Option<(WlSurface, Rectangle<i32, Logical>)>,
    effect: MinimizeEffect,
    restoring: bool,
    started: Duration,
    id: Id,
    commit: CommitCounter,
}

impl Minimized {
    fn travelled(&self, now: Duration) -> f32 {
        let moved = progress(now.saturating_sub(self.started), DURATION);
        match self.restoring {
            true => 1.0 - moved,
            false => moved,
        }
    }

    fn moving(&self, now: Duration) -> bool {
        progress(now.saturating_sub(self.started), DURATION) < 1.0
    }

    fn target(
        &self,
        layers: &LayerMap,
        output: Rectangle<i32, Logical>,
    ) -> Rectangle<f64, Logical> {
        let slot = self
            .slot
            .as_ref()
            .and_then(|(surface, slot)| {
                let layer = layers.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)?;
                let placed = layers.layer_geometry(layer)?;
                Some(Rectangle::new(
                    output.loc + placed.loc + slot.loc,
                    slot.size,
                ))
            })
            .unwrap_or_else(|| {
                Rectangle::new(
                    (
                        output.loc.x + output.size.w / 2,
                        output.loc.y + output.size.h,
                    )
                        .into(),
                    (1, 1).into(),
                )
            });
        fitted(slot.to_f64(), self.area.size.to_f64())
    }

    pub fn element(
        &self,
        program: &GlesTexProgram,
        layers: &LayerMap,
        output: Rectangle<i32, Logical>,
        scale: f64,
        now: Duration,
    ) -> Option<Element> {
        if !self.moving(now) && (self.restoring || self.slot.is_none()) {
            return None;
        }
        let travelled = self.travelled(now);
        let (pinch, slide, funnel) = match self.effect {
            MinimizeEffect::Genie => genie(travelled),
            MinimizeEffect::Scale => {
                let eased = ctdesign::ease_in_out(travelled);
                (eased, eased, 1.0)
            }
        };
        Some(Element::Genie(Genie {
            id: self.id.clone(),
            commit: self.commit,
            texture: self.picture.clone(),
            window: self.area.to_f64().to_physical(scale),
            slot: self.target(layers, output).to_physical(scale),
            pinch,
            slide,
            funnel,
            program: program.clone(),
        }))
    }
}

fn genie(travelled: f32) -> (f32, f32, f32) {
    let share = ctdesign::DOCK_MINIMIZE_PINCH;
    let pinch = ctdesign::smoothstep((travelled / share).min(1.0));
    let slide = ctdesign::ease_in_out(((travelled - share) / (1.0 - share)).clamp(0.0, 1.0));
    (pinch, slide, 0.0)
}

fn fitted(slot: Rectangle<f64, Logical>, picture: Size<f64, Logical>) -> Rectangle<f64, Logical> {
    let factor = (slot.size.w / picture.w).min(slot.size.h / picture.h);
    let size = picture.upscale(factor);
    let loc = slot.loc + (slot.size - size).downscale(2.0).to_point();
    Rectangle::new(loc, size)
}

impl State {
    pub fn is_minimized(&self, window: &Window) -> bool {
        self.minimized
            .iter()
            .any(|minimized| minimized.window == *window)
    }

    pub fn minimize(&mut self, window: &Window) {
        if is_full_screen(window) || sheet_parent(window).is_some() || self.is_minimized(window) {
            return;
        }
        let Some(entry) = self.entry_holding(window) else {
            return;
        };
        let Some(geometry) = self.desktops[entry].element_geometry(window) else {
            return;
        };
        let Some((picture, area)) = self.picture(window, geometry) else {
            return;
        };
        self.desktops[entry].unmap_elem(window);
        window.set_activated(false);
        send_changed_state(window);
        self.minimized.push(Minimized {
            window: window.clone(),
            location: geometry.loc,
            picture,
            area,
            slot: None,
            effect: malaysia_config::Dock::load().minimize_effect,
            restoring: false,
            started: self.start_time.elapsed(),
            id: Id::new(),
            commit: CommitCounter::default(),
        });
        self.focus_top_window(SERIAL_COUNTER.next_serial());
        self.needs_redraw = true;
    }

    pub fn restore(&mut self, window: &Window) {
        let now = self.start_time.elapsed();
        let Some(minimized) = self
            .minimized
            .iter_mut()
            .find(|minimized| minimized.window == *window && !minimized.restoring)
        else {
            return;
        };
        let left = Duration::from_millis(u64::from(DURATION))
            .saturating_sub(now.saturating_sub(minimized.started));
        minimized.restoring = true;
        minimized.started = now.saturating_sub(left);
        self.needs_redraw = true;
    }

    pub fn set_minimize_slot(
        &mut self,
        window: &Window,
        slot: Option<(WlSurface, Rectangle<i32, Logical>)>,
    ) {
        if let Some(minimized) = self
            .minimized
            .iter_mut()
            .find(|minimized| minimized.window == *window)
        {
            minimized.slot = slot;
            minimized.commit.increment();
            self.needs_redraw = true;
        }
    }

    pub fn advance_minimized(&mut self, now: Duration) {
        self.minimized.retain(|minimized| minimized.window.alive());
        let returned: Vec<Minimized> = self
            .minimized
            .extract_if(.., |minimized| {
                minimized.restoring && !minimized.moving(now)
            })
            .collect();
        for minimized in returned {
            minimized.window.on_commit();
            self.desktops[self.current_desktop].map_element(
                minimized.window.clone(),
                minimized.location,
                false,
            );
            self.focus_window(&minimized.window, SERIAL_COUNTER.next_serial());
        }
        for minimized in self
            .minimized
            .iter_mut()
            .filter(|minimized| minimized.moving(now))
        {
            minimized.commit.increment();
            self.needs_redraw = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_fits_inside_its_slot_centred_and_keeps_its_shape() {
        let slot = Rectangle::new((100.0, 50.0).into(), (60.0, 60.0).into());
        let fit = fitted(slot, (1600.0, 1000.0).into());
        assert_eq!(fit.size, Size::from((60.0, 37.5)));
        assert_eq!(fit.loc, Point::from((100.0, 61.25)));
    }

    #[test]
    fn the_genie_pinches_first_and_slides_after() {
        let share = ctdesign::DOCK_MINIMIZE_PINCH;
        assert_eq!(genie(share / 2.0).1, 0.0);
        assert_eq!(genie(share).0, 1.0);
        assert_eq!(genie(1.0), (1.0, 1.0, 0.0));
    }
}
