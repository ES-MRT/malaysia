mod layout;
mod lights;
mod moves;

use std::cell::{Cell, RefCell};
use std::hash::{DefaultHasher, Hash, Hasher};

use config::{LayoutRule, NewWindows, OtherDesktops, SpaceLayout, Tiling};
use ctdesign::Rgba;
use smithay::desktop::Space;
use smithay::output::Output;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State as ToplevelState;
use smithay::utils::{IsAlive, Logical, Rectangle};

use crate::displays::{identity, output_geometry};
use crate::effects::TiledLook;
use crate::frames::Frames;
use crate::state::State;
use crate::windows::frame::Window;
use crate::windows::hide::{app_id_of, command_of};
use crate::windows::placement::placed;
use crate::windows::sheet::{attached, drawn_before, sheet_root, system_window};
use crate::windows::tiling::{
    filled, fits, fixed_width, kept_inside, mark_maximized, requested_frame, size_limits,
};
use crate::workspaces::desktops::{dismiss_popups_of, send_changed_state, suspend};
use crate::workspaces::full_screen::{desktop_of, full_screen_window, is_full_screen, waiting};
use layout::Measures;
pub use lights::served;
use lights::{Dress, dress, undress, undress_in_full_screen};

pub struct Mosaic {
    settings: Tiling,
    firefox_styled: bool,
    stale: bool,
    seen: u64,
    seated: bool,
    readings: u32,
    resizing: bool,
    desktops: Vec<usize>,
    layouts: Vec<(usize, Output, SpaceLayout)>,
}

#[derive(Default)]
struct Piece {
    seat: RefCell<Option<Seat>>,
    display: RefCell<Option<Output>>,
    arranged: Cell<bool>,
    carried: Cell<bool>,
    concealed: Cell<bool>,
    bare: Cell<bool>,
    plain: Cell<bool>,
    edged: Cell<bool>,
    served: Cell<bool>,
    target: Cell<Rectangle<i32, Logical>>,
    loose: Cell<Option<(u32, bool)>>,
}

struct Seat {
    space: usize,
    display: Output,
    order: usize,
    free: Free,
}

#[derive(Clone, Copy)]
struct Free {
    frame: Rectangle<i32, Logical>,
    work: Rectangle<i32, Logical>,
}

impl Seat {
    fn is_in(&self, space: usize, display: &Output) -> bool {
        self.space == space && self.display == *display
    }
}

fn piece(window: &Window) -> &Piece {
    window.user_data().get_or_insert(Piece::default)
}

fn seated_in(window: &Window, space: usize, display: &Output) -> Option<usize> {
    let seat = piece(window).seat.borrow();
    let here = seat.as_ref().filter(|seat| seat.is_in(space, display))?;
    Some(here.order)
}

pub fn arranged(window: &Window) -> bool {
    piece(window).arranged.get()
}

pub fn concealed(window: &Window) -> bool {
    piece(window).concealed.get()
}

pub fn bare(window: &Window) -> bool {
    piece(window).bare.get()
}

pub fn plain(window: &Window) -> bool {
    piece(window).plain.get()
}

pub fn edged(window: &Window) -> bool {
    piece(window).edged.get() && !arranged(window)
}

pub fn display_of<'a>(
    window: &Window,
    frames: &'a [Frames],
    mirrors: &[(Output, Output)],
) -> Option<&'a Output> {
    let display = piece(window).display.borrow();
    let display = display.as_ref()?;
    let mirrors = mirrors.iter().any(|(mirror, _)| mirror == display);
    let mut outputs = frames.iter().map(|frames| &frames.output);
    outputs.find(|output| *output == display && !mirrors)
}

pub fn screen_of(window: &Window) -> Option<Rectangle<i32, Logical>> {
    let display = piece(window).display.borrow();
    display.as_ref().map(output_geometry)
}

pub fn pinned(window: &Window) -> bool {
    piece(window).display.borrow().is_some()
}

