use std::cell::Cell;

use smithay::utils::{Logical, Point, Rectangle, Size};

use crate::protocols::window_style::Panel;
use crate::state::State;
use crate::windows::frame::Window;
use crate::windows::hide::app_id_of;
use crate::windows::mosaic::arranged;
use crate::windows::sheet::{center_sheets, sheet_parent};
use crate::windows::tiling::{fits, hold_to, requested_frame};
use crate::windows::window_grab::resizing;
use crate::workspaces::desktops::move_window;
use crate::workspaces::full_screen::is_full_screen;

const STEP: i32 = design::WINDOW_CASCADE_STEP;
const CENTER_TOP: f64 = design::WINDOW_CENTER_TOP as f64;

struct Placed(Cell<Size<i32, Logical>>);

pub fn placed(window: &Window) -> bool {
    window.user_data().get::<Placed>().is_some()
}

fn cascaded(previous: i32, start: i32, free: i32, length: i32) -> i32 {
    let next = previous + STEP;
    if next + length > start + free {
        start
    } else {
        next
    }
}

fn cut_to(size: Size<i32, Logical>, free: Size<i32, Logical>) -> Size<i32, Logical> {
    Size::from((size.w.min(free.w), size.h.min(free.h)))
}

fn cut(window: &Window, free: Size<i32, Logical>) -> Option<Size<i32, Logical>> {
    let size = window.geometry().size;
    Some(cut_to(size, free)).filter(|cut| {
        *cut != size && requested_frame(window).is_none() && fits(window, window.client_size(*cut))
    })
}

fn centered_on_display(panel: Option<Panel>) -> bool {
    panel.is_some_and(|flags| {
        flags.contains(Panel::Floating) && !flags.contains(Panel::KeyOnlyIfNeeded)
    })
}

pub fn location(
    free: Rectangle<i32, Logical>,
    size: Size<i32, Logical>,
    parent: Option<Rectangle<i32, Logical>>,
    previous: Option<Point<i32, Logical>>,
) -> Point<i32, Logical> {
    let (x, y) = match (parent, previous) {
        (Some(parent), _) => (
            parent.loc.x + (parent.size.w - size.w) / 2,
            parent.loc.y + (parent.size.h - size.h) / 2,
        ),
        (None, Some(previous)) => (
            cascaded(previous.x, free.loc.x, free.size.w, size.w),
            cascaded(previous.y, free.loc.y, free.size.h, size.h),
        ),
        (None, None) => (
            free.loc.x + (free.size.w - size.w) / 2,
            free.loc.y + ((free.size.h - size.h) as f64 * CENTER_TOP) as i32,
        ),
    };
    Point::from((x, y)).constrain(Rectangle::new(free.loc, free.size - size))
}

fn grown_at(
    free: Rectangle<i32, Logical>,
    before: Rectangle<i32, Logical>,
    size: Size<i32, Logical>,
) -> Point<i32, Logical> {
    if !free.contains_rect(before) {
        return before.loc;
    }
    let inside = |at: i32, start: i32, room: i32| at.min(start + room.max(0));
    Point::from((
        inside(before.loc.x, free.loc.x, free.size.w - size.w),
        inside(before.loc.y, free.loc.y, free.size.h - size.h),
    ))
}

impl State {
    fn keep_grown_on_display(&mut self, window: &Window, before: Size<i32, Logical>) {
        let Some(index) = self.entry_holding(window) else {
            return;
        };
        let display = self.window_output(window);
        let Some((free, at)) =
            (self.work_area_of(&display)).zip(self.desktops[index].element_location(window))
        else {
            return;
        };
        let kept = grown_at(free, Rectangle::new(at, before), window.geometry().size);
        if kept != at {
            self.desktops[index].relocate_element(window, kept);
        }
        if let Some(cut) = cut(window, free.size) {
            hold_to(window, Rectangle::new(kept, cut));
        }
    }

