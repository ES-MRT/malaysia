use config::{MAIN_WIDTHS, SpaceLayout};
use smithay::utils::{FrameExtents, Logical, Point, Rectangle, Size};

type Frame = Rectangle<i32, Logical>;

#[derive(Clone, Copy)]
pub struct Measures {
    pub window_gap: i32,
    pub edge_gap: i32,
    pub lone_without_gaps: bool,
    pub main_width: f32,
    pub main_beside_tabs: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Left,
    Right,
    Above,
    Below,
}

fn share(start: i32, length: i32, gap: i32, parts: i32, index: i32) -> (i32, i32) {
    let room = (length - gap * (parts - 1)).max(parts);
    let edge = |index: i32| start + room * index / parts + gap * index;
    (edge(index), edge(index + 1) - gap - edge(index))
}

fn column(area: Frame, gap: i32, parts: usize, index: usize) -> Frame {
    let (x, w) = share(
        area.loc.x,
        area.size.w,
        gap,
        parts.max(1) as i32,
        index as i32,
    );
    Rectangle::new((x, area.loc.y).into(), (w, area.size.h).into())
}

fn row(area: Frame, gap: i32, parts: usize, index: usize) -> Frame {
    let turned = |frame: Frame| {
        Rectangle::new(
            Point::from((frame.loc.y, frame.loc.x)),
            Size::from((frame.size.h, frame.size.w)),
        )
    };
    turned(column(turned(area), gap, parts, index))
}

fn split_main(area: Frame, gap: i32, main_width: f32) -> (Frame, Frame) {
    let room = (area.size.w - gap).max(2);
    let main = ((room as f32 * main_width) as i32).clamp(1, room - 1);
    (
        Rectangle::new(area.loc, (main, area.size.h).into()),
        Rectangle::new(
            (area.loc.x + main + gap, area.loc.y).into(),
            (room - main, area.size.h).into(),
        ),
    )
}

fn spiral(mut rest: Frame, gap: i32, count: usize, index: usize) -> Frame {
    for turn in 0..index {
        rest = halves(rest, gap, turn).1;
    }
    match index + 1 == count {
        true => rest,
        false => halves(rest, gap, index).0,
    }
}

fn halves(area: Frame, gap: i32, turn: usize) -> (Frame, Frame) {
    let part = match turn % 2 {
        0 => column,
        _ => row,
    };
    (part(area, gap, 2, 0), part(area, gap, 2, 1))
}

fn grid(area: Frame, gap: i32, count: usize, index: usize) -> Frame {
    let columns = (count as f64).sqrt().ceil() as usize;
    let rows = count.div_ceil(columns);
    let in_row = match index / columns + 1 == rows {
        true => count - columns * (rows - 1),
        false => columns,
    };
    let line = row(area, gap, rows, index / columns);
    column(line, gap, in_row, index % columns)
}

fn ribbon(area: Frame, gap: i32, count: usize, index: usize, active: usize) -> Frame {
    let width = ((area.size.w - gap) / 2).max(1);
    let step = width + gap;
    let furthest = (count as i32 * step - gap - area.size.w).max(0);
    let centred = active as i32 * step - (area.size.w - width) / 2;
    let x = area.loc.x + index as i32 * step - centred.clamp(0, furthest);
    Rectangle::new((x, area.loc.y).into(), (width, area.size.h).into())
}

fn arranged_area(layout: SpaceLayout, work: Frame, count: usize, measures: Measures) -> Frame {
    let alone = count == 1
        || layout == SpaceLayout::OneAtATime
        || layout == SpaceLayout::Tabs && !measures.main_beside_tabs;
    let gap = match alone && measures.lone_without_gaps {
        true => 0,
        false => measures.edge_gap,
    };
    work - FrameExtents::new(gap, gap, gap, gap)
}

