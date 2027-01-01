use std::iter::once;
use std::sync::atomic::Ordering;
use std::time::Duration;

use config::{MinimizeEffect, Orientation};
use smithay::backend::input::InputTime;
use smithay::backend::renderer::element::Id;
use smithay::backend::renderer::gles::{GlesTexProgram, GlesTexture};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::desktop::{LayerMap, PopupManager, WindowSurfaceType};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{IsAlive, Logical, Point, Rectangle, SERIAL_COUNTER, Size};

use crate::effects::{Genie, shed_piles};
use crate::layers::{ShellShown, drawn_at};
use crate::spring::REDUCED_MOTION;
use crate::state::{Element, State};
use crate::windows::frame::Window;
use crate::windows::sheet::{modal_child, sheet_parent};
use crate::workspaces::desktops::send_changed_state;
use crate::workspaces::full_screen::is_full_screen;

const fn duration(effect: MinimizeEffect) -> Duration {
    Duration::from_millis(match effect {
        MinimizeEffect::Genie | MinimizeEffect::Suck => design::DOCK_MINIMIZE_MS,
        MinimizeEffect::Scale => design::DOCK_MINIMIZE_SCALE_MS,
    })
}

pub struct Minimized {
    pub window: Window,
    raised: Window,
    pub entry: usize,
    location: Point<i32, Logical>,
    picture: GlesTexture,
    area: Rectangle<i32, Logical>,
    others: Vec<(Window, Point<i32, Logical>)>,
    slot: Option<(WlSurface, Rectangle<i32, Logical>)>,
    effect: MinimizeEffect,
    pub restoring: bool,
    started: Duration,
    id: Id,
    commit: CommitCounter,
}

impl Minimized {
    pub fn windows(&self) -> impl Iterator<Item = &Window> {
        once(&self.window).chain(self.tied())
    }

    pub fn tied(&self) -> impl Iterator<Item = &Window> {
        let others = self.others.iter().map(|(window, _)| window);
        others.filter(|window| sheet_parent(window).is_none())
    }

    fn holds(&self, window: &Window) -> bool {
        self.windows().any(|other| other == window)
    }

    pub fn returns(&self, window: &Window) -> bool {
        self.restoring && self.holds(window)
    }

    fn outlive_its_window(&mut self) {
        if self.window.alive() {
            return;
        }
        let living = |(window, _): &(Window, _)| window.alive() && sheet_parent(window).is_none();
        if let Some(at) = self.others.iter().position(living) {
            (self.window, self.location) = self.others.remove(at);
            self.raised = self.window.clone();
        }
    }

    fn moved(&self, now: Duration) -> f32 {
        let elapsed = now.saturating_sub(self.started);
        (elapsed.as_secs_f32() / duration(self.effect).as_secs_f32()).min(1.0)
    }

    fn travelled(&self, now: Duration) -> f32 {
        let moved = self.moved(now);
        match self.restoring {
            true => 1.0 - moved,
            false => moved,
        }
    }

    pub fn moving(&self, now: Duration) -> bool {
        self.moved(now) < 1.0
    }

    pub fn rescue(
        &mut self,
        rescued: impl Fn(&Window, Point<i32, Logical>) -> Option<Point<i32, Logical>>,
    ) {
        if let Some(location) = rescued(&self.window, self.location) {
            self.area.loc += location - self.location;
            self.location = location;
        }
        for (window, location) in &mut self.others {
            *location = rescued(window, *location).unwrap_or(*location);
        }
    }