    pub fn place_new_window(&mut self, window: &Window) {
        let size = window.geometry().size;
        if size.is_empty() || is_full_screen(window) {
            return;
        }
        let placed_size = window
            .user_data()
            .get_or_insert(|| Placed(Cell::default()))
            .0
            .replace(size);
        let new = placed_size.is_empty();
        if !new && placed_size != size {
            for desktop in &mut self.desktops {
                center_sheets(desktop, window);
            }
        }
        if !new && (placed_size == size || resizing(window)) {
            return;
        }
        if !new && arranged(window) {
            return;
        }
        if !new && sheet_parent(window).is_none() {
            return self.keep_grown_on_display(window, placed_size);
        }
        self.keep_out_of_full_screen(window);
        let Some(index) = self.entry_holding(window) else {
            return;
        };
        let centered = centered_on_display(window.panel());
        let desktop = &self.desktops[index];
        let parent = window.toplevel().unwrap().parent().and_then(|parent| {
            desktop
                .elements()
                .find(|other| placed(other) && *other.toplevel().unwrap().wl_surface() == parent)
        });
        let parent = parent.filter(|_| !centered);
        if !new && parent.is_none() {
            return;
        }
        let display =
            parent.map_or_else(|| self.active_output(), |parent| self.window_output(parent));
        let app_id = app_id_of(window);
        let previous = desktop.elements().rev().find(|other| {
            *other != window
                && placed(other)
                && !arranged(other)
                && app_id_of(other) == app_id
                && self.window_output(other) == display
        });
        let previous = previous.filter(|_| !centered);
        let Some(free) = self.area_for_new(index, &display, window, size) else {
            return;
        };
        let cut = cut(window, free.size);
        let at = location(
            free,
            cut.unwrap_or(size),
            parent.and_then(|parent| desktop.element_geometry(parent)),
            previous.and_then(|previous| desktop.element_location(previous)),
        );
        self.desktops[index].relocate_element(window, at);
        let shown = self.current_on(&display);
        if shown != index && self.is_desktop(index) && self.is_desktop(shown) {
            let [from, to] = self.desktops.get_disjoint_mut([index, shown]).unwrap();
            move_window(window, from, to);
        }
        if let Some(cut) = cut {
            hold_to(window, Rectangle::new(at, cut));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display() -> Rectangle<i32, Logical> {
        Rectangle::new((0, 0).into(), (1280, 800).into())
    }

    fn window() -> Size<i32, Logical> {
        (500, 300).into()
    }

    #[test]
    fn a_new_window_larger_than_the_free_area_is_cut_to_it_only_on_the_side_that_is_too_long() {
        let free = Size::from((1280, 743));
        assert_eq!(cut_to((1200, 900).into(), free), (1200, 743).into());
        assert_eq!(cut_to((1400, 600).into(), free), (1280, 600).into());
        assert_eq!(cut_to(window(), free), window());
    }

    #[test]
    fn a_window_that_makes_itself_larger_stays_on_the_display_unless_it_was_already_past_its_edge()
    {
        let compact = |x, y| Rectangle::new((x, y).into(), (410, 182).into());
        let at = |x, y| grown_at(display(), compact(x, y), (880, 448).into());
        assert_eq!(at(435, 172), (400, 172).into());
        assert_eq!(at(100, 600), (100, 352).into());
        assert_eq!(at(50, 60), (50, 60).into());
        assert_eq!(at(900, 172), (900, 172).into());
        let taller = grown_at(display(), compact(0, 100), (880, 900).into());
        assert_eq!(taller, (0, 0).into());
    }

    #[test]
    fn the_first_window_is_centered_with_a_quarter_of_the_free_height_above_it() {
        assert_eq!(location(display(), window(), None, None), (390, 125).into());
    }

    #[test]
    fn a_floating_panel_that_takes_the_keyboard_is_centered_on_the_display_like_a_first_window() {
        assert!(centered_on_display(Some(
            Panel::Floating | Panel::HidesOnDeactivate
        )));
        assert!(!centered_on_display(Some(
            Panel::Floating | Panel::HidesOnDeactivate | Panel::KeyOnlyIfNeeded
        )));
        assert!(!centered_on_display(Some(Panel::HidesOnDeactivate)));
        assert!(!centered_on_display(None));
        assert_eq!(
            location(display(), (360, 144).into(), None, None),
            (460, 164).into()
        );
    }

    #[test]
    fn the_next_window_opens_one_cascade_step_right_and_down_from_the_one_in_front() {
        assert_eq!(
            location(display(), window(), None, Some((390, 125).into())),
            (390 + STEP, 125 + STEP).into()
        );
    }

    #[test]
    fn a_window_that_would_cross_the_right_or_bottom_edge_starts_that_axis_again() {
        assert_eq!(
            location(
                display(),
                window(),
                None,
                Some((780 - STEP + 1, 100).into())
            ),
            (0, 100 + STEP).into()
        );
        assert_eq!(
            location(
                display(),
                window(),
                None,
                Some((100, 500 - STEP + 1).into())
            ),
            (100 + STEP, 0).into()
        );
    }

    #[test]
    fn a_window_that_ends_exactly_on_the_edge_still_cascades() {
        let touching = (780 - STEP, 500 - STEP).into();
        assert_eq!(
            location(display(), window(), None, Some(touching)),
            (780, 500).into()
        );
    }

    #[test]
    fn a_cascade_from_a_window_left_of_or_above_the_display_starts_on_the_display() {
        assert_eq!(
            location(display(), window(), None, Some((-900, -900).into())),
            (0, 0).into()
        );
    }

    #[test]
    fn a_window_larger_than_the_display_keeps_its_top_left_on_it() {
        let huge: Size<i32, Logical> = (1600, 1000).into();
        let parent = Some(Rectangle::new((100, 100).into(), (200, 200).into()));
        assert_eq!(location(display(), huge, None, None), (0, 0).into());
        assert_eq!(
            location(display(), huge, None, Some((50, 50).into())),
            (0, 0).into()
        );
        assert_eq!(location(display(), huge, parent, None), (0, 0).into());
    }

    #[test]
    fn a_window_with_a_parent_is_centered_on_it_and_kept_on_the_display() {
        let parent = Rectangle::new((100, 100).into(), (700, 500).into());
        assert_eq!(
            location(display(), window(), Some(parent), None),
            (200, 200).into()
        );
        let edge = Rectangle::new((1100, 700).into(), (100, 100).into());
        assert_eq!(
            location(display(), window(), Some(edge), None),
            (780, 500).into()
        );
    }
}
