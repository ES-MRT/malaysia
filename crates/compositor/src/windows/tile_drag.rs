use std::time::Duration;

use config::SpaceLayout;
use smithay::desktop::{PopupManager, Space};
use smithay::input::pointer::CursorIcon;
use smithay::utils::{FrameExtents, IsAlive, Logical, Point, Rectangle, Serial, Size};

use crate::displays::output_geometry;
use crate::spring::Spring;
use crate::state::State;
use crate::windows::frame::Window;
use crate::windows::mosaic::arranged;
use crate::windows::tiling::{Tile, tile_target, tiled};
use crate::windows::window_grab::Drag;
use crate::workspaces::full_screen::is_full_screen;

const REACH: i32 = design::TILE_HANDLE_REACH;
pub const FREE: [SpaceLayout; 2] = [SpaceLayout::Floating, SpaceLayout::FloatingTabs];

pub struct Fading<T> {
    shown: Option<T>,
    leaving: bool,
    opacity: Spring,
}

impl<T> Default for Fading<T> {
    fn default() -> Self {
        Fading {
            shown: None,
            leaving: true,
            opacity: Spring::resting(0.0),
        }
    }
}

impl<T> Fading<T> {
    const OMEGA: f64 = design::TILE_OMEGA as f64;
    const DAMPING: f64 = design::TILE_DAMPING as f64;

    fn target(leaving: bool) -> f64 {
        f64::from(u8::from(!leaving))
    }

    pub fn show(&mut self, next: Option<T>, now: Duration) {
        let leaving = next.is_none();
        if leaving != self.leaving {
            let target = Self::target(self.leaving);
            self.opacity
                .retarget(Self::OMEGA, Self::DAMPING, target, now);
            self.leaving = leaving;
        }
        self.shown = next.or(self.shown.take());
    }

    fn advance(&mut self, now: Duration) -> bool {
        let target = Self::target(self.leaving);
        let moving = self
            .opacity
            .advance(Self::OMEGA, Self::DAMPING, target, now, 255.0);
        if self.leaving && moving != Some(true) {
            self.shown = None;
        }
        moving == Some(true)
    }

    pub fn drawn(&self) -> Option<(&T, f32)> {
        Some((self.shown.as_ref()?, self.opacity.value as f32))
    }
}

#[derive(Default)]
pub struct TileDrag {
    pub preview: Fading<Rectangle<i32, Logical>>,
    pub handle: Fading<Seam>,
}

#[derive(Clone)]
pub struct Seam {
    pub upright: bool,
    pub gap: i32,
    pub windows: Vec<(Window, i32)>,
}

impl Seam {
    pub fn icon(&self) -> CursorIcon {
        match self.upright {
            true => CursorIcon::EwResize,
            false => CursorIcon::NsResize,
        }
    }

    pub fn handle(&self, desktop: &Space<Window>) -> Option<Rectangle<i32, Logical>> {
        let (mut line, mut from, mut to) = (i32::MIN, i32::MAX, i32::MIN);
        for (window, direction) in &self.windows {
            let side = Side::of(desktop.element_geometry(window)?, self.upright);
            if *direction > 0 {
                line = line.max(side.end);
            }
            from = from.min(side.from);
            to = to.max(side.to);
        }
        let line = line + self.gap / 2;
        let (width, height) = (design::TILE_HANDLE_WIDTH, design::TILE_HANDLE_HEIGHT);
        let (across, along) = (line - width / 2, (from + to - height) / 2);
        Some(match self.upright {
            true => Rectangle::new((across, along).into(), (width, height).into()),
            false => Rectangle::new((along, across).into(), (height, width).into()),
        })
    }
}

struct Side {
    start: i32,
    end: i32,
    from: i32,
    to: i32,
}

impl Side {
    fn of(frame: Rectangle<i32, Logical>, upright: bool) -> Side {
        let far = frame.loc + frame.size.to_point();
        match upright {
            true => Side {
                start: frame.loc.x,
                end: far.x,
                from: frame.loc.y,
                to: far.y,
            },
            false => Side {
                start: frame.loc.y,
                end: far.y,
                from: frame.loc.x,
                to: far.x,
            },
        }
    }
}

fn seams(frames: &[Rectangle<i32, Logical>], upright: bool) -> Vec<Vec<(usize, i32)>> {
    let sides: Vec<_> = frames
        .iter()
        .map(|frame| Side::of(*frame, upright))
        .collect();
    let mut lines: Vec<_> = sides.iter().map(|side| side.end).collect();
    lines.sort_unstable();
    lines.dedup();
    let mut found = Vec::new();
    for line in lines {
        let start = line + design::WINDOW_TILE_MARGIN;
        let mut touching: Vec<_> = sides
            .iter()
            .enumerate()
            .filter_map(|(index, side)| {
                let before = side.end == line;
                (before || (side.start - start).abs() <= REACH)
                    .then_some((index, if before { 1 } else { -1 }))
            })
            .collect();
        touching.sort_unstable_by_key(|(index, _)| sides[*index].from);
        let mut end = i32::MIN;
        let first = found.len();
        for (index, direction) in touching {
            if sides[index].from >= end {
                found.push(Vec::new());
            }
            end = end.max(sides[index].to);
            found.last_mut().unwrap().push((index, direction));
        }
        let mut kept = first;
        for at in first..found.len() {
            let both =
                [1, -1].map(|side| found[at].iter().any(|(_, direction)| *direction == side));
            if both == [true, true] {
                found.swap(kept, at);
                kept += 1;
            }
        }
        found.truncate(kept);
    }
    found
}