    fn target(
        &self,
        layers: &LayerMap,
        shell: ShellShown,
        output: Rectangle<i32, Logical>,
    ) -> Rectangle<f64, Logical> {
        let slot = self
            .slot
            .as_ref()
            .and_then(|(surface, slot)| {
                let layer = layers.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)?;
                let placed = drawn_at(layer, layers, shell)?;
                Some(Rectangle::new(
                    output.loc.to_f64() + placed + slot.loc.to_f64(),
                    slot.size.to_f64(),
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
                .to_f64()
            });
        fitted(slot, self.area.size.to_f64())
    }

    fn bend(&self, now: Duration) -> (f32, f32, f32) {
        let travelled = self.travelled(now);
        match self.effect {
            MinimizeEffect::Genie | MinimizeEffect::Suck => genie(travelled),
            MinimizeEffect::Scale => {
                let eased = ctdesign::ease_in_out(travelled);
                (eased, eased, 1.0)
            }
        }
    }

    pub fn frame(
        &self,
        layers: &LayerMap,
        shell: ShellShown,
        output: Rectangle<i32, Logical>,
        now: Duration,
    ) -> Rectangle<i32, Logical> {
        let slot = self.target(layers, shell, output);
        let size = self.window.geometry().size.to_f64();
        let (pinch, slide, _) = self.bend(now);
        let shrunk = f64::from(pinch + slide) / 2.0;
        let loc = self.location.to_f64();
        Rectangle::new(
            loc + (slot.loc - loc).upscale(shrunk),
            (size.to_point() + (slot.size.to_point() - size.to_point()).upscale(shrunk)).to_size(),
        )
        .to_i32_round()
    }

    pub fn element(
        &self,
        program: &GlesTexProgram,
        layers: &LayerMap,
        shell: ShellShown,
        output: Rectangle<i32, Logical>,
        scale: f64,
        now: Duration,
    ) -> Option<Element> {
        let moving = self.moving(now);
        if !moving && (self.restoring || self.slot.is_none()) {
            return None;
        }
        let slot = self.target(layers, shell, output);
        if !moving && !output.to_f64().overlaps(slot) {
            return None;
        }
        let window = match moving {
            true => self.area.to_f64(),
            false => slot,
        };
        let (pinch, slide, funnel) = self.bend(now);
        Some(Element::Genie(Genie {
            id: self.id.clone(),
            commit: self.commit,
            texture: self.picture.clone(),
            window: window.to_physical(scale),
            slot: slot.to_physical(scale),
            pinch,
            slide,
            funnel,
            mouth: match self.effect {
                MinimizeEffect::Suck => 0.0,
                _ => 1.0,
            },
            edge: nearest_edge(slot, output),
            program: program.clone(),
        }))
    }
}

fn genie(travelled: f32) -> (f32, f32, f32) {
    let share = design::DOCK_MINIMIZE_PINCH;
    let pinch = ctdesign::smoothstep((travelled / share).min(1.0));
    let slide = ctdesign::ease_in_out(((travelled - share) / (1.0 - share)).clamp(0.0, 1.0));
    (pinch, slide, 0.0)
}

fn nearest_edge(slot: Rectangle<f64, Logical>, output: Rectangle<i32, Logical>) -> Orientation {
    let output = output.to_f64();
    let gap = output.loc + output.size.to_point() - slot.loc - slot.size.to_point();
    [
        (Orientation::Bottom, gap.y),
        (Orientation::Left, slot.loc.x - output.loc.x),
        (Orientation::Right, gap.x),
    ]
    .into_iter()
    .min_by(|(_, a), (_, b)| a.total_cmp(b))
    .unwrap()
    .0
}

fn started(effect: MinimizeEffect, now: Duration, elapsed: Duration) -> Duration {
    match REDUCED_MOTION.load(Ordering::Relaxed) {
        true => now.saturating_sub(duration(effect)),
        false => now.saturating_sub(elapsed),
    }
}

fn reversed(effect: MinimizeEffect, elapsed: Duration) -> Duration {
    duration(effect).saturating_sub(elapsed)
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
            .any(|minimized| minimized.holds(window))
    }

    pub fn minimize_tied(&mut self, window: &Window) {
        self.minimize_all(window, &self.tied_to(window));
    }

    pub fn minimize(&mut self, window: &Window) {
        self.minimize_all(window, &[]);
    }

    fn minimize_all(&mut self, window: &Window, tied: &[Window]) {
        if is_full_screen(window) || sheet_parent(window).is_some() || self.is_minimized(window) {
            return;
        }
        let Some(entry) = self.entry_holding(window) else {
            return;
        };
        let Some(geometry) = self.desktops[entry].element_geometry(window) else {
            return;
        };
        shed_piles(window.toplevel().unwrap().wl_surface());
        let scale = self.output.current_scale().fractional_scale();
        let Some((picture, area, _)) =
            self.picture(&[(window.clone(), geometry)], false, true, scale)
        else {
            return;
        };
        self.desktops[entry].unmap_elem(window);
        self.by_surface
            .remove(window.toplevel().unwrap().wl_surface());
        window.set_activated(false);
        // The pointer that pressed the button is over it, and `track_frame` skips a window that is minimized.
        window.lights().take();
        send_changed_state(window);
        self.release_popups(window);
        let mut others = self.take_sheets(entry, window);
        for mate in tied.iter().filter(|mate| *mate != window) {
            others.extend(self.take_out(entry, mate));
            others.extend(self.take_sheets(entry, mate));
        }
        let effect = self.dock.minimize_effect;
        self.minimized.push(Minimized {
            window: window.clone(),
            raised: window.clone(),
            entry,
            location: geometry.loc,
            picture,
            area,
            others,
            slot: None,
            effect,
            restoring: false,
            started: started(effect, self.start_time.elapsed(), Duration::ZERO),
            id: Id::new(),
            commit: CommitCounter::default(),
        });
        self.focus_top_window(SERIAL_COUNTER.next_serial());
        self.toplevels_changed = true;
        self.needs_redraw = true;
    }

    fn take_out(&mut self, entry: usize, window: &Window) -> Option<(Window, Point<i32, Logical>)> {
        let location = self.desktops[entry].element_location(window)?;
        self.release_popups(window);
        self.desktops[entry].unmap_elem(window);
        self.by_surface
            .remove(window.toplevel().unwrap().wl_surface());
        Some((window.clone(), location))
    }

    fn take_sheets(&mut self, entry: usize, window: &Window) -> Vec<(Window, Point<i32, Logical>)> {
        let mut sheets = Vec::new();
        let mut parent = window.clone();
        while let Some(sheet) = modal_child(&self.desktops[entry], &parent) {
            sheets.extend(self.take_out(entry, &sheet));
            parent = sheet;
        }
        sheets
    }