pub fn front_to_back(desktop: &Space<Window>) -> impl Iterator<Item = &Window> {
    let free = desktop.elements().rev().filter(|window| !arranged(window));
    free.chain(desktop.elements().rev().filter(|window| arranged(window)))
}

fn tiles_by_nature(window: &Window) -> bool {
    window.alive()
        && placed(window)
        && !is_full_screen(window)
        && !waiting(window)
        && !attached(window)
        && window.panel().is_none()
        && !system_window(window)
        && window.resizable()
        && !fixed_width(window)
}

fn allowed(window: &Window, target: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
    let (min, max) = size_limits(window);
    let wanted = window.client_size(target.size);
    let within = |length: i32, min: i32, max: i32| match max {
        0 => length.max(min),
        max => length.min(max).max(min),
    };
    let bar = target.size - wanted;
    let size = (
        within(wanted.w, min.w, max.w),
        within(wanted.h, min.h, max.h),
    );
    Rectangle::new(target.loc, bar + size.into())
}

fn renumbered(rules: &[LayoutRule], before: &[usize], now: &[usize]) -> Vec<LayoutRule> {
    let removed = before.iter().filter(|space| !now.contains(space)).count() as u32;
    let moved = |number: u32| match before.get(number.checked_sub(1)? as usize) {
        Some(space) => Some(now.iter().position(|other| other == space)? as u32 + 1),
        None => Some(number - removed),
    };
    let followed = |rule: &LayoutRule| {
        let desktop = match rule.desktop {
            Some(number) => Some(moved(number)?),
            None => None,
        };
        Some(LayoutRule {
            desktop,
            ..rule.clone()
        })
    };
    rules.iter().filter_map(followed).collect()
}

impl Mosaic {
    pub fn load() -> Mosaic {
        Mosaic {
            settings: Tiling::load(),
            firefox_styled: OtherDesktops::load().firefox_traffic_lights,
            stale: true,
            seen: 0,
            seated: false,
            readings: 0,
            resizing: false,
            desktops: Vec::new(),
            layouts: Vec::new(),
        }
    }

    pub fn settings(&self) -> &Tiling {
        &self.settings
    }

    pub fn readings(&self) -> u32 {
        self.readings
    }

    fn in_use(&self) -> bool {
        let chosen = [&self.settings.own_layouts, &self.settings.rules];
        self.seated || self.settings.automatic || chosen.iter().any(|rules| !rules.is_empty())
    }

    fn chosen(&self, display: &str, desktop: u32) -> SpaceLayout {
        match self.settings.layout_of(display, desktop) {
            SpaceLayout::Tabs => SpaceLayout::MainAndStack,
            SpaceLayout::FloatingTabs => SpaceLayout::Floating,
            layout => layout,
        }
    }

    fn measures(&self) -> Measures {
        Measures {
            window_gap: self.settings.window_gap.into(),
            edge_gap: self.settings.edge_gap.into(),
            lone_without_gaps: self.settings.lone_window_without_gaps,
            main_width: self.settings.main_width,
        }
    }

    pub fn look(&self, unfolded: f64) -> TiledLook {
        let settings = &self.settings;
        let color = settings
            .border_color
            .map(|[r, g, b]| Rgba { r, g, b, a: 1.0 });
        let dim = f64::from(u8::from(settings.dim_inactive)) * (1.0 - unfolded.clamp(0.0, 1.0));
        TiledLook {
            border: settings.border.then_some((settings.border_width, color)),
            dim: dim as f32,
        }
    }

    pub fn reread_apps(&mut self) {
        self.readings += 1;
        self.stale = true;
    }
}

impl State {
    pub fn reload_tiling(&mut self) {
        self.mosaic.settings = Tiling::load();
        self.mosaic.firefox_styled = OtherDesktops::load().firefox_traffic_lights;
        self.mosaic.desktops = self.desktops_in_order();
        self.mosaic.layouts.clear();
        self.mosaic.reread_apps();
    }

    pub fn unpin(&mut self, window: &Window) {
        let piece = piece(window);
        piece.arranged.set(false);
        piece.display.take();
        self.mosaic.stale = true;
    }

