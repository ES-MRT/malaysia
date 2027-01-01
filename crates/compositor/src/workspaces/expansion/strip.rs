use std::ops::Range;
use std::time::Duration;

use config::MAX_DESKTOPS;
use smithay::utils::{Logical, Point, Rectangle, Size};

use crate::spring::{Motion, Spring};
use crate::workspaces::axis::Axis;
use crate::workspaces::desktops::moved_index;

const OMEGA: f64 = design::SPACES_STRIP_EXPAND_OMEGA as f64;
const DAMPING: f64 = design::SPACES_STRIP_EXPAND_DAMPING as f64;
const THUMBNAIL_HEIGHT: f64 = design::SPACES_THUMBNAIL_HEIGHT as f64;
const LABEL_CELL: f64 = design::SPACES_LABEL_CELL as f64;
const PILL_HEIGHT: f64 = design::SPACES_LABEL_PILL_HEIGHT as f64;
const PILL_TOP: f64 = design::SPACES_LABEL_PILL_TOP as f64;
const ADD_SIZE: f64 = design::SPACES_ADD_SIZE as f64;
const ADD_INSET: f64 = design::SPACES_ADD_INSET as f64;
const SIDE_WIDTH: f64 = design::SPACES_SIDE_WIDTH as f64;
const SIDE_INSET: f64 = design::SPACES_SIDE_INSET as f64;
const NAME_GAP: f64 = design::SPACES_LABEL_GAP as f64;
const NAME_HEIGHT: f64 = design::SPACES_EXPANDED_LABEL_FONT.line_height as f64;
const LAYOUT_GAP: f64 = design::SPACES_LAYOUT_BUTTON_GAP as f64;
const LAYOUT_WIDTH: f64 = design::SPACES_LAYOUT_BUTTON_WIDTH as f64;
const LAYOUT_HEIGHT: f64 = design::SPACES_LAYOUT_BUTTON_HEIGHT as f64;
const CLOSE_RADIUS: f64 = design::SPACES_CLOSE_SIZE as f64 / 2.0;
const SMALLEST: f64 = design::SPACES_SIDE_THUMBNAIL_MIN as f64;
const ADD_PREVIEW_REACH: f64 = design::SPACES_ADD_PREVIEW_REACH as f64;

struct Measures {
    breadth: f64,
    expanded_breadth: f64,
    name: (f64, f64),
    thumbnail: f64,
    thumbnail_at: f64,
    slack: f64,
    gap: f64,
    caption: f64,
    add_at: f64,
}

const ALONG_THE_TOP: Measures = Measures {
    breadth: design::SPACES_STRIP_HEIGHT as f64,
    expanded_breadth: design::SPACES_STRIP_EXPANDED_HEIGHT as f64,
    name: (LABEL_CELL, PILL_HEIGHT),
    thumbnail: THUMBNAIL_HEIGHT,
    thumbnail_at: design::SPACES_THUMBNAIL_TOP as f64,
    slack: 0.0,
    gap: design::SPACES_THUMBNAIL_GAP as f64,
    caption: 0.0,
    add_at: design::SPACES_ADD_EXPANDED_CENTER as f64,
};

const DOWN_THE_SIDE: Measures = Measures {
    breadth: LABEL_CELL + 2.0 * PILL_TOP,
    expanded_breadth: SIDE_WIDTH,
    name: (PILL_HEIGHT, LABEL_CELL),
    thumbnail: SIDE_WIDTH - 2.0 * SIDE_INSET,
    thumbnail_at: SIDE_INSET,
    slack: 0.5,
    gap: design::SPACES_SIDE_GAP as f64,
    caption: NAME_GAP + NAME_HEIGHT,
    add_at: SIDE_WIDTH / 2.0,
};

struct Cells {
    first: f64,
    slot: f64,
    end: f64,
    size: Size<f64, Logical>,
    caption: f64,
    layouts: bool,
}

#[derive(Default)]
pub struct Strip {
    pub axis: Axis,
    pub behind: f64,
    pub layouts: bool,
    pub names: [f64; MAX_DESKTOPS],
    pub grown: bool,
    pub growth: Spring,
    pub hovered: Option<usize>,
    pub hovered_since: Duration,
    pub closable: bool,
    pub opening: Option<Opening>,
    pub moving: Option<(usize, f64)>,
}

pub struct Opening {
    stage: Stage,
    progress: Spring,
    wanted: bool,
}

#[derive(Clone, Copy)]
enum Stage {
    Preview,
    Docking { at: usize, peek: f64 },
    Removal { at: usize },
    Gap { at: usize },
}

impl Opening {
    fn new(stage: Stage, from: f64, wanted: bool, now: Duration) -> Opening {
        Opening {
            stage,
            progress: Spring::new(from, 0.0, now),
            wanted,
        }
    }

    fn aim(&mut self, wanted: bool, now: Duration) {
        if self.wanted == wanted {
            return;
        }
        let (from, velocity) = self
            .progress
            .at(OMEGA, DAMPING, f64::from(self.wanted), now);
        self.wanted = wanted;
        self.progress.motion = Some(Motion::new(from, velocity, now));
    }
}

#[derive(Debug, PartialEq)]
pub enum Hit {
    Close(usize),
    Thumbnail(usize),
    Layout(usize),
    Add,
    Bar,
}

