use limitless::server::arrange::limitless_arrange_v1::limitless_arrange_v1::Layout;
use smithay::utils::{Logical, Point, Rectangle, SERIAL_COUNTER};

use super::layout::{Side, distance, main_width_at};
use super::*;
use crate::windows::tile_drag::{FREE, Seam};
use crate::windows::tiling::leave_tile;
use crate::windows::window_grab::left_under_pointer;

fn target(window: &Window) -> Rectangle<i32, Logical> {
    piece(window).target.get()
}

fn swap_seats(one: &Window, other: &Window) {
    let (mut one, mut other) = (piece(one).seat.borrow_mut(), piece(other).seat.borrow_mut());
    if let (Some(one), Some(other)) = (&mut *one, &mut *other) {
        std::mem::swap(&mut one.order, &mut other.order);
    }
}

impl State {
    pub fn layout_on(&self, display: &Output) -> SpaceLayout {
        let space = self.desktops[self.current_on(display)].id();
        let mut known = self.mosaic.layouts.iter();
        known
            .find(|(known, output, _)| *known == space && output == display)
            .map_or(SpaceLayout::Floating, |(.., layout)| *layout)
    }

    pub(super) fn seats_on(
        &self,
        display: &Output,
        kind: fn(&Window) -> bool,
    ) -> impl Iterator<Item = &Window> {
        let desktop = &self.desktops[self.current_on(display)];
        let here = move |window: &&Window| {
            kind(window) && seated_in(window, desktop.id(), display).is_some()
        };
        desktop.elements().rev().filter(here)
    }

    pub(super) fn active_seat(
        &self,
        display: &Output,
        kind: fn(&Window) -> bool,
    ) -> Option<Window> {
        let top = self.top_window_on(display)?;
        let root = sheet_root(&self.desktops[self.current_on(display)], &top);
        kind(root).then(|| root.clone())
    }

    fn tab_beside(&self, window: &Window, side: Side) -> Option<Window> {
        let at = tabs(window)?.place_of(window)?;
        match side {
            Side::Left => self.tab_window(window, at.checked_sub(1)?),
            Side::Right => self.tab_window(window, at + 1),
            _ => None,
        }
    }

    fn beside(&self, display: &Output, window: &Window, side: Side) -> Option<Window> {
        if let Some(tab) = self.tab_beside(window, side) {
            return Some(tab);
        }
        let mut others = self
            .seats_on(display, arranged)
            .filter(|other| *other != window);
        let found = match self.layout_on(display) {
            SpaceLayout::OneAtATime => {
                let wanted = match side {
                    Side::Left | Side::Above => order(window)?.checked_sub(1)?,
                    Side::Right | Side::Below => order(window)? + 1,
                };
                others.find(|other| order(other) == Some(wanted))
            }
            _ => others
                .filter_map(|other| Some((other, distance(target(window), target(other), side)?)))
                .min_by_key(|(_, distance)| *distance)
                .map(|(other, _)| other),
        };
        found.cloned()
    }

    fn steer_group(&mut self, display: &Output, layout: Layout) -> bool {
        let Some(active) = self.active_seat(display, floats) else {
            return false;
        };
        let (side, slides) = match layout {
            Layout::Left => (Side::Left, false),
            Layout::Right => (Side::Right, false),
            Layout::LeftRight => (Side::Left, true),
            Layout::RightLeft => (Side::Right, true),
            _ => return false,
        };
        let tab = self.tab_beside(&active, side);
        if slides {
            if let Some(tab) = &tab {
                swap_seats(&active, tab);
                self.mosaic.stale = true;
            }
            return tabs(&active).is_some();
        }
        let next = tab.or_else(|| self.group_beside(display, &active, side));
        if let Some(next) = &next {
            self.focus_window(next, SERIAL_COUNTER.next_serial());
        }
        next.is_some() || tabs(&active).is_some()
    }

    pub fn focus_beside(&mut self, layout: Layout) -> bool {
        let display = self.active_output();
        if self.layout_on(&display) == SpaceLayout::FloatingTabs {
            return self.steer_group(&display, layout);
        }
        let side = match layout {
            Layout::Left => Side::Left,
            Layout::Right => Side::Right,
            Layout::Top => Side::Above,
            Layout::Bottom => Side::Below,
            _ => return false,
        };
        if self.layout_on(&display) == SpaceLayout::Floating {
            return false;
        }
        let next = match self.active_seat(&display, arranged) {
            Some(active) => self.beside(&display, &active, side),
            None => self.seats_on(&display, arranged).next().cloned(),
        };
        if let Some(next) = next {
            self.focus_window(&next, SERIAL_COUNTER.next_serial());
        }
        true
    }