    fn desktops_in_order(&self) -> Vec<usize> {
        let desktops = self.desktops.iter();
        desktops
            .filter(|entry| full_screen_window(entry).is_none())
            .map(Space::id)
            .collect()
    }

    pub fn desktops_keep_their_numbers(&self) -> bool {
        self.mosaic.settings.desktops_are_numbered_by_rule()
    }

    pub fn settle_mosaic(&mut self) {
        if !self.mosaic.in_use() {
            return;
        }
        let seen = self.mosaic_seen();
        if !std::mem::take(&mut self.mosaic.stale) && seen == self.mosaic.seen {
            return;
        }
        self.mosaic.seen = seen;
        self.follow_desktop_numbers();
        self.arrange_mosaic();
    }

    fn mosaic_seen(&self) -> u64 {
        let mut seen = DefaultHasher::new();
        (self.dock.separate_spaces, self.mirrors.len()).hash(&mut seen);
        for output in self.outputs() {
            let corner = output.current_location();
            let work = self.work_area_of(output).unwrap_or_default();
            (corner.x, corner.y, work.loc.x, work.loc.y).hash(&mut seen);
            (work.size.w, work.size.h).hash(&mut seen);
        }
        for desktop in &self.desktops {
            (desktop.id(), desktop.elements().len()).hash(&mut seen);
            for window in desktop.elements() {
                let nature = (tiles_by_nature(window), window.draws_own_bar());
                (window.id(), nature).hash(&mut seen);
            }
        }
        seen.finish()
    }

    fn follow_desktop_numbers(&mut self) {
        let now = self.desktops_in_order();
        let before = std::mem::replace(&mut self.mosaic.desktops, now);
        let own = &self.mosaic.settings.own_layouts;
        if before.is_empty() || before == self.mosaic.desktops || own.is_empty() {
            return;
        }
        let followed = renumbered(own, &before, &self.mosaic.desktops);
        if followed == *own {
            return;
        }
        if let Err(error) = Tiling::store_own_layouts(&followed) {
            tracing::warn!(%error, "the layouts did not follow their desktops");
        }
        self.mosaic.settings.own_layouts = followed;
        self.mosaic.readings += 1;
    }

    fn arrange_mosaic(&mut self) {
        let displays: Vec<(Output, String)> = self
            .outputs()
            .filter(|output| self.mirror_source(output).is_none())
            .map(|output| (output.clone(), identity(output)))
            .collect();
        self.mosaic.layouts.clear();
        for entry in 0..self.desktops.len() {
            let number = desktop_of(&self.desktops, entry);
            for (display, name) in &displays {
                let layout = number.map_or(SpaceLayout::Floating, |number| {
                    self.mosaic.chosen(name, number)
                });
                let space = self.desktops[entry].id();
                self.mosaic.layouts.push((space, display.clone(), layout));
                self.arrange_space(entry, display, layout);
            }
            self.follow_sheets(entry);
        }
        let minimized = self.minimized.iter().map(|minimized| &minimized.window);
        let away = minimized.chain(self.hidden.iter().map(|hidden| &hidden.window));
        for window in away.clone() {
            piece(window).arranged.set(false);
            piece(window).concealed.set(false);
        }
        let has_seat = |window: &Window| piece(window).seat.borrow().is_some();
        let here = self.desktops.iter().flat_map(Space::elements);
        self.mosaic.seated = here.chain(away).any(has_seat);
        self.needs_redraw = true;
        self.rearrange_expansion();
    }