fn tile_seams(desktop: &Space<Window>) -> Vec<Seam> {
    let mut windows = Vec::new();
    let mut frames: Vec<Rectangle<i32, Logical>> = Vec::new();
    for window in desktop.elements().rev() {
        if !window.alive() || !tiled(window) || is_full_screen(window) {
            continue;
        }
        if let Some(frame) = desktop.element_geometry(window)
            && !frames.iter().any(|above| above.overlaps(frame))
        {
            windows.push(window);
            frames.push(frame);
        }
    }
    [true, false]
        .into_iter()
        .flat_map(|upright| {
            seams(&frames, upright)
                .into_iter()
                .map(move |seam| (upright, seam))
        })
        .map(|(upright, seam)| Seam {
            upright,
            gap: design::WINDOW_TILE_MARGIN,
            windows: seam
                .into_iter()
                .map(|(index, direction)| (windows[index].clone(), direction))
                .collect(),
        })
        .collect()
}

fn drop_tile(
    screen: Size<i32, Logical>,
    bar: i32,
    at: Point<f64, Logical>,
    near: bool,
) -> Option<Tile> {
    let screen = screen.to_f64();
    let (edge, top, corner) = match near {
        true => {
            let share = screen.upscale(design::TILE_NEAR_SHARE);
            (share.w, share.h, share)
        }
        false => {
            let reach = f64::from(design::TILE_CORNER_REACH);
            (1.0, f64::from(bar.max(1)), Size::from((reach, reach)))
        }
    };
    let side = |position: f64, length: f64, reach: f64| {
        i32::from(length - position <= reach) - i32::from(position < reach)
    };
    if side(at.x, screen.w, edge) == 0 && at.y >= top {
        return None;
    }
    match (
        side(at.x, screen.w, corner.w),
        side(at.y, screen.h, corner.h),
    ) {
        (-1, -1) => Some(Tile::TopLeft),
        (1, -1) => Some(Tile::TopRight),
        (-1, 1) => Some(Tile::BottomLeft),
        (1, 1) => Some(Tile::BottomRight),
        (-1, _) => Some(Tile::Left),
        (1, _) => Some(Tile::Right),
        _ => Some(Tile::Fill),
    }
}

impl State {
    pub fn aim_tile(
        &mut self,
        window: &Window,
        at: Point<f64, Logical>,
    ) -> Option<(Tile, Rectangle<i32, Logical>)> {
        if self.over_strip(at) {
            let now = self.start_time.elapsed();
            self.tile_drag.preview.show(None, now);
            return None;
        }
        let strip = self.aimed_strip(window, at);
        let aimed = match strip {
            Some(_) => None,
            None => self.tile_under(window, at),
        };
        let outlined = strip
            .or(aimed.map(|(_, target)| target))
            .or_else(|| self.aimed_tile(window, at));
        let now = self.start_time.elapsed();
        self.tile_drag.preview.show(outlined, now);
        aimed
    }

    fn tile_under(
        &self,
        window: &Window,
        at: Point<f64, Logical>,
    ) -> Option<(Tile, Rectangle<i32, Logical>)> {
        let output = self
            .output_at(at)
            .filter(|output| FREE.contains(&self.layout_on(output)))?;
        let screen = output_geometry(output);
        let free = self.work_area_of(output)?;
        let near = self.seat.get_keyboard().unwrap().modifier_state().alt;
        let tile = drop_tile(
            screen.size,
            free.loc.y - screen.loc.y,
            at - screen.loc.to_f64(),
            near,
        )?;
        let wanted = match tile {
            Tile::Fill => self.dock.tile_by_menu_bar_drag,
            _ => self.dock.tile_by_edge_drag,
        };
        let allowed = match near {
            true => self.dock.tile_by_option_drag,
            false => wanted,
        };
        if !allowed {
            return None;
        }
        let frame = self.shown_desktop_of(window)?.element_geometry(window)?;
        let target = tile_target(window, frame, tile, free)?;
        Some((tile, target))
    }

