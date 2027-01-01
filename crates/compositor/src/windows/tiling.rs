use std::cell::Cell;

use smithay::backend::input::InputTime;
use smithay::output::Output;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State as ToplevelState;
use smithay::utils::{FrameExtents, IsAlive, Logical, Point, Rectangle, Serial, Size};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::{SurfaceCachedState, ToplevelSurface};

use crate::displays::output_geometry;
use crate::state::State;
use crate::windows::frame::Window;
use crate::windows::mosaic::{arranged, concealed, tab_bar_below};
use crate::windows::placement::location;
use crate::windows::sheet::center_sheets;
use crate::windows::window_grab::{WindowGrab, acked};
use crate::workspaces::desktops::send_changed_state;
use crate::workspaces::full_screen::{Pace, double_click, is_full_screen, zoom_length};

const MARGIN: i32 = design::WINDOW_TILE_MARGIN;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tile {
    Fill,
    Center,
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

pub const LEFT_RIGHT: &[Tile] = &[Tile::Left, Tile::Right];
pub const RIGHT_LEFT: &[Tile] = &[Tile::Right, Tile::Left];
pub const TOP_BOTTOM: &[Tile] = &[Tile::Top, Tile::Bottom];
pub const BOTTOM_TOP: &[Tile] = &[Tile::Bottom, Tile::Top];
pub const QUARTERS: &[Tile] = &[
    Tile::TopLeft,
    Tile::TopRight,
    Tile::BottomLeft,
    Tile::BottomRight,
];

type SavedFrame = Cell<Option<(Rectangle<i32, Logical>, Tile)>>;
type PendingMove = Cell<Option<(Serial, Point<i32, Logical>)>>;

#[derive(Default)]
struct FittedArea(Cell<Option<Rectangle<i32, Logical>>>);

fn tiled_frame(
    free: Rectangle<i32, Logical>,
    size: Size<i32, Logical>,
    tile: Tile,
) -> Rectangle<i32, Logical> {
    let margin = Size::from((MARGIN, MARGIN));
    let area = free - FrameExtents::new(MARGIN, MARGIN, MARGIN, MARGIN);
    let first = (area.size - margin) / 2;
    let second = area.size - first - margin;
    let second_loc = area.loc + first.to_point() + margin.to_point();
    let quarter = |right: bool, bottom: bool| {
        Rectangle::new(
            (
                if right { second_loc.x } else { area.loc.x },
                if bottom { second_loc.y } else { area.loc.y },
            )
                .into(),
            (
                if right { second.w } else { first.w },
                if bottom { second.h } else { first.h },
            )
                .into(),
        )
    };
    match tile {
        Tile::Fill => area,
        Tile::Center => Rectangle::new(location(free, size, Some(free), None), size),
        Tile::Left => Rectangle::new(area.loc, (first.w, area.size.h).into()),
        Tile::Right => Rectangle::new(
            (second_loc.x, area.loc.y).into(),
            (second.w, area.size.h).into(),
        ),
        Tile::Top => Rectangle::new(area.loc, (area.size.w, first.h).into()),
        Tile::Bottom => Rectangle::new(
            (area.loc.x, second_loc.y).into(),
            (area.size.w, second.h).into(),
        ),
        Tile::TopLeft => quarter(false, false),
        Tile::TopRight => quarter(true, false),
        Tile::BottomLeft => quarter(false, true),
        Tile::BottomRight => quarter(true, true),
    }
}

fn filled_frame(
    free: Rectangle<i32, Logical>,
    frame: Rectangle<i32, Logical>,
    fixed_width: bool,
) -> Rectangle<i32, Logical> {
    let area = tiled_frame(free, frame.size, Tile::Fill);
    match fixed_width {
        true => Rectangle::new(
            (frame.loc.x, area.loc.y).into(),
            (frame.size.w, area.size.h).into(),
        ),
        false => area,
    }
}

fn tile_frame(
    free: Rectangle<i32, Logical>,
    frame: Rectangle<i32, Logical>,
    tile: Tile,
    fixed_width: bool,
) -> Rectangle<i32, Logical> {
    match tile {
        Tile::Fill => filled_frame(free, frame, fixed_width),
        tile => tiled_frame(free, frame.size, tile),
    }
}

pub fn requested_frame(window: &Window) -> Option<Rectangle<i32, Logical>> {
    let (_, location) = window.user_data().get::<PendingMove>()?.get()?;
    let size = window
        .toplevel()
        .unwrap()
        .with_pending_state(|state| state.size)?;
    Some(Rectangle::new(
        location,
        size + Size::from((0, window.bar())),
    ))
}

pub fn hold_to(window: &Window, target: Rectangle<i32, Logical>) {
    let size = window.client_size(target.size);
    let toplevel = window.toplevel().unwrap();
    toplevel.with_pending_state(|state| state.size = Some(size));
    let serial = toplevel.send_configure();
    let pending = window.user_data().get_or_insert(PendingMove::default);
    pending.set(Some((serial, target.loc)));
}

fn kept_on_axis(start: i32, length: i32, before: (i32, i32), after: (i32, i32)) -> (i32, i32) {
    match (start >= before.0, start + length <= before.1) {
        (true, true) => {
            let kept = start.min(after.1 - length).max(after.0);
            (kept, length.min(after.1 - kept))
        }
        (true, false) => (start.max(after.0), length),
        (false, _) => (start, length),
    }
}

pub fn kept_inside(
    frame: Rectangle<i32, Logical>,
    before: Rectangle<i32, Logical>,
    after: Rectangle<i32, Logical>,
) -> Rectangle<i32, Logical> {
    let ends = |area: Rectangle<i32, Logical>| {
        let end = area.loc + area.size.to_point();
        ((area.loc.x, end.x), (area.loc.y, end.y))
    };
    let ((before_x, before_y), (after_x, after_y)) = (ends(before), ends(after));
    let (x, w) = kept_on_axis(frame.loc.x, frame.size.w, before_x, after_x);
    let (y, h) = kept_on_axis(frame.loc.y, frame.size.h, before_y, after_y);
    Rectangle::new((x, y).into(), (w, h).into())
}

pub fn fixed_width(window: &Window) -> bool {
    let (min, max) = size_limits(window);
    min.w > 0 && min.w == max.w
}

fn within_limits(
    size: Size<i32, Logical>,
    min: Size<i32, Logical>,
    max: Size<i32, Logical>,
) -> bool {
    let within = |length: i32, min: i32, max: i32| length >= min && (max == 0 || length <= max);
    within(size.w, min.w, max.w) && within(size.h, min.h, max.h)
}

pub fn size_limits(window: &Window) -> (Size<i32, Logical>, Size<i32, Logical>) {
    with_states(window.toplevel().unwrap().wl_surface(), |states| {
        let mut guard = states.cached_state.get::<SurfaceCachedState>();
        let cached = guard.current();
        (cached.min_size, cached.max_size)
    })
}

pub fn fits(window: &Window, size: Size<i32, Logical>) -> bool {
    let (min, max) = size_limits(window);
    within_limits(size, min, max)
}

pub fn filled(window: &Window) -> bool {
    let saved = window.user_data().get::<SavedFrame>().and_then(Cell::get);
    saved.is_some_and(|(_, tile)| tile == Tile::Fill) && !arranged(window)
}

pub fn mark_maximized(toplevel: &ToplevelSurface, maximized: bool) -> bool {
    toplevel.with_pending_state(|state| match maximized {
        true => state.states.set(ToplevelState::Maximized),
        false => state.states.unset(ToplevelState::Maximized),
    })
}

pub fn forget_size(toplevel: &ToplevelSurface) {
    toplevel.with_pending_state(|state| {
        if !state.states.contains(ToplevelState::Maximized) {
            state.size = None;
        }
    });
}

fn own_size(
    asked: Option<Size<i32, Logical>>,
    answered: Option<Size<i32, Logical>>,
    own: Size<i32, Logical>,
) -> Option<Size<i32, Logical>> {
    match answered {
        Some(answered) if asked.is_none_or(|asked| asked == answered) => Some(own),
        _ => asked,
    }
}

pub fn keep_own_size(window: &Window) {
    if requested_frame(window).is_some() {
        return;
    }
    let fixed = [ToplevelState::Maximized, ToplevelState::Fullscreen];
    let toplevel = window.toplevel().unwrap();
    let answered = toplevel.with_committed_state(|state| {
        state
            .filter(|state| !fixed.iter().any(|fixed| state.states.contains(*fixed)))
            .and_then(|state| state.size)
    });
    let own = window.client_geometry().size;
    toplevel.with_pending_state(|state| {
        if !fixed.iter().any(|fixed| state.states.contains(*fixed)) {
            state.size = own_size(state.size, answered, own);
        }
    });
}

pub fn tile_target(
    window: &Window,
    frame: Rectangle<i32, Logical>,
    tile: Tile,
    free: Rectangle<i32, Logical>,
) -> Option<Rectangle<i32, Logical>> {
    let target = tile_frame(free, frame, tile, fixed_width(window));
    fits(window, window.client_size(target.size)).then_some(target)
}

pub fn tiled(window: &Window) -> bool {
    let saved = window.user_data().get::<SavedFrame>().and_then(Cell::get);
    saved.is_some_and(|(_, tile)| tile != Tile::Fill) && !arranged(window)
}

pub fn forget_tile(window: &Window) {
    if let Some(saved) = window.user_data().get::<SavedFrame>() {
        saved.set(None);
    }
}

pub fn share_tile(from: &Window, to: &Window) {
    let saved = from.user_data().get::<SavedFrame>().and_then(Cell::get);
    to.user_data().get_or_insert(SavedFrame::default).set(saved);
}

pub fn leave_tile(window: &Window) -> Option<Size<i32, Logical>> {
    mark_maximized(window.toplevel().unwrap(), false);
    let (saved, _) = window.user_data().get::<SavedFrame>()?.take()?;
    Some(saved.size)
}

impl State {
    pub fn tile(&mut self, tile: Tile) {
        if let Some((window, frame)) = self.tiling_target() {
            self.tile_window(&window, frame, tile);
            self.animate_frame(&window, frame, false);
        }
    }

    fn dragging_window(&self) -> bool {
        let pointer = self.seat.get_pointer().unwrap();
        pointer.with_grab(|_, grab| grab.is::<WindowGrab>()) == Some(true)
    }

    pub fn tile_together(&mut self, tiles: &[Tile]) {
        if self.dragging_window() {
            return;
        }
        let active = self.active_output();
        let current = &self.desktops[self.current_on(&active)];
        let front: Vec<_> = current
            .elements()
            .rev()
            .filter(|window| {
                window.alive()
                    && !concealed(window)
                    && window.toplevel().unwrap().parent().is_none()
                    && !is_full_screen(window)
                    && self.on_display(window, &active)
            })
            .filter_map(|window| {
                let frame = current.element_geometry(window)?;
                (!frame.size.is_empty()).then(|| (window.clone(), frame))
            })
            .take(tiles.len())
            .collect();
        if front.len() > 1 {
            for ((window, frame), tile) in front.iter().zip(tiles) {
                self.tile_window(window, *frame, *tile);
                self.animate_frame(window, *frame, false);
            }
        }
    }

    fn tile_window(&mut self, window: &Window, frame: Rectangle<i32, Logical>, tile: Tile) {
        let free = self.work_area_of(&self.window_output(window));
        if let Some(target) = free.and_then(|free| tile_target(window, frame, tile, free)) {
            self.tile_at(window, frame, tile, target);
        }
    }

    pub fn drop_on_tile(
        &mut self,
        window: &Window,
        untiled: Rectangle<i32, Logical>,
        (tile, target): (Tile, Rectangle<i32, Logical>),
    ) {
        let dropped = self
            .shown_desktop_of(window)
            .and_then(|desktop| desktop.element_geometry(window));
        self.tile_at(window, untiled, tile, target);
        self.animate_frame(window, dropped.unwrap_or(untiled), false);
    }

    fn tile_at(
        &mut self,
        window: &Window,
        frame: Rectangle<i32, Logical>,
        tile: Tile,
        target: Rectangle<i32, Logical>,
    ) {
        if tile != Tile::Center {
            let saved = window.user_data().get_or_insert(SavedFrame::default);
            let untiled = saved.get().map_or(frame, |(untiled, _)| untiled);
            saved.set(Some((untiled, tile)));
        }
        let maximized = tile == Tile::Fill && tab_bar_below(window).is_none();
        mark_maximized(window.toplevel().unwrap(), maximized);
        self.move_resize(window, target);
    }

    pub fn restore_tiled(&mut self) {
        if let Some((window, frame)) = self.tiling_target() {
            self.restore_window(&window);
            self.animate_frame(&window, frame, false);
        }
    }

    fn restore_window(&mut self, window: &Window) {
        let Some((saved, _)) = window.user_data().get::<SavedFrame>().and_then(Cell::take) else {
            return;
        };
        mark_maximized(window.toplevel().unwrap(), false);
        self.move_resize(window, saved);
    }

    pub fn toggle_fill(&mut self) {
        if let Some((window, frame)) = self.tiling_target() {
            self.toggle_window_fill(&window, frame);
        }
    }

    pub fn remember_app_press(&mut self, time: InputTime) {
        let location = self.seat.get_pointer().unwrap().current_location();
        self.app_double_clicked = double_click(self.last_press.take(), time, location);
        if !self.app_double_clicked {
            self.last_press = Some((time, location));
        }
    }

    pub fn zoom_or_full_screen(&mut self, toplevel: &ToplevelSurface, zoomed: bool) {
        let Some(window) = self.window_for_surface(toplevel.wl_surface()).cloned() else {
            return;
        };
        if is_full_screen(&window) {
            return self.request_leave_full_screen(toplevel);
        }
        let Some(frame) = self.tiling_frame(&window) else {
            return;
        };
        let option_held = self.seat.get_keyboard().unwrap().modifier_state().alt;
        if !self.app_double_clicked && !option_held && !fixed_width(&window) {
            return self.request_full_screen(toplevel);
        }
        if arranged(&window) {
            return;
        }
        match zoomed {
            true => self.tile_window(&window, frame, Tile::Fill),
            false => self.restore_window(&window),
        }
        self.animate_frame(&window, frame, true);
    }

    pub fn toggle_window_fill(&mut self, window: &Window, frame: Rectangle<i32, Logical>) {
        let filled = self
            .work_area_of(&self.window_output(window))
            .is_some_and(|free| {
                filled(window) && filled_frame(free, frame, fixed_width(window)).loc == frame.loc
            });
        if filled {
            self.restore_window(window);
        } else {
            self.tile_window(window, frame, Tile::Fill);
        }
        self.animate_frame(window, frame, true);
    }

    pub fn animate_frame(&mut self, window: &Window, from: Rectangle<i32, Logical>, zoom: bool) {
        let Some(to) = requested_frame(window)
            .or_else(|| self.shown_desktop_of(window)?.element_geometry(window))
            .filter(|to| *to != from)
        else {
            return;
        };
        let pace = match zoom {
            true => Pace::Zoom {
                started: self.start_time.elapsed(),
                length: zoom_length(from, to),
            },
            false => Pace::Tile,
        };
        let drawn = self.growth_from(window).unwrap_or(from.to_f64());
        self.grow(window, Some(drawn), pace);
    }

    pub fn fit_to_work_area(&mut self) {
        let displays: Vec<Output> = self
            .outputs()
            .filter(|output| self.mirror_source(output).is_none())
            .cloned()
            .collect();
        for display in displays {
            self.fit_to_work_area_of(&display);
        }
    }

    fn fit_to_work_area_of(&mut self, display: &Output) {
        let screen = output_geometry(display);
        let after = self.work_area_of(display).unwrap_or(screen);
        let fitted = display.user_data().get_or_insert(FittedArea::default);
        let from_corner = Rectangle::new(after.loc - screen.loc, after.size);
        let before = fitted.0.replace(Some(from_corner)).map_or(screen, |area| {
            Rectangle::new(area.loc + screen.loc, area.size)
        });
        if before == after {
            return;
        }
        let windows: Vec<_> = self
            .desktops
            .iter()
            .flat_map(|desktop| {
                desktop
                    .elements()
                    .map(move |window| (window.clone(), desktop.element_geometry(window)))
            })
            .filter(|(window, _)| self.window_output(window) == *display)
            .collect();
        for (window, frame) in windows {
            let toplevel = window.toplevel().unwrap();
            let bounds = after.size - Size::from((0, window.bar()));
            toplevel.with_pending_state(|state| state.bounds = Some(bounds));
            send_changed_state(&window);
            let Some(frame) = frame.filter(|frame| {
                !frame.size.is_empty() && !is_full_screen(&window) && !arranged(&window)
            }) else {
                continue;
            };
            let frame = requested_frame(&window).unwrap_or(frame);
            let fixed = fixed_width(&window);
            let tile = window
                .user_data()
                .get::<SavedFrame>()
                .and_then(Cell::get)
                .map(|(_, tile)| tile)
                .filter(|tile| tile_frame(before, frame, *tile, fixed) == frame);
            match tile {
                Some(tile) => self.tile_window(&window, frame, tile),
                None => {
                    let kept = kept_inside(frame, before, after);
                    let target = match fits(&window, window.client_size(kept.size)) {
                        true => kept,
                        false => Rectangle::new(kept.loc, frame.size),
                    };
                    if target != frame {
                        self.move_resize(&window, target);
                    }
                }
            }
        }
        self.needs_redraw = true;
        self.rearrange_expansion();
    }

    fn tiling_target(&self) -> Option<(Window, Rectangle<i32, Logical>)> {
        let window = self.top_window().filter(|window| !arranged(window))?;
        self.tiling_frame(&window).map(|frame| (window, frame))
    }

    pub fn tiling_frame(&self, window: &Window) -> Option<Rectangle<i32, Logical>> {
        if self.dragging_window() || is_full_screen(window) {
            return None;
        }
        self.shown_desktop_of(window)?
            .element_geometry(window)
            .filter(|frame| !frame.size.is_empty())
    }

    pub fn move_resize(&mut self, window: &Window, target: Rectangle<i32, Logical>) {
        let pending = window.user_data().get_or_insert(PendingMove::default);
        let toplevel = window.toplevel().unwrap();
        let in_flight = pending.get().map(|(serial, _)| serial);
        if in_flight.is_some()
            || target.size != window.geometry().size
            || toplevel.has_pending_changes()
        {
            let size = window.client_size(target.size);
            toplevel.with_pending_state(|state| state.size = Some(size));
            if let Some(serial) = toplevel.send_pending_configure().or(in_flight) {
                pending.set(Some((serial, target.loc)));
                return;
            }
            forget_size(toplevel);
        }
        self.relocate(window, target.loc);
        self.needs_redraw = true;
    }

    pub fn relocate(&mut self, window: &Window, location: Point<i32, Logical>) {
        for desktop in &mut self.desktops {
            desktop.relocate_element(window, location);
            center_sheets(desktop, window);
        }
    }

    pub fn finish_move_resize(&mut self, window: &Window) {
        let Some(pending) = window.user_data().get::<PendingMove>() else {
            return;
        };
        let Some((serial, location)) = pending.get() else {
            return;
        };
        let toplevel = window.toplevel().unwrap();
        if !acked(toplevel, serial) {
            return;
        }
        self.relocate(window, location);
        pending.set(None);
        forget_size(toplevel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display() -> Rectangle<i32, Logical> {
        Rectangle::new((0, 0).into(), (1281, 801).into())
    }

    fn window() -> Size<i32, Logical> {
        (500, 300).into()
    }

    fn work_area(top: i32, bottom: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((0, top).into(), (1366, bottom - top).into())
    }

    #[test]
    fn a_window_as_tall_as_the_work_area_stops_above_a_dock_that_appears_later() {
        let frame = Rectangle::new((350, 30).into(), (866, 738).into());
        let kept = kept_inside(frame, work_area(30, 768), work_area(30, 698));
        assert_eq!(kept, Rectangle::new((350, 30).into(), (866, 668).into()));
    }

    #[test]
    fn a_window_resting_on_the_dock_moves_up_with_it_and_keeps_its_size() {
        let frame = Rectangle::new((100, 500).into(), (400, 200).into());
        let kept = kept_inside(frame, work_area(30, 700), work_area(30, 650));
        assert_eq!(kept, Rectangle::new((100, 450).into(), (400, 200).into()));
    }

    #[test]
    fn a_window_already_past_an_edge_is_left_where_the_user_put_it() {
        let frame = Rectangle::new((-200, 600).into(), (400, 300).into());
        let left_dock = Rectangle::new((70, 30).into(), (1296, 738).into());
        let kept = kept_inside(frame, work_area(30, 768), left_dock);
        assert_eq!(kept, frame);
    }

    #[test]
    fn a_zoomed_fixed_width_window_keeps_its_column_and_takes_the_new_height() {
        let frame = tile_frame(
            work_area(30, 768),
            Rectangle::new((350, 100).into(), (866, 400).into()),
            Tile::Fill,
            true,
        );
        let refit = tile_frame(work_area(30, 698), frame, Tile::Fill, true);
        assert_eq!((refit.loc.x, refit.size.w), (350, 866));
        assert_eq!(refit.loc.y + refit.size.h, 698 - MARGIN);
    }

    #[test]
    fn the_halves_share_an_odd_length_without_gap_or_overlap() {
        let free = display();
        let left = tiled_frame(free, window(), Tile::Left);
        let right = tiled_frame(free, window(), Tile::Right);
        let top = tiled_frame(free, window(), Tile::Top);
        let bottom = tiled_frame(free, window(), Tile::Bottom);
        assert_eq!(left.loc, (MARGIN, MARGIN).into());
        assert_eq!(left.loc.x + left.size.w + MARGIN, right.loc.x);
        assert_eq!(right.loc.x + right.size.w, free.size.w - MARGIN);
        assert_eq!(right.size.w - left.size.w, (free.size.w - 3 * MARGIN) % 2);
        assert_eq!(top.loc, (MARGIN, MARGIN).into());
        assert_eq!(top.loc.y + top.size.h + MARGIN, bottom.loc.y);
        assert_eq!(bottom.loc.y + bottom.size.h, free.size.h - MARGIN);
        assert_eq!(bottom.size.h - top.size.h, (free.size.h - 3 * MARGIN) % 2);
    }

    #[test]
    fn each_quarter_is_the_crossing_of_a_vertical_and_a_horizontal_half() {
        let free = display();
        let half = |tile| tiled_frame(free, window(), tile);
        let crossing = |column: Tile, row: Tile| {
            let (column, row) = (half(column), half(row));
            Rectangle::new(
                (column.loc.x, row.loc.y).into(),
                (column.size.w, row.size.h).into(),
            )
        };
        assert_eq!(half(Tile::TopLeft), crossing(Tile::Left, Tile::Top));
        assert_eq!(half(Tile::TopRight), crossing(Tile::Right, Tile::Top));
        assert_eq!(half(Tile::BottomLeft), crossing(Tile::Left, Tile::Bottom));
        assert_eq!(half(Tile::BottomRight), crossing(Tile::Right, Tile::Bottom));
    }

    #[test]
    fn a_fixed_width_window_fills_only_the_height_and_keeps_its_column() {
        let free = display();
        let frame = Rectangle::new((300, 200).into(), window());
        let zoomed = filled_frame(free, frame, true);
        let filled = tiled_frame(free, window(), Tile::Fill);
        assert_eq!(zoomed.loc, (300, filled.loc.y).into());
        assert_eq!(zoomed.size, (500, filled.size.h).into());
        assert_eq!(filled_frame(free, frame, false), filled);
    }

    #[test]
    fn a_window_that_answered_a_size_is_told_the_size_it_has_and_never_none() {
        let (tile, own) = (Size::from((640, 716)), Size::from((640, 700)));
        assert_eq!(own_size(None, Some(tile), own), Some(own));
        assert_eq!(own_size(Some(tile), Some(tile), own), Some(own));
        assert_eq!(own_size(Some(window()), Some(tile), own), Some(window()));
        assert_eq!(own_size(None, None, own), None);
    }

    #[test]
    fn a_target_below_the_minimum_or_above_a_set_maximum_is_refused_and_zero_means_no_limit() {
        let none = Size::from((0, 0));
        assert!(within_limits(window(), none, none));
        assert!(!within_limits(window(), (501, 0).into(), none));
        assert!(!within_limits(window(), none, (0, 299).into()));
        assert!(within_limits(
            window(),
            (500, 300).into(),
            (500, 300).into()
        ));
    }
}