pub fn frames(
    layout: SpaceLayout,
    work: Frame,
    count: usize,
    active: usize,
    measures: Measures,
) -> impl Iterator<Item = Frame> {
    let area = arranged_area(layout, work, count, measures);
    let gap = measures.window_gap;
    (0..count).map(move |index| match layout {
        _ if count == 1 => area,
        SpaceLayout::MainAndStack => {
            let (main, stack) = split_main(area, gap, measures.main_width);
            match index {
                0 => main,
                _ => row(stack, gap, count - 1, index - 1),
            }
        }
        SpaceLayout::Tabs if measures.main_beside_tabs => {
            let (main, tabs) = split_main(area, gap, measures.main_width);
            if index == 0 { main } else { tabs }
        }
        SpaceLayout::Columns => column(area, gap, count, index),
        SpaceLayout::Grid => grid(area, gap, count, index),
        SpaceLayout::Spiral => spiral(area, gap, count, index),
        SpaceLayout::Ribbon => ribbon(area, gap, count, index, active),
        _ => area,
    })
}

pub fn main_width_at(work: Frame, count: usize, measures: Measures, x: f64) -> f32 {
    let area = arranged_area(SpaceLayout::MainAndStack, work, count, measures);
    let gap = measures.window_gap;
    let main = x - f64::from(area.loc.x) - f64::from(gap) / 2.0;
    let share = main / f64::from((area.size.w - gap).max(1));
    (share as f32).clamp(*MAIN_WIDTHS.start(), *MAIN_WIDTHS.end())
}