    pub fn handle_under(&self, location: Point<f64, Logical>) -> Option<Seam> {
        if self.expansion.open || self.expansion.revealed || self.editing() {
            return None;
        }
        let top = self.window_under(location).map(|(top, _)| top);
        if top.is_some_and(|top| {
            PopupManager::popups_for_surface(top.toplevel().unwrap().wl_surface())
                .next()
                .is_some()
        }) {
            return None;
        }
        if let Some(seam) = self.main_seam_under(location) {
            return self.shell_under(location).is_none().then_some(seam);
        }
        let desktop = &self.desktops[self.current_at(location)];
        let top = top.filter(|top| tiled(top))?;
        let seam = tile_seams(desktop).into_iter().find(|seam| {
            seam.windows.iter().any(|(window, _)| window == top)
                && seam.handle(desktop).is_some_and(|handle| {
                    let reach = match seam.upright {
                        true => FrameExtents::new(REACH, REACH, 0, 0),
                        false => FrameExtents::new(0, 0, REACH, REACH),
                    };
                    (handle + reach).to_f64().contains(location)
                })
        })?;
        self.shell_under(location).is_none().then_some(seam)
    }

    pub fn press_handle(&mut self, seam: Seam, button: u32, serial: Serial) {
        let toward = |direction: i32| match seam.upright {
            true => Point::from((direction, 0)),
            false => Point::from((0, direction)),
        };
        let main = seam.windows.iter().find(|(_, direction)| *direction > 0);
        if let Some((main, _)) = main.filter(|(main, _)| arranged(main)) {
            let at = self.seat.get_pointer().unwrap().current_location();
            let drag = Drag::MainEdge(self.main_edge(main) - at.x);
            return self.grab_window(main.clone(), drag, button, serial);
        }
        let window = seam.windows[0].0.clone();
        let drag = Drag::resize_together(
            seam.windows
                .iter()
                .map(|(window, direction)| (window, toward(*direction))),
        );
        self.grab_window(window, drag, button, serial);
    }

    pub fn advance_tile_drag(&mut self, now: Duration) {
        let preview = self.tile_drag.preview.advance(now);
        let handle = self.tile_drag.handle.advance(now);
        self.needs_redraw |= preview | handle;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (i32, i32) = (1600, 1000);

    fn frame(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn an_edge_gives_a_half_its_ends_a_quarter_the_menu_bar_the_whole_screen_and_the_bottom_nothing()
     {
        let at = |x: f64, y: f64| drop_tile(SCREEN.into(), 30, (x, y).into(), false);
        assert_eq!(at(0.0, 500.0), Some(Tile::Left));
        assert_eq!(at(1599.0, 500.0), Some(Tile::Right));
        assert_eq!(at(0.0, 5.0), Some(Tile::TopLeft));
        assert_eq!(at(1590.0, 5.0), Some(Tile::TopRight));
        assert_eq!(at(0.0, 990.0), Some(Tile::BottomLeft));
        assert_eq!(at(1599.0, 990.0), Some(Tile::BottomRight));
        assert_eq!(at(800.0, 29.0), Some(Tile::Fill));
        assert_eq!(at(800.0, 30.0), None);
        assert_eq!(at(800.0, 999.0), None);
        assert_eq!(at(20.0, 500.0), None);
        assert_eq!(at(800.0, 500.0), None);
    }

    #[test]
    fn with_option_held_the_pointer_need_not_reach_the_edge() {
        let at = |x: f64, y: f64| drop_tile(SCREEN.into(), 30, (x, y).into(), true);
        assert_eq!(at(300.0, 500.0), Some(Tile::Left));
        assert_eq!(at(1300.0, 500.0), Some(Tile::Right));
        assert_eq!(at(300.0, 200.0), Some(Tile::TopLeft));
        assert_eq!(at(800.0, 200.0), Some(Tile::Fill));
        assert_eq!(at(800.0, 500.0), None);
        assert_eq!(at(800.0, 900.0), None);
    }

    #[test]
    fn a_half_beside_two_quarters_moves_with_both_and_four_quarters_move_two_by_two() {
        let half = [
            frame(0, 30, 800, 970),
            frame(800, 30, 800, 485),
            frame(800, 515, 800, 485),
        ];
        assert_eq!(seams(&half, true), [vec![(0, 1), (1, -1), (2, -1)]]);
        assert_eq!(seams(&half, false), [vec![(1, 1), (2, -1)]]);
        let quarters = [
            frame(0, 30, 800, 485),
            frame(800, 30, 800, 485),
            frame(0, 515, 800, 485),
            frame(800, 515, 800, 485),
        ];
        assert_eq!(
            seams(&quarters, true),
            [vec![(0, 1), (1, -1)], vec![(2, 1), (3, -1)]]
        );
    }

    #[test]
    fn windows_apart_or_on_one_side_only_share_no_seam() {
        let apart = [frame(0, 30, 400, 400), frame(500, 30, 400, 400)];
        assert!(seams(&apart, true).is_empty());
        let stacked = [frame(0, 30, 400, 400), frame(0, 500, 400, 400)];
        assert!(seams(&stacked, true).is_empty());
    }
}