impl Strip {
    pub fn grow(&mut self, now: Duration) {
        if self.grown {
            return;
        }
        self.grown = true;
        self.growth.motion = Some(Motion::new(self.growth.value, 0.0, now));
    }

    pub fn advance(&mut self, now: Duration, longer_side: f64) -> bool {
        self.growth.advance(OMEGA, DAMPING, 1.0, now, longer_side);
        if let Some(opening) = &mut self.opening
            && let Some(moving) = opening.progress.advance(
                OMEGA,
                DAMPING,
                f64::from(opening.wanted),
                now,
                longer_side,
            )
        {
            let held =
                matches!(opening.stage, Stage::Preview | Stage::Gap { .. }) && opening.wanted;
            if !moving && !held {
                self.opening = None;
            }
        }
        !self.at_rest()
    }

    fn measures(&self) -> &'static Measures {
        match self.axis {
            Axis::Horizontal => &ALONG_THE_TOP,
            Axis::Vertical => &DOWN_THE_SIDE,
        }
    }

    fn layout_row(&self) -> Point<f64, Logical> {
        let taller = LAYOUT_HEIGHT - NAME_HEIGHT;
        Point::from((0.0, if self.layouts { taller } else { 0.0 }))
    }

    fn expanded_breadth(&self) -> f64 {
        self.measures().expanded_breadth + self.axis.across(self.layout_row())
    }

    pub fn closed(&self) -> Strip {
        Strip {
            axis: self.axis,
            ..Strip::default()
        }
    }

    fn inset(&self) -> f64 {
        match self.axis {
            Axis::Horizontal => 0.0,
            Axis::Vertical => self.behind,
        }
    }

    pub fn breadth(&self) -> f64 {
        let breadth = self.measures().breadth;
        breadth + (self.expanded_breadth() - breadth) * self.growth.value
    }

    pub fn expanded_edge(&self) -> f64 {
        self.inset() + self.expanded_breadth()
    }

    pub fn room(&self) -> Size<i32, Logical> {
        let edge = match self.grown {
            true => self.expanded_edge(),
            false => self.inset() + self.measures().breadth,
        };
        self.axis.size(0, edge.ceil() as i32)
    }

    pub fn shift(&self, entered: f64) -> Point<f64, Logical> {
        let edge = self.inset() + self.breadth();
        self.axis.point(0.0, (entered - 1.0) * edge + self.inset())
    }

    pub fn bar(&self, output: Size<f64, Logical>) -> Rectangle<f64, Logical> {
        let edge = self.inset() + self.breadth();
        Rectangle::new(
            self.axis.point(0.0, -self.inset()),
            self.axis.size(self.axis.length(output), edge),
        )
    }

    pub fn within(&self, point: Point<f64, Logical>) -> bool {
        (0.0..self.breadth()).contains(&self.axis.across(point))
    }

    pub fn beside_dock(&self, point: Point<f64, Logical>) -> bool {
        (-self.inset()..0.0).contains(&self.axis.across(point))
    }

    fn cells(&self, others: usize, presence: f64, output: Size<f64, Logical>) -> Cells {
        let Measures {
            thumbnail,
            gap,
            caption,
            ..
        } = self.measures();
        let (span, breadth) = (self.axis.length(output), self.axis.breadth(output));
        let factor = (THUMBNAIL_HEIGHT / output.h).min(thumbnail / breadth);
        let slots = (others as f64 + presence).max(1.0);
        let room = span - 2.0 * (ADD_INSET + ADD_SIZE / 2.0 + gap);
        let fitting = (room - (slots - 1.0) * gap) / slots - caption;
        let row = self.axis.along(self.layout_row());
        let layouts = self.layouts && (row == 0.0 || fitting - row >= SMALLEST);
        let (fitting, caption) = match layouts {
            true => (fitting - row, caption + row),
            false => (fitting, *caption),
        };
        let length = (span * factor).min(fitting).max(1.0);
        let slot = length + caption + gap;
        let row = others as f64 * slot - gap + presence * slot;
        let first = (span - row) / 2.0;
        Cells {
            first,
            slot,
            end: first + row,
            size: self.axis.size(length, length * breadth / span),
            caption,
            layouts,
        }
    }

    fn cell(&self, cells: &Cells, along: f64) -> Rectangle<f64, Logical> {
        let Measures {
            thumbnail,
            thumbnail_at,
            slack,
            ..
        } = self.measures();
        let centred = (thumbnail - self.axis.breadth(cells.size)) * slack;
        Rectangle::new(self.axis.point(along, thumbnail_at + centred), cells.size)
    }

    fn entering(
        &self,
        cells: &Cells,
        peek: f64,
        output: Size<f64, Logical>,
    ) -> Rectangle<f64, Logical> {
        match self.axis {
            Axis::Horizontal => self.cell(cells, output.w - peek * cells.size.w / 2.0),
            Axis::Vertical => {
                let mut thumbnail = self.cell(cells, cells.end + self.measures().gap);
                thumbnail.loc.x = peek * cells.size.w / 2.0 - cells.size.w;
                thumbnail
            }
        }
    }

    fn opened(&self) -> (Option<usize>, f64, Option<f64>) {
        let opening = self.opening.as_ref();
        match opening.map(|opening| (opening.stage, opening.progress.value)) {
            Some((Stage::Docking { at, peek }, gap)) => (Some(at), gap, Some(peek)),
            Some((Stage::Removal { at } | Stage::Gap { at }, gap)) => (Some(at), gap, None),
            _ => (None, 0.0, None),
        }
    }

    fn row(&self, count: usize, output: Size<f64, Logical>) -> Cells {
        let (_, gap, peek) = self.opened();
        self.cells(count - usize::from(peek.is_some()), gap, output)
    }

    fn slot_at(&self, along: f64, count: usize, output: Size<f64, Logical>) -> usize {
        let Cells {
            first, slot, size, ..
        } = self.cells(count, 0.0, output);
        ((along - (first + self.axis.length(size) / 2.0)) / slot)
            .round()
            .clamp(0.0, (count - 1) as f64) as usize
    }

    fn beside_add(
        &self,
        point: Point<f64, Logical>,
        count: usize,
        output: Size<f64, Logical>,
    ) -> bool {
        let along = self.axis.along(point);
        match self.axis {
            Axis::Horizontal => along >= output.w - ADD_PREVIEW_REACH,
            Axis::Vertical => {
                let end = self.row(count, output).end;
                (end..end + ADD_PREVIEW_REACH).contains(&along)
            }
        }
    }

    pub fn pill(
        &self,
        current: usize,
        count: usize,
        output: Size<f64, Logical>,
    ) -> Rectangle<f64, Logical> {
        let (length, breadth) = self.measures().name;
        let first = (self.axis.length(output) - count as f64 * length) / 2.0;
        Rectangle::new(
            self.axis.point(first + current as f64 * length, PILL_TOP),
            self.axis.size(length, breadth),
        )
    }

    pub fn add_centre(&self, count: usize, output: Size<f64, Logical>) -> Point<f64, Logical> {
        let Measures {
            breadth,
            add_at,
            gap,
            ..
        } = self.measures();
        let growth = self.growth.value;
        let collapsed = breadth / 2.0;
        let along = match self.axis {
            Axis::Horizontal => output.w - ADD_INSET,
            Axis::Vertical => {
                let names = self.pill(count, count, output).loc.y;
                let end = names + (self.row(count, output).end - names) * growth;
                end + gap + ADD_SIZE / 2.0
            }
        };
        self.axis
            .point(along, collapsed + (add_at - collapsed) * growth)
    }

    pub fn hit(
        &self,
        point: Point<f64, Logical>,
        count: usize,
        output: Size<f64, Logical>,
    ) -> Option<Hit> {
        if !self.within(point) {
            return None;
        }
        if self.grown
            && let Some(index) = self.close()
        {
            let offset = point - close_centre(self.thumbnail(index, count, output));
            if offset.x * offset.x + offset.y * offset.y <= CLOSE_RADIUS * CLOSE_RADIUS {
                return Some(Hit::Close(index));
            }
        }
        let corner = self.add_centre(count, output) - Point::from((ADD_SIZE / 2.0, ADD_SIZE / 2.0));
        if Rectangle::new(corner, Size::from((ADD_SIZE, ADD_SIZE))).contains(point) {
            return Some(Hit::Add);
        }
        if self.grown
            && let Some(index) =
                (0..count).find(|&index| self.thumbnail(index, count, output).contains(point))
        {
            return Some(Hit::Thumbnail(index));
        }
        if let Some(index) = (0..count).find(|&index| {
            self.layout_button(index, count, output)
                .is_some_and(|button| button.contains(point))
        }) {
            return Some(Hit::Layout(index));
        }
        Some(if self.peeking() { Hit::Add } else { Hit::Bar })
    }

    pub fn hover(
        &mut self,
        point: Point<f64, Logical>,
        count: usize,
        addable: bool,
        output: Size<f64, Logical>,
        now: Duration,
    ) {
        let entered = !self.grown && self.within(point);
        if entered {
            self.grow(now);
        }
        let docking = match self.opening {
            Some(Opening {
                stage: Stage::Docking { at, .. },
                ..
            }) => Some(at),
            _ => None,
        };
        let hovered = match self.hit(point, count, output) {
            Some(Hit::Close(index) | Hit::Thumbnail(index))
                if count > 1 && docking != Some(index) =>
            {
                Some(index)
            }
            _ => None,
        };
        self.hovered = hovered;
        let peeking = self.grown
            && self.moving.is_none()
            && self.within(point)
            && self.beside_add(point, count, output);
        match &mut self.opening {
            Some(opening) if !matches!(opening.stage, Stage::Preview) => {}
            _ if !addable => self.opening = None,
            Some(opening) => opening.aim(peeking, now),
            None if peeking => self.opening = Some(Opening::new(Stage::Preview, 0.0, true, now)),
            None => {}
        }
    }

    fn peeking(&self) -> bool {
        self.opening
            .as_ref()
            .is_some_and(|opening| matches!(opening.stage, Stage::Preview) && opening.wanted)
    }

    pub fn close(&self) -> Option<usize> {
        self.hovered.filter(|_| self.closable)
    }

    pub fn dock(&mut self, at: usize, now: Duration) {
        let peek = match &self.opening {
            Some(Opening {
                stage: Stage::Preview,
                progress,
                ..
            }) => progress.value,
            _ => 1.0,
        };
        self.opening = self
            .grown
            .then(|| Opening::new(Stage::Docking { at, peek }, 0.0, true, now));
    }

    pub fn remove(&mut self, at: usize, now: Duration) {
        self.opening = self
            .grown
            .then(|| Opening::new(Stage::Removal { at }, 1.0, false, now));
    }

    pub fn thumbnail(
        &self,
        index: usize,
        count: usize,
        output: Size<f64, Logical>,
    ) -> Rectangle<f64, Logical> {
        let (at, gap, peek) = self.opened();
        let at = at.unwrap_or(count);
        let docking = usize::from(peek.is_some());
        let others = count - docking;
        let cells = self.cells(others, gap, output);
        match peek {
            Some(peek) if index == at => {
                let entering = self.entering(&cells, peek, output).loc;
                let docked = self.cells(others, 1.0, output).first + at as f64 * cells.slot;
                let mut thumbnail = self.cell(&cells, docked);
                thumbnail.loc = entering + (thumbnail.loc - entering).upscale(gap);
                thumbnail
            }
            _ => {
                let position = index - usize::from(docking > 0 && index > at);
                let shift = if index >= at { gap * cells.slot } else { 0.0 };
                self.cell(&cells, cells.first + position as f64 * cells.slot + shift)
            }
        }
    }

    pub fn preview(
        &self,
        count: usize,
        output: Size<f64, Logical>,
    ) -> Option<Rectangle<f64, Logical>> {
        self.opening
            .as_ref()
            .filter(|opening| matches!(opening.stage, Stage::Preview))
            .map(|opening| {
                let cells = self.cells(count, 0.0, output);
                self.entering(&cells, opening.progress.value, output)
            })
    }

    pub fn gap_at(
        &self,
        point: Point<f64, Logical>,
        count: usize,
        output: Size<f64, Logical>,
    ) -> Option<usize> {
        if !self.grown || !self.within(point) || self.beside_add(point, count, output) {
            return None;
        }
        let along = self.axis.along(point);
        let mut at = 0;
        for index in 0..count {
            let cell = self.span(index, count, output);
            if cell.contains(&along) {
                return None;
            }
            if along >= cell.end {
                at = index + 1;
            }
        }
        Some(at)
    }

    pub fn span(&self, index: usize, count: usize, output: Size<f64, Logical>) -> Range<f64> {
        let thumbnail = self.thumbnail(index, count, output);
        let start = self.axis.along(thumbnail.loc);
        start..start + self.axis.length(thumbnail.size) + self.row(count, output).caption
    }

    pub fn shows_layouts(&self, count: usize, output: Size<f64, Logical>) -> bool {
        self.grown && self.row(count, output).layouts
    }

    pub fn layout_button(
        &self,
        index: usize,
        count: usize,
        output: Size<f64, Logical>,
    ) -> Option<Rectangle<f64, Logical>> {
        self.shows_layouts(count, output)
            .then(|| self.beside_the_name(index, self.thumbnail(index, count, output)))
    }

    pub fn beside_the_name(
        &self,
        index: usize,
        thumbnail: Rectangle<f64, Logical>,
    ) -> Rectangle<f64, Logical> {
        let before = self.names[index] + LAYOUT_GAP;
        let left = (thumbnail.size.w - before - LAYOUT_WIDTH) / 2.0 + before;
        Rectangle::new(
            thumbnail.loc + Point::from((left, thumbnail.size.h + NAME_GAP)),
            Size::from((LAYOUT_WIDTH, LAYOUT_HEIGHT)),
        )
    }

    pub fn hold_gap(&mut self, at: Option<usize>, now: Duration) {
        if let Some(opening) = &mut self.opening {
            match opening.stage {
                Stage::Gap { at: open } if at.is_none_or(|at| at == open) => {
                    return opening.aim(at.is_some(), now);
                }
                Stage::Gap { .. } => {}
                _ => return,
            }
        }
        if let Some(at) = at {
            self.opening = Some(Opening::new(Stage::Gap { at }, 0.0, true, now));
        }
    }

    pub fn gap(&self, count: usize, output: Size<f64, Logical>) -> Option<Rectangle<f64, Logical>> {
        let Some(Opening {
            stage: Stage::Gap { at },
            progress,
            ..
        }) = &self.opening
        else {
            return None;
        };
        let cells = self.cells(count, progress.value, output);
        let full = self.cell(&cells, cells.first + *at as f64 * cells.slot);
        let inset = full.size.to_point().upscale((1.0 - progress.value) / 2.0);
        Some(Rectangle::new(
            full.loc + inset,
            full.size.upscale(progress.value),
        ))
    }

    pub fn moved(
        &self,
        pointer: Point<f64, Logical>,
        count: usize,
        output: Size<f64, Logical>,
    ) -> Option<(usize, usize, Rectangle<f64, Logical>)> {
        let (from, grip) = self.moving?;
        let mut thumbnail = self.thumbnail(from, count, output);
        let along = self.axis.along(pointer) - grip;
        thumbnail.loc = self.axis.point(along, self.axis.across(thumbnail.loc));
        let centre = along + self.axis.length(thumbnail.size) / 2.0;
        let to = self.slot_at(centre, count, output);
        Some((from, to, thumbnail))
    }

    pub fn placed(
        &self,
        index: usize,
        count: usize,
        output: Size<f64, Logical>,
        pointer: Point<f64, Logical>,
    ) -> Rectangle<f64, Logical> {
        match self.moved(pointer, count, output) {
            Some((from, _, thumbnail)) if index == from => thumbnail,
            Some((from, to, _)) => self.thumbnail(moved_index(index, from, to), count, output),
            None => self.thumbnail(index, count, output),
        }
    }

    pub fn at_rest(&self) -> bool {
        !self.growth.moving()
            && self
                .opening
                .as_ref()
                .is_none_or(|opening| !opening.progress.moving())
    }
}