pub fn distance(from: Frame, to: Frame, side: Side) -> Option<i32> {
    let far = |frame: Frame| frame.loc + frame.size.to_point();
    let (along, distance) = match side {
        Side::Left => (false, from.loc.x - far(to).x),
        Side::Right => (false, to.loc.x - far(from).x),
        Side::Above => (true, from.loc.y - far(to).y),
        Side::Below => (true, to.loc.y - far(from).y),
    };
    let level = match along {
        true => from.loc.x < far(to).x && to.loc.x < far(from).x,
        false => from.loc.y < far(to).y && to.loc.y < far(from).y,
    };
    (level && distance >= 0).then_some(distance)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INSIDE: [SpaceLayout; 4] = [
        SpaceLayout::MainAndStack,
        SpaceLayout::Columns,
        SpaceLayout::Grid,
        SpaceLayout::Spiral,
    ];

    fn work() -> Frame {
        Rectangle::new((7, 30).into(), (1913, 1021).into())
    }

    fn measures(window_gap: i32, edge_gap: i32) -> Measures {
        Measures {
            window_gap,
            edge_gap,
            lone_without_gaps: false,
            main_width: 0.55,
            main_beside_tabs: true,
        }
    }

    fn arranged(layout: SpaceLayout, count: usize, measures: Measures) -> Vec<Frame> {
        frames(layout, work(), count, 0, measures).collect()
    }

    fn grown(frame: Frame, by: i32) -> Frame {
        frame + FrameExtents::new(0, by, 0, by)
    }

    #[test]
    fn windows_with_their_gaps_fill_the_area_without_overlap_nor_a_lost_pixel() {
        for layout in INSIDE {
            for count in 1..=12 {
                for (gap, edge) in [(0, 0), (10, 10), (7, 3)] {
                    let area = work() - FrameExtents::new(edge, edge, edge, edge);
                    let cells: Vec<_> = arranged(layout, count, measures(gap, edge))
                        .into_iter()
                        .inspect(|frame| assert!(area.contains_rect(*frame), "{layout:?} {count}"))
                        .map(|frame| grown(frame, gap))
                        .collect();
                    let covered: i32 = cells.iter().map(|cell| cell.size.w * cell.size.h).sum();
                    let whole = grown(area, gap).size;
                    assert_eq!(covered, whole.w * whole.h, "{layout:?} {count} {gap}");
                    for (index, cell) in cells.iter().enumerate() {
                        assert!(
                            !cells[..index].iter().any(|other| other.overlaps(*cell)),
                            "{layout:?} {count} {gap}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn equal_parts_differ_by_one_pixel_at_most() {
        for count in 1..=12 {
            let widths: Vec<_> = arranged(SpaceLayout::Columns, count, measures(7, 3))
                .iter()
                .map(|frame| frame.size.w)
                .collect();
            assert!(widths.iter().max().unwrap() - widths.iter().min().unwrap() <= 1);
        }
    }

    #[test]
    fn a_lone_window_takes_the_whole_work_area_when_it_needs_no_gaps() {
        let tight = Measures {
            lone_without_gaps: true,
            ..measures(10, 10)
        };
        for layout in INSIDE.into_iter().chain([SpaceLayout::Ribbon]) {
            assert_eq!(arranged(layout, 1, tight), [work()]);
            assert_eq!(
                arranged(layout, 1, measures(10, 10))[0].loc,
                (17, 40).into()
            );
            assert_ne!(arranged(layout, 2, tight)[0].loc, work().loc);
        }
        assert_eq!(arranged(SpaceLayout::OneAtATime, 3, tight), [work(); 3]);
    }

    #[test]
    fn the_ribbon_centres_the_active_window_and_stops_at_its_ends() {
        let area = work() - FrameExtents::new(10, 10, 10, 10);
        let end = area.loc.x + area.size.w;
        let seen = |active| -> Vec<Frame> {
            frames(SpaceLayout::Ribbon, work(), 5, active, measures(10, 10)).collect()
        };
        assert_eq!(seen(0)[0].loc.x, area.loc.x);
        let last = seen(4)[4];
        assert_eq!(last.loc.x + last.size.w, end);
        for active in 1..4 {
            let frames = seen(active);
            let middle = frames[active];
            let left = middle.loc.x - area.loc.x;
            let right = end - middle.loc.x - middle.size.w;
            assert!((left - right).abs() <= 1, "{active}: {left} {right}");
            assert_eq!(middle.size.w, (area.size.w - 10) / 2);
            assert_eq!(frames[active + 1].loc.x - middle.loc.x, middle.size.w + 10);
        }
    }

    #[test]
    fn the_tabs_share_one_area_beside_the_main_window_or_the_whole_area_without_gaps() {
        let beside = arranged(SpaceLayout::Tabs, 4, measures(10, 10));
        let stack = arranged(SpaceLayout::MainAndStack, 2, measures(10, 10));
        assert_eq!(beside, [stack[0], stack[1], stack[1], stack[1]]);
        let all = Measures {
            main_beside_tabs: false,
            lone_without_gaps: true,
            ..measures(10, 10)
        };
        assert_eq!(arranged(SpaceLayout::Tabs, 3, all), [work(); 3]);
    }

    #[test]
    fn dragging_the_main_edge_gives_back_the_width_it_was_drawn_with_within_its_limits() {
        let drawn = arranged(SpaceLayout::MainAndStack, 3, measures(10, 10));
        let edge = f64::from(drawn[0].loc.x + drawn[0].size.w) + 5.0;
        let width = |x| main_width_at(work(), 3, measures(10, 10), x);
        assert!((width(edge) - 0.55).abs() < 0.001);
        assert_eq!(width(0.0), *MAIN_WIDTHS.start());
        assert_eq!(width(5000.0), *MAIN_WIDTHS.end());
    }

    #[test]
    fn a_neighbour_is_on_the_side_asked_for_and_level_with_the_window() {
        let grid = arranged(SpaceLayout::Grid, 4, measures(10, 10));
        let on = |from: usize, side| -> Vec<usize> {
            (0..4)
                .filter(|to| *to != from && distance(grid[from], grid[*to], side).is_some())
                .collect()
        };
        assert_eq!(on(0, Side::Right), [1]);
        assert_eq!(on(0, Side::Below), [2]);
        assert!(on(0, Side::Left).is_empty());
        assert_eq!(on(3, Side::Above), [1]);
        assert_eq!(on(3, Side::Left), [2]);
        let stack = arranged(SpaceLayout::MainAndStack, 3, measures(0, 0));
        assert_eq!(distance(stack[0], stack[2], Side::Right), Some(0));
    }
}