    fn arrange_space(&mut self, entry: usize, display: &Output, layout: SpaceLayout) {
        let space = self.desktops[entry].id();
        let (mut row, mut new, mut leaving) = (Vec::new(), Vec::new(), Vec::new());
        for window in self.desktops[entry].elements() {
            if self.window_output(window) != *display {
                continue;
            }
            let tiles = layout != SpaceLayout::Floating
                && tiles_by_nature(window)
                && !self.stays_loose(window);
            match seated_in(window, space, display) {
                Some(_) if tiles => row.push(window.clone()),
                _ if piece(window).carried.get() => {}
                _ if tiles => new.push(window.clone()),
                _ if piece(window).seat.borrow().is_some() => leaving.push(window.clone()),
                _ => {}
            }
        }
        for window in leaving {
            self.leave_seat(&window, display);
        }
        let mut active = row.last().cloned();
        row.sort_by_key(|window| (seated_in(window, space, display), arranged(window)));
        new.sort_by_key(|window| window.id());
        for window in new {
            self.take_seat(&window, space, display);
            let at = match self.mosaic.settings.new_windows {
                NewWindows::AtTheEnd => row.len(),
                NewWindows::AsMain => 0,
                NewWindows::AfterActive => row
                    .iter()
                    .position(|other| active.as_ref() == Some(other))
                    .map_or(row.len(), |active| active + 1),
            };
            active = Some(window.clone());
            row.insert(at, window);
        }
        let Some(work) = self.work_area_of(display).filter(|_| !row.is_empty()) else {
            return;
        };
        let front = self.desktops[entry]
            .elements()
            .rev()
            .find_map(|window| row.iter().position(|seated| seated == window))
            .unwrap_or(0);
        let frames = layout::frames(layout, work, row.len(), front, self.mosaic.measures());
        for (order, (window, frame)) in row.iter().zip(frames).enumerate() {
            if let Some(seat) = &mut *piece(window).seat.borrow_mut() {
                seat.order = order;
            }
            if piece(window).carried.get() {
                continue;
            }
            piece(window).display.replace(Some(display.clone()));
            let concealed = layout == SpaceLayout::OneAtATime && order != front;
            self.conceal(entry, window, concealed);
            self.seat_at(window, frame);
        }
    }

    fn stays_loose(&self, window: &Window) -> bool {
        let settings = &self.mosaic.settings;
        if settings.loose_apps.is_empty() {
            return false;
        }
        let known = &piece(window).loose;
        if let Some((_, loose)) = known.get().filter(|(at, _)| *at == self.mosaic.readings) {
            return loose;
        }
        let app_id = app_id_of(window).unwrap_or_default();
        let command = command_of(window);
        let loose = settings.leaves_loose(&app_id, command.iter().map(String::as_str));
        known.set(Some((self.mosaic.readings, loose)));
        loose
    }

    fn take_seat(&self, window: &Window, space: usize, display: &Output) {
        let corner = output_geometry(display).loc;
        let from_corner =
            |area: Rectangle<i32, Logical>| Rectangle::new(area.loc - corner, area.size);
        let mut seat = piece(window).seat.borrow_mut();
        let free = seat.take().map_or_else(
            || Free {
                frame: from_corner(self.frame_of(window).unwrap_or_default()),
                work: from_corner(self.work_area_of(display).unwrap_or_default()),
            },
            |seat| seat.free,
        );
        *seat = Some(Seat {
            space,
            display: display.clone(),
            order: 0,
            free,
        });
    }

    fn frame_of(&self, window: &Window) -> Option<Rectangle<i32, Logical>> {
        let mut entries = self.desktops.iter();
        requested_frame(window).or_else(|| entries.find_map(|entry| entry.element_geometry(window)))
    }

    fn leave_seat(&mut self, window: &Window, display: &Output) {
        let piece = piece(window);
        piece.arranged.set(false);
        if is_full_screen(window) || waiting(window) {
            if undress_in_full_screen(window) {
                send_changed_state(window);
            }
            return;
        }
        undress(window);
        let Some(seat) = piece.seat.take() else {
            return;
        };
        mark_maximized(window.toplevel().unwrap(), filled(window));
        let corner = output_geometry(display).loc;
        let on_display =
            |area: Rectangle<i32, Logical>| Rectangle::new(area.loc + corner, area.size);
        let before = on_display(seat.free.frame);
        let work = self.work_area_of(display).unwrap_or_default();
        let kept = kept_inside(before, on_display(seat.free.work), work);
        let size = match fits(window, window.client_size(kept.size)) {
            true => kept.size,
            false => before.size,
        };
        self.glide(window, Rectangle::new(kept.loc, size));
    }