pub fn split_shares(
    thumbnail: Rectangle<f64, Logical>,
    left: f64,
) -> (Rectangle<f64, Logical>, Rectangle<f64, Logical>) {
    let left_width = thumbnail.size.w * left;
    (
        Rectangle::new(thumbnail.loc, Size::from((left_width, thumbnail.size.h))),
        Rectangle::new(
            thumbnail.loc + Point::from((left_width, 0.0)),
            Size::from((thumbnail.size.w - left_width, thumbnail.size.h)),
        ),
    )
}

pub fn miniature(
    thumbnail: Rectangle<f64, Logical>,
    frame: Point<f64, Logical>,
    output: Size<f64, Logical>,
) -> (Point<f64, Logical>, f64) {
    let factor = thumbnail.size.h / output.h;
    (thumbnail.loc + frame.upscale(factor), factor)
}

pub fn fitted(
    share: Rectangle<f64, Logical>,
    size: Size<f64, Logical>,
) -> (Point<f64, Logical>, f64) {
    let scale = share.size.w / size.w.max(f64::EPSILON);
    let top = share.loc.y + (share.size.h - size.h * scale) / 2.0;
    (Point::from((share.loc.x, top)), scale)
}

pub fn close_centre(thumbnail: Rectangle<f64, Logical>) -> Point<f64, Logical> {
    thumbnail.loc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspaces::desktops::after_insertion;

    const LONGER_SIDE: f64 = 2560.0;

    fn display() -> Size<f64, Logical> {
        Size::from((2560.0, 1440.0))
    }

    fn grown() -> Strip {
        Strip {
            grown: true,
            growth: Spring::resting(1.0),
            ..Strip::default()
        }
    }

    #[test]
    fn on_2560_by_1440_thumbnails_are_160_by_90_at_29_and_32_apart_in_a_centred_row() {
        for lefts in [&[1200.0][..], &[1104.0, 1296.0], &[1008.0, 1200.0, 1392.0]] {
            for (index, &left) in lefts.iter().enumerate() {
                assert_eq!(
                    Strip::default().thumbnail(index, lefts.len(), display()),
                    Rectangle::new(Point::from((left, 29.0)), Size::from((160.0, 90.0)))
                );
            }
        }
    }

    #[test]
    fn the_pill_is_the_current_cell_of_a_centred_row_of_cells_95_wide() {
        let cell = |left: f64| Rectangle::new(Point::from((left, 7.0)), Size::from((95.0, 24.0)));
        assert_eq!(Strip::default().pill(0, 1, display()), cell(1232.5));
        assert_eq!(Strip::default().pill(0, 2, display()), cell(1185.0));
        assert_eq!(Strip::default().pill(1, 2, display()), cell(1280.0));
        assert_eq!(Strip::default().pill(1, 3, display()), cell(1232.5));
    }

    #[test]
    fn the_close_circle_of_the_hovered_thumbnail_wins_over_the_thumbnail_once_closable() {
        let mut strip = grown();
        let inside_corner = Point::from((1205.0, 34.0));
        let left_of_corner = Point::from((1190.0, 29.0));
        assert_eq!(
            strip.hit(inside_corner, 3, display()),
            Some(Hit::Thumbnail(1))
        );
        assert_eq!(strip.hit(left_of_corner, 3, display()), Some(Hit::Bar));
        strip.hovered = Some(1);
        assert_eq!(strip.hit(left_of_corner, 3, display()), Some(Hit::Bar));
        strip.closable = true;
        assert_eq!(strip.hit(inside_corner, 3, display()), Some(Hit::Close(1)));
        assert_eq!(strip.hit(left_of_corner, 3, display()), Some(Hit::Close(1)));
        assert_eq!(
            strip.hit(Point::from((1260.0, 100.0)), 3, display()),
            Some(Hit::Thumbnail(1))
        );
    }

    #[test]
    fn a_collapsed_strip_has_no_thumbnail_to_hit() {
        let strip = Strip::default();
        assert_eq!(
            strip.hit(Point::from((1280.0, 35.0)), 1, display()),
            Some(Hit::Bar)
        );
        assert_eq!(
            strip.hit(Point::from((2533.5, 20.0)), 1, display()),
            Some(Hit::Add)
        );
        assert_eq!(strip.hit(Point::from((1280.0, 40.0)), 1, display()), None);
    }

    #[test]
    fn the_pointer_entering_the_strip_grows_it_and_it_stays_grown() {
        let mut strip = Strip::default();
        strip.hover(
            Point::from((1280.0, 60.0)),
            1,
            true,
            display(),
            Duration::ZERO,
        );
        assert!(!strip.grown);
        strip.hover(
            Point::from((1280.0, 39.0)),
            1,
            true,
            display(),
            Duration::ZERO,
        );
        assert!(strip.grown);
        assert_eq!(strip.hovered, None);
        while strip.advance(Duration::from_secs(1), LONGER_SIDE) {}
        assert_eq!(strip.breadth(), 146.0);
        strip.hover(
            Point::from((1280.0, 600.0)),
            1,
            true,
            display(),
            Duration::from_secs(2),
        );
        assert!(strip.grown && strip.hovered.is_none());
        assert!(!strip.advance(Duration::from_secs(3), LONGER_SIDE));
        assert_eq!(strip.room(), Size::from((0, 146)));
        assert_eq!(
            strip.hit(Point::from((1280.0, 140.0)), 1, display()),
            Some(Hit::Bar)
        );
        assert_eq!(
            strip.hit(Point::from((2533.5, 77.5)), 1, display()),
            Some(Hit::Add)
        );
    }

    #[test]
    fn a_window_held_off_the_thumbnails_opens_a_slot_where_its_new_space_lands() {
        let strip = grown();
        let at = |x: f64| strip.gap_at(Point::from((x, 60.0)), 3, display());
        assert_eq!(at(900.0), Some(0));
        assert_eq!(at(1180.0), Some(1));
        assert_eq!(at(1050.0), None);
        assert_eq!(at(1700.0), Some(3));
        assert_eq!(at(2500.0), None);
        let open = staged(Stage::Gap { at: 1 }, 1.0);
        assert_eq!(
            open.gap_at(Point::from((1180.0, 60.0)), 3, display()),
            Some(1)
        );
        assert_eq!(
            open.gap(3, display()),
            Some(Strip::default().thumbnail(1, 4, display()))
        );
        let mut docking = staged(Stage::Docking { at: 3, peek: 1.0 }, 0.5);
        docking.hold_gap(Some(1), Duration::ZERO);
        assert!(docking.gap(3, display()).is_none());
    }

    fn staged(stage: Stage, value: f64) -> Strip {
        Strip {
            opening: Some(Opening {
                stage,
                progress: Spring::resting(value),
                wanted: true,
            }),
            ..grown()
        }
    }

    fn edge_rect(peek: f64) -> Rectangle<f64, Logical> {
        Rectangle::new(
            Point::from((2560.0 - peek * 80.0, 29.0)),
            Size::from((160.0, 90.0)),
        )
    }

    #[test]
    fn the_preview_slides_in_until_its_centre_is_on_the_right_edge_and_moves_no_thumbnail() {
        let near_edge = Point::from((2500.0, 60.0));
        let mut strip = grown();
        strip.hover(near_edge, 16, false, display(), Duration::ZERO);
        assert!(strip.opening.is_none() && strip.preview(3, display()).is_none());
        strip.hover(near_edge, 3, true, display(), Duration::ZERO);
        assert_eq!(strip.preview(3, display()), Some(edge_rect(0.0)));
        while strip.advance(Duration::from_secs(1), LONGER_SIDE) {}
        assert_eq!(strip.preview(3, display()), Some(edge_rect(1.0)));
        for index in 0..3 {
            assert_eq!(
                strip.thumbnail(index, 3, display()),
                grown().thumbnail(index, 3, display())
            );
        }
        strip.hover(
            Point::from((1280.0, 60.0)),
            3,
            true,
            display(),
            Duration::from_secs(2),
        );
        while strip.advance(Duration::from_secs(3), LONGER_SIDE) {}
        assert!(strip.opening.is_none());
    }

    #[test]
    fn docking_starts_with_the_others_in_place_and_the_new_one_where_the_preview_was() {
        for (at, count) in [(1, 1), (2, 3), (1, 3)] {
            for (preview, peek) in [(None, 1.0), (Some(0.4), 0.4)] {
                let mut strip = preview.map_or_else(grown, |value| staged(Stage::Preview, value));
                strip.dock(at, Duration::ZERO);
                assert_eq!(strip.thumbnail(at, count + 1, display()), edge_rect(peek));
                for index in 0..count {
                    assert_eq!(
                        strip.thumbnail(after_insertion(at, index), count + 1, display()),
                        grown().thumbnail(index, count, display())
                    );
                }
            }
        }
    }

    #[test]
    fn docking_ends_at_the_row_of_n_plus_1() {
        for (at, count) in [(1, 1), (2, 3), (1, 3)] {
            let strip = staged(Stage::Docking { at, peek: 0.4 }, 1.0);
            for index in 0..=count {
                assert_eq!(
                    strip.thumbnail(index, count + 1, display()),
                    grown().thumbnail(index, count + 1, display())
                );
            }
        }
    }

    #[test]
    fn a_full_screen_space_after_the_new_desktop_moves_right_while_it_docks() {
        let strip = staged(Stage::Docking { at: 2, peek: 1.0 }, 0.5);
        let plain = grown();
        assert!(strip.thumbnail(3, 4, display()).loc.x > plain.thumbnail(2, 3, display()).loc.x);
        assert!(strip.thumbnail(1, 4, display()).loc.x < plain.thumbnail(1, 3, display()).loc.x);
    }

    #[test]
    fn removal_starts_at_the_old_row_and_ends_at_the_row_of_n() {
        for (at, count) in [(0, 1), (1, 1), (1, 3), (3, 3)] {
            let started = staged(Stage::Removal { at }, 1.0);
            let ended = staged(Stage::Removal { at }, 0.0);
            for index in 0..count {
                assert_eq!(
                    started.thumbnail(index, count, display()),
                    grown().thumbnail(after_insertion(at, index), count + 1, display())
                );
                assert_eq!(
                    ended.thumbnail(index, count, display()),
                    grown().thumbnail(index, count, display())
                );
            }
        }
    }

    #[test]
    fn a_window_lands_on_its_miniature_and_a_split_share_holds_it_whole_centred_down_its_height() {
        let thumbnail = Rectangle::new(Point::from((1104.0, 29.0)), Size::from((160.0, 90.0)));
        assert_eq!(
            miniature(thumbnail, Point::from((320.0, 160.0)), display()),
            (Point::from((1124.0, 39.0)), 1.0 / 16.0)
        );
        let (left, right) = split_shares(thumbnail, 0.25);
        assert_eq!(
            (left, right),
            (
                Rectangle::new(Point::from((1104.0, 29.0)), Size::from((40.0, 90.0))),
                Rectangle::new(Point::from((1144.0, 29.0)), Size::from((120.0, 90.0)))
            )
        );
        assert_eq!(
            fitted(right, Size::from((1200.0, 600.0))),
            (Point::from((1144.0, 44.0)), 0.1)
        );
    }

    #[test]
    fn slot_at_picks_the_nearest_thumbnail_centre_and_clamps_to_the_row() {
        let slot_at = |along: f64| Strip::default().slot_at(along, 3, display());
        assert_eq!(slot_at(1088.0 + 95.0), 0);
        assert_eq!(slot_at(1088.0 + 97.0), 1);
        assert_eq!(slot_at(1280.0 + 97.0), 2);
        assert_eq!(slot_at(0.0), 0);
        assert_eq!(slot_at(2560.0), 2);
    }

    #[test]
    fn a_new_desktop_docking_from_under_the_plus_leaves_the_plus_its_click() {
        let mut strip = grown();
        strip.dock(3, Duration::ZERO);
        let on_plus = grown().add_centre(3, display());
        assert!(strip.thumbnail(3, 4, display()).contains(on_plus));
        assert_eq!(strip.hit(on_plus, 4, display()), Some(Hit::Add));
    }

    #[test]
    fn the_whole_desktop_that_peeks_at_the_edge_takes_the_click_of_the_plus() {
        let mut strip = grown();
        let beside_plus = Point::from((display().w - 60.0, 50.0));
        assert_eq!(strip.hit(beside_plus, 3, display()), Some(Hit::Bar));
        strip.hover(beside_plus, 3, false, display(), Duration::ZERO);
        assert_eq!(strip.hit(beside_plus, 3, display()), Some(Hit::Bar));
        strip.hover(beside_plus, 3, true, display(), Duration::ZERO);
        assert_eq!(strip.hit(beside_plus, 3, display()), Some(Hit::Add));
    }

    #[test]
    fn sixteen_desktops_on_a_narrow_display_shrink_to_a_row_clear_of_the_plus_with_whole_gaps() {
        let narrow = Size::from((800.0, 600.0));
        let strip = grown();
        let first = strip.thumbnail(0, 16, narrow);
        let last = strip.thumbnail(15, 16, narrow);
        let plus_left = grown().add_centre(16, narrow).x - ADD_SIZE / 2.0;
        assert!(first.loc.x > narrow.w - plus_left && last.loc.x + last.size.w < plus_left);
        assert!((first.size.w / first.size.h - narrow.w / narrow.h).abs() < 1e-9);
        for index in 1..16 {
            let left = strip.thumbnail(index - 1, 16, narrow);
            let right = strip.thumbnail(index, 16, narrow);
            assert!((right.loc.x - (left.loc.x + left.size.w) - ALONG_THE_TOP.gap).abs() < 1e-9);
        }
        let on_plus = grown().add_centre(16, narrow);
        assert_eq!(strip.hit(on_plus, 16, narrow), Some(Hit::Add));
    }

    fn down_the_side(strip: Strip) -> Strip {
        Strip {
            axis: Axis::Vertical,
            ..strip
        }
    }

    #[test]
    fn down_the_side_thumbnails_keep_their_size_one_under_another_with_the_plus_after_the_last() {
        let strip = down_the_side(grown());
        let thumbnails = [0, 1, 2].map(|index| strip.thumbnail(index, 3, display()));
        for (index, top) in [539.0, 665.0, 791.0].into_iter().enumerate() {
            let expected = Rectangle::new(Point::from((20.0, top)), Size::from((160.0, 90.0)));
            assert_eq!(thumbnails[index], expected);
        }
        let plus = strip.add_centre(3, display());
        assert_eq!(plus, Point::from((100.0, 901.0 + 16.0 + 10.0)));
        assert_eq!(strip.hit(plus, 3, display()), Some(Hit::Add));
        let at = |x: f64, y: f64| strip.hit(Point::from((x, y)), 3, display());
        assert_eq!(at(100.0, 700.0), Some(Hit::Thumbnail(1)));
        assert_eq!(at(199.0, 1200.0), Some(Hit::Bar));
        assert_eq!(at(200.0, 700.0), None);
        let collapsed = down_the_side(Strip::default());
        let names = collapsed.pill(2, 3, display());
        assert_eq!(names.size, Size::from((95.0, 24.0)));
        assert!(collapsed.add_centre(3, display()).y > names.loc.y + names.size.h);
        assert_eq!(collapsed.room(), Size::from((109, 0)));
    }

    #[test]
    fn down_the_side_the_bar_starts_past_a_dock_on_that_side_which_keeps_its_clicks() {
        let strip = Strip {
            behind: 84.0,
            ..down_the_side(grown())
        };
        assert_eq!(strip.shift(1.0), Point::from((84.0, 0.0)));
        assert_eq!(strip.shift(0.0), Point::from((-200.0, 0.0)));
        assert_eq!(strip.room(), Size::from((284, 0)));
        let bar = strip.bar(display());
        assert_eq!((bar.loc.x, bar.size.w, bar.size.h), (-84.0, 284.0, 1440.0));
        assert_eq!(strip.hit(Point::from((-10.0, 700.0)), 3, display()), None);
    }

    #[test]
    fn down_the_side_a_window_opens_its_slot_between_the_names_and_not_beside_the_plus() {
        let strip = down_the_side(grown());
        let at = |y: f64| strip.gap_at(Point::from((60.0, y)), 3, display());
        assert_eq!(at(100.0), Some(0));
        assert_eq!(at(600.0), None);
        assert_eq!(at(645.0), None);
        assert_eq!(at(660.0), Some(1));
        assert_eq!(at(931.0), None);
        assert_eq!(at(1100.0), Some(3));
    }

    #[test]
    fn down_the_side_the_new_desktop_enters_from_the_edge_to_the_place_after_the_last() {
        let mut strip = down_the_side(grown());
        let plus = strip.add_centre(3, display());
        strip.hover(plus, 3, true, display(), Duration::ZERO);
        while strip.advance(Duration::from_secs(1), LONGER_SIDE) {}
        let peeking = strip.preview(3, display()).unwrap();
        assert_eq!(peeking.loc, Point::from((-80.0, 917.0)));
        strip.dock(3, Duration::ZERO);
        assert_eq!(strip.thumbnail(3, 4, display()), peeking);
        let docked = down_the_side(staged(Stage::Docking { at: 3, peek: 1.0 }, 1.0));
        for index in 0..4 {
            assert_eq!(
                docked.thumbnail(index, 4, display()),
                down_the_side(grown()).thumbnail(index, 4, display())
            );
        }
    }

    #[test]
    fn each_desktop_has_the_button_of_its_layout_beside_its_name_and_only_while_they_are_wanted() {
        const NAME: f64 = 64.0;
        let beside = |index: usize, strip: &Strip| {
            let thumbnail = strip.thumbnail(index, 3, display());
            let middle = thumbnail.loc.x + thumbnail.size.w / 2.0;
            let after_the_name = middle + (NAME + LAYOUT_GAP) / 2.0;
            let name = thumbnail.loc.y + thumbnail.size.h + NAME_GAP + LAYOUT_HEIGHT / 2.0;
            strip.hit(Point::from((after_the_name, name)), 3, display())
        };
        assert_eq!(beside(1, &grown()), Some(Hit::Bar));
        for strip in [grown(), down_the_side(grown())] {
            let edge = strip.expanded_edge();
            let strip = Strip {
                layouts: true,
                names: [NAME; MAX_DESKTOPS],
                ..strip
            };
            assert_eq!(beside(0, &strip), Some(Hit::Layout(0)));
            assert_eq!(beside(2, &strip), Some(Hit::Layout(2)));
            let row = strip.axis.across(strip.layout_row());
            assert_eq!(strip.expanded_edge() - edge, row);
            let thumbnail = strip.thumbnail(2, 3, display());
            let button = strip.layout_button(2, 3, display()).unwrap();
            let name = button.loc.x - LAYOUT_GAP - NAME;
            let after = button.loc.x + button.size.w;
            assert_eq!(
                name - thumbnail.loc.x,
                thumbnail.loc.x + thumbnail.size.w - after
            );
            assert!(strip.axis.across(button.loc) + strip.axis.breadth(button.size) < edge + row);
            let collapsed = Strip {
                layouts: true,
                ..strip.closed()
            };
            assert!(collapsed.layout_button(0, 3, display()).is_none());
        }
        let small = Size::from((1280.0, 800.0));
        let crowded = Strip {
            layouts: true,
            ..down_the_side(grown())
        };
        let most = (1..=MAX_DESKTOPS)
            .filter(|&count| crowded.shows_layouts(count, small))
            .max();
        assert_eq!(most, Some(10));
    }

    #[test]
    fn down_the_side_sixteen_desktops_and_the_plus_stay_on_a_small_display() {
        let small = Size::from((1280.0, 800.0));
        let strip = down_the_side(grown());
        for index in 0..16 {
            let span = strip.span(index, 16, small);
            assert!(
                span.start > 0.0
                    && (index == 15 || span.end < strip.span(index + 1, 16, small).start)
            );
        }
        assert!(strip.add_centre(16, small).y + ADD_SIZE / 2.0 < 800.0);
    }
}