    pub fn restore(&mut self, window: &Window) {
        let now = self.start_time.elapsed();
        let Some(minimized) = self
            .minimized
            .iter_mut()
            .find(|minimized| minimized.holds(window) && !minimized.restoring)
        else {
            return;
        };
        minimized.restoring = true;
        minimized.raised = window.clone();
        let effect = minimized.effect;
        let elapsed = reversed(effect, now.saturating_sub(minimized.started));
        minimized.started = started(effect, now, elapsed);
        let entry = minimized.entry;
        let centre = minimized.location + window.geometry().size.downscale(2);
        self.needs_redraw = true;
        if !self.expansion.open {
            let output = self.output_at(centre.to_f64()).unwrap_or(&self.output);
            self.go_to_desktop_on(
                &output.clone(),
                self.restored_entry(entry),
                InputTime::now(),
            );
        }
    }

    pub(crate) fn restored_entry(&self, entry: usize) -> usize {
        match self.is_desktop(entry) {
            true => entry,
            false => self.heir(entry).unwrap_or_else(|| self.pointed_current()),
        }
    }

    pub(crate) fn release_popups(&mut self, window: &Window) {
        let surface = window.toplevel().unwrap().wl_surface().clone();
        let keyboard = self.seat.get_keyboard().unwrap();
        let grabbed = keyboard
            .current_focus()
            .is_some_and(|focus| self.root_surface(&focus) == surface);
        for (popup, _) in PopupManager::popups_for_surface(&surface) {
            let _ = PopupManager::dismiss_popup(&surface, &popup);
        }
        if grabbed {
            keyboard.unset_grab(self);
        }
    }

    pub fn set_minimize_slot(
        &mut self,
        window: &Window,
        slot: Option<(WlSurface, Rectangle<i32, Logical>)>,
    ) {
        if let Some(minimized) = self
            .minimized
            .iter_mut()
            .find(|minimized| minimized.window == *window && minimized.slot != slot)
        {
            minimized.slot = slot;
            minimized.commit.increment();
            self.needs_redraw = true;
        }
    }

    pub fn advance_minimized(&mut self, now: Duration) {
        self.minimized
            .iter_mut()
            .for_each(Minimized::outlive_its_window);
        self.minimized.retain(|minimized| minimized.window.alive());
        let returned: Vec<Minimized> = self
            .minimized
            .extract_if(.., |minimized| {
                minimized.restoring && !minimized.moving(now)
            })
            .collect();
        for minimized in returned {
            let entry = self.restored_entry(minimized.entry);
            let top = self.work_area().map_or(i32::MIN, |area| area.loc.y);
            let location = (minimized.location.x, minimized.location.y.max(top));
            let shown = [(minimized.window.clone(), Point::from(location))];
            let others = minimized.others.into_iter();
            for (window, location) in shown.into_iter().chain(others) {
                if !window.alive() {
                    continue;
                }
                window.on_commit();
                self.desktops[entry].map_element(window.clone(), location, false);
                self.by_surface
                    .insert(window.toplevel().unwrap().wl_surface().clone(), window);
            }
            self.toplevels_changed = true;
            if self.shown(entry) && !self.expansion.open {
                let raised = match minimized.raised.alive() {
                    true => &minimized.raised,
                    false => &minimized.window,
                };
                self.focus_window(raised, SERIAL_COUNTER.next_serial());
            }
            self.arrange_expansion();
        }
        let dock_sliding = self.view(&self.dock_output()).slide.is_some();
        for minimized in self
            .minimized
            .iter_mut()
            .filter(|minimized| dock_sliding || minimized.moving(now))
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
    fn a_slot_bends_toward_the_screen_edge_it_is_nearest_to() {
        let output = Rectangle::new((1280, 0).into(), (1280, 800).into());
        let slot = |x: f64, y: f64| Rectangle::new((x, y).into(), (48.0, 48.0).into());
        assert_eq!(
            nearest_edge(slot(1900.0, 748.0), output),
            Orientation::Bottom
        );
        assert_eq!(nearest_edge(slot(1284.0, 400.0), output), Orientation::Left);
        assert_eq!(
            nearest_edge(slot(2500.0, 400.0), output),
            Orientation::Right
        );
    }

    #[test]
    fn restoring_at_30_percent_continues_from_30_percent_and_after_the_end_starts_at_0() {
        for effect in [MinimizeEffect::Genie, MinimizeEffect::Scale] {
            let whole = duration(effect);
            assert_eq!(reversed(effect, whole * 3 / 10), whole * 7 / 10);
            assert_eq!(reversed(effect, whole * 2), Duration::ZERO);
        }
    }

    #[test]
    fn the_genie_pinches_first_and_slides_after() {
        let share = design::DOCK_MINIMIZE_PINCH;
        assert_eq!(genie(share / 2.0).1, 0.0);
        assert_eq!(genie(share).0, 1.0);
        assert_eq!(genie(1.0), (1.0, 1.0, 0.0));
    }
}