    pub fn move_beside(&mut self, layout: Layout) {
        let side = match layout {
            Layout::Left | Layout::LeftRight => Side::Left,
            Layout::Right | Layout::RightLeft => Side::Right,
            Layout::Top | Layout::TopBottom => Side::Above,
            Layout::Bottom | Layout::BottomTop => Side::Below,
            _ => return,
        };
        let display = self.active_output();
        let Some(active) = self.active_seat(&display, arranged) else {
            return;
        };
        if let Some(other) = self.beside(&display, &active, side) {
            swap_seats(&active, &other);
            self.mosaic.stale = true;
        }
    }

    pub fn carry(&mut self, window: &Window) -> bool {
        let piece = piece(window);
        if piece.floats.get() {
            if !piece.carried.get() {
                let tied = self.tied_to(window);
                tied.iter()
                    .for_each(|mate| super::piece(mate).carried.set(true));
            }
            return false;
        }
        piece.carried.set(true);
        piece.arranged.set(false);
        piece.display.take();
        self.mosaic.stale |= piece.tabs.take().is_some();
        piece.seat.borrow().is_some()
    }

    pub fn end_carry(&mut self) {
        let minimized = self.minimized.iter().flat_map(Minimized::windows);
        let away = minimized.chain(self.hidden.iter().map(|hidden| &hidden.window));
        for window in self.desktops.iter().flat_map(Space::elements).chain(away) {
            piece(window).carried.set(false);
        }
        self.mosaic.stale = true;
    }

    fn tile_to_swap(&self, window: &Window, at: Point<f64, Logical>) -> Option<&Window> {
        let display = self.output_at(at)?;
        let space = self.desktops[self.current_on(display)].id();
        seated_in(window, space, display)?;
        let holds = |window: &Window| target(window).to_f64().contains(at);
        let mut tiles = self.seats_on(display, arranged);
        tiles.find(|other| holds(other) && !holds(window))
    }

    pub fn aimed_tile(
        &self,
        window: &Window,
        at: Point<f64, Logical>,
    ) -> Option<Rectangle<i32, Logical>> {
        self.tile_to_swap(window, at).map(target)
    }

    pub fn aimed_strip(
        &self,
        window: &Window,
        at: Point<f64, Logical>,
    ) -> Option<Rectangle<i32, Logical>> {
        self.slot_under(window, at).map(|(.., strip)| strip)
    }

    pub fn drop_carried(&mut self, window: &Window, at: Point<f64, Logical>) {
        if self.expansion.open
            || !carried(window)
            || !tiles_by_nature(window)
            || self.stays_loose(window)
        {
            return;
        }
        if let Some((other, place, _)) = self.slot_under(window, at) {
            return self.join(window, &other, place);
        }
        let display = self.output_at(at).unwrap_or(&self.output).clone();
        let layout = self.layout_on(&display);
        let seated = piece(window).seat.borrow().is_some();
        if layout == SpaceLayout::Floating && !seated {
            return;
        }
        let other = self.tile_to_swap(window, at).cloned();
        self.bring_tied(window, &display);
        let free = FREE.contains(&layout);
        if floats(window) {
            self.remember_place(window, &display);
        } else if free {
            self.free_under_pointer(window, &display, at);
        }
        if layout == SpaceLayout::FloatingTabs {
            return self.set_down(window, &display);
        }
        if free {
            return;
        }
        let space = self.desktops[self.current_on(&display)].id();
        let own = seated_in(window, space, &display).is_some();
        match other {
            Some(other) => swap_seats(window, &other),
            None if own && target(window).to_f64().contains(at) => {}
            None => {
                self.take_seat(window, space, &display);
                set_order(window, usize::MAX);
            }
        }
    }

    pub fn leave_arrangement(&mut self, window: &Window) -> Option<Rectangle<i32, Logical>> {
        let display = self.window_output(window);
        let grouped = self.layout_on(&display) == SpaceLayout::FloatingTabs;
        let floated = floats(window);
        if floated {
            self.bring_tied(window, &display);
        }
        let seat = match floated && grouped {
            true => None,
            false => piece(window).seat.take(),
        };
        if seat.is_some() {
            piece(window).floats.set(false);
            piece(window).tabs.take();
            undress(window);
        }
        if grouped {
            self.set_down(window, &display);
        }
        let seat = seat.filter(|_| !floated)?;
        let corner = output_geometry(&display).loc;
        let Rectangle { loc, size } = seat.free.frame;
        Some(Rectangle::new(loc + corner, size))
    }