    fn seat_at(&mut self, window: &Window, target: Rectangle<i32, Logical>) {
        if self.mosaic.resizing && requested_frame(window).is_some() {
            self.mosaic.stale = true;
            return;
        }
        let piece = piece(window);
        let fresh = !piece.arranged.replace(true);
        let dressed = dress(
            window,
            Dress {
                bare: !self.mosaic.settings.title_bars,
                buttons: self.mosaic.settings.window_buttons,
                tabbed: false,
                firefox_styled: self.mosaic.firefox_styled,
            },
        );
        if fresh {
            mark_maximized(window.toplevel().unwrap(), false);
        }
        let same = piece.target.replace(target) == target;
        let there = self.frame_of(window).map(|frame| frame.loc) == Some(target.loc);
        if fresh || dressed || !same || !there {
            self.glide(window, allowed(window, target));
        }
    }

    fn glide(&mut self, window: &Window, target: Rectangle<i32, Logical>) {
        let mut entries = self.desktops.iter();
        let Some(from) = entries.find_map(|entry| entry.element_geometry(window)) else {
            return;
        };
        if self.mosaic.resizing {
            return self.move_resize(window, target);
        }
        let seen = self.shows(window) && !concealed(window);
        if !seen || !drawn_before(window) {
            let free = target.size - from.size;
            let loc = match seen {
                true => target.loc + free.downscale(2).to_point(),
                false => target.loc,
            };
            self.relocate(window, loc);
            return self.move_resize(window, target);
        }
        match requested_frame(window).is_none() && target.size == from.size {
            true => {
                self.relocate(window, target.loc);
                send_changed_state(window);
            }
            false => self.move_resize(window, target),
        }
        self.animate_frame(window, from, false);
    }

    fn follow_sheets(&self, entry: usize) {
        let desktop = &self.desktops[entry];
        for window in desktop.elements().filter(|window| !arranged(window)) {
            let parent = sheet_root(desktop, window);
            let display = match arranged(parent) {
                true => piece(parent).display.borrow().clone(),
                false => None,
            };
            self.conceal(entry, window, display.is_some() && concealed(parent));
            piece(window).display.replace(display);
        }
    }

    fn conceal(&self, entry: usize, window: &Window, hide: bool) {
        if piece(window).concealed.replace(hide) == hide {
            return;
        }
        let toplevel = window.toplevel().unwrap();
        if hide {
            dismiss_popups_of(toplevel.wl_surface());
            if !self.recorded_windows().any(|recorded| recorded == window) {
                suspend(window, &self.output);
            }
        } else if self.shown(entry) {
            toplevel.with_pending_state(|state| {
                state.states.unset(ToplevelState::Suspended);
            });
            send_changed_state(window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_follows_its_desktop_goes_away_with_it_and_waits_for_one_that_is_not_there_yet() {
        let rule = |desktop, layout| LayoutRule {
            display: Some("one".to_owned()),
            desktop: Some(desktop),
            layout,
        };
        let rules = [
            rule(1, SpaceLayout::Grid),
            rule(2, SpaceLayout::Ribbon),
            rule(5, SpaceLayout::Columns),
        ];
        let followed = |before: &[usize], now: &[usize]| renumbered(&rules, before, now);
        assert_eq!(
            followed(&[7, 8, 9], &[8, 9, 7]),
            [
                rule(3, SpaceLayout::Grid),
                rule(1, SpaceLayout::Ribbon),
                rule(5, SpaceLayout::Columns)
            ]
        );
        assert_eq!(
            followed(&[7, 8], &[8]),
            [rule(1, SpaceLayout::Ribbon), rule(4, SpaceLayout::Columns)]
        );
        assert_eq!(followed(&[7], &[7, 8]), rules);
    }
}