    fn free_under_pointer(&self, window: &Window, display: &Output, at: Point<f64, Logical>) {
        let Some(frame) = self.frame_of(window) else {
            return;
        };
        let corner = output_geometry(display).loc;
        let work = self.work_area_of(display).unwrap_or_default();
        if let Some(seat) = &mut *piece(window).seat.borrow_mut() {
            let size = leave_tile(window).unwrap_or(seat.free.frame.size);
            let left = left_under_pointer(frame.loc.x, frame.size.w, size.w, at.x);
            let corner_within =
                |at: i32, length: i32, from: i32, room: i32| at.min(from + room - length).max(from);
            let loc = Point::from((
                corner_within(left, size.w, work.loc.x, work.size.w),
                corner_within(frame.loc.y, size.h, work.loc.y, work.size.h),
            ));
            seat.free = Free {
                frame: Rectangle::new(loc - corner, size),
                work: Rectangle::new(work.loc - corner, work.size),
            };
        }
    }

    pub fn main_seam_under(&self, location: Point<f64, Logical>) -> Option<Seam> {
        let display = self.output_at(location)?;
        let main_beside = match self.layout_on(display) {
            SpaceLayout::MainAndStack => true,
            SpaceLayout::Tabs => self.mosaic.settings.main_beside_tabs,
            _ => false,
        };
        if !main_beside
            || self
                .window_under(location)
                .is_some_and(|(window, _)| !arranged(window))
        {
            return None;
        }
        let main = self
            .seats_on(display, arranged)
            .find(|tile| order(tile) == Some(0))?;
        let gap = self.mosaic.measures().window_gap;
        let reach = gap.max(design::TILE_HANDLE_REACH);
        let area = target(main);
        let strip = Rectangle::new(
            (area.loc.x + area.size.w + (gap - reach) / 2, area.loc.y).into(),
            (reach, area.size.h).into(),
        );
        if !strip.to_f64().contains(location) {
            return None;
        }
        let toward = |tile: &Window| if tile == main { 1 } else { -1 };
        let tiles = self.seats_on(display, arranged);
        let windows: Vec<_> = tiles.map(|tile| (tile.clone(), toward(tile))).collect();
        (windows.len() > 1).then_some(Seam {
            upright: true,
            gap,
            windows,
        })
    }

    pub fn focus_crossed(&mut self, from: Point<f64, Logical>, to: Point<f64, Logical>) {
        if !self.mosaic.settings.focus_follows_pointer
            || self.seat.get_pointer().unwrap().is_grabbed()
            || self.expansion.open
            || self.expansion.revealed
            || self.editing()
            || self.lock.locked()
            || self.exclusive_surface().is_some()
            || self.shell_under(to).is_some()
        {
            return;
        }
        let tile = |at| {
            let (window, _) = self.window_under(at)?;
            arranged(window).then_some(window)
        };
        let entered = tile(to).filter(|entered| tile(from) != Some(*entered));
        if let Some(entered) = entered.cloned() {
            self.focus_window(&entered, SERIAL_COUNTER.next_serial());
        }
    }

    pub fn main_edge(&self, main: &Window) -> f64 {
        let area = target(main);
        f64::from(area.loc.x + area.size.w) + f64::from(self.mosaic.measures().window_gap) / 2.0
    }

    pub fn drag_main_edge(&mut self, main: &Window, edge: f64) {
        let display = self.window_output(main);
        let Some(work) = self.work_area_of(&display) else {
            return;
        };
        let (count, measures) = (
            self.seats_on(&display, arranged).count(),
            self.mosaic.measures(),
        );
        self.mosaic.settings.main_width = main_width_at(work, count, measures, edge);
        self.mosaic.resizing = true;
        self.mosaic.stale = true;
    }

    pub fn keep_main_width(&mut self) {
        if !std::mem::take(&mut self.mosaic.resizing) {
            return;
        }
        self.mosaic.stale = true;
        let width = self.mosaic.settings.main_width;
        std::thread::spawn(move || {
            if let Err(error) = config::store("tiling", "main-width", width) {
                tracing::warn!(%error, "the width of the main window was not stored");
            }
        });
    }
}
