use design::{WIDGET_GAP, WIDGET_SMALL};
use torin::prelude::{Area, Point2D, Size2D};

fn at(origin: (f32, f32), size: Size2D) -> Area {
    Area::new(Point2D::new(origin.0, origin.1), size)
}

fn inside(area: Area, screen: Size2D) -> Area {
    let clamp = |start: f32, length: f32, room: f32| start.min(room - length).max(0.0);
    at(
        (
            clamp(area.min_x(), area.width(), screen.width),
            clamp(area.min_y(), area.height(), screen.height),
        ),
        area.size,
    )
}

const CELL: f32 = WIDGET_SMALL + WIDGET_GAP;

fn fitting(room: f32) -> usize {
    ((room - WIDGET_GAP) / CELL).max(0.0) as usize
}

fn spanned(length: f32) -> usize {
    ((length + WIDGET_GAP) / CELL).round() as usize
}

fn starts(length: f32, room: f32) -> impl Iterator<Item = (usize, f32)> {
    (0..(fitting(room) + 1).saturating_sub(spanned(length)))
        .map(|cell| (cell, WIDGET_GAP + cell as f32 * CELL))
}

fn columns(width: f32, room: f32) -> impl Iterator<Item = f32> {
    let across = fitting(room);
    let left_over = room - WIDGET_GAP - across as f32 * CELL;
    starts(width, room).map(move |(column, start)| {
        match column + spanned(width) / 2 < across.div_ceil(2) {
            true => start,
            false => start + left_over,
        }
    })
}

fn cells(size: Size2D, screen: Size2D) -> Vec<Area> {
    columns(size.width, screen.width)
        .flat_map(|x| starts(size.height, screen.height).map(move |(_, y)| at((x, y), size)))
        .collect()
}

fn free_cells(size: Size2D, others: &[Area], screen: Size2D) -> impl Iterator<Item = Area> {
    cells(size, screen)
        .into_iter()
        .filter(|cell| !others.iter().any(|other| other.intersects(cell)))
}

fn nearest(area: Area, cells: impl Iterator<Item = Area>) -> Option<Area> {
    let distance = |cell: &Area| (cell.origin - area.origin).square_length();
    cells.min_by(|a, b| distance(a).total_cmp(&distance(b)))
}

pub fn settled(area: Area, others: &[Area], screen: Size2D) -> Option<Area> {
    nearest(area, free_cells(area.size, others, screen))
}

pub fn nudged(
    area: Area,
    others: &[Area],
    (right, down): (f32, f32),
    screen: Size2D,
) -> Option<Area> {
    let beyond = free_cells(area.size, others, screen).filter(|cell| {
        let step = cell.origin - area.origin;
        let (along, across) = match right != 0.0 {
            true => (step.x * right, step.y),
            false => (step.y * down, step.x),
        };
        along > 0.0 && across == 0.0
    });
    nearest(area, beyond)
}

pub fn laid_out(wanted: impl Iterator<Item = Area>, screen: Size2D) -> Vec<Area> {
    let mut placed: Vec<Area> = Vec::new();
    for area in wanted {
        let place = settled(area, &placed, screen).unwrap_or(inside(area, screen));
        placed.push(place);
    }
    placed
}

pub fn flowed(sizes: &[Size2D], width: f32) -> Vec<Area> {
    let (mut left, mut top, mut bottom) = (0.0, 0.0, 0.0);
    sizes
        .iter()
        .map(|size| {
            if left > 0.0 && left + size.width > width {
                (left, top) = (0.0, bottom + WIDGET_GAP);
            }
            let area = at((left, top), *size);
            left = area.max_x() + WIDGET_GAP;
            bottom = area.max_y().max(bottom);
            area
        })
        .collect()
}

pub fn index_in_flow(dragged: Area, others: &[Size2D], width: f32) -> usize {
    let distance = |index: usize| {
        let mut sizes = others.to_vec();
        sizes.insert(index, dragged.size);
        (flowed(&sizes, width)[index].center() - dragged.center()).square_length()
    };
    (0..=others.len())
        .min_by(|a, b| distance(*a).total_cmp(&distance(*b)))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Size2D = Size2D::new(1280.0, 700.0);

    fn small(x: f32, y: f32) -> Area {
        at((x, y), Size2D::new(164.0, 164.0))
    }

    fn origin(area: Option<Area>) -> Option<(f32, f32)> {
        area.map(|area| (area.min_x(), area.min_y()))
    }

    #[test]
    fn a_widget_moved_a_little_returns_to_its_cell_and_past_half_a_cell_takes_the_next() {
        let dropped = |x, y| origin(settled(small(x, y), &[], SCREEN));
        assert_eq!(dropped(22.0, 9.0), Some((16.0, 16.0)));
        assert_eq!(dropped(100.0, 16.0), Some((16.0, 16.0)));
        assert_eq!(dropped(110.0, 16.0), Some((196.0, 16.0)));
        assert_eq!(dropped(603.0, 311.0), Some((556.0, 376.0)));
        assert_eq!(dropped(2000.0, -50.0), Some((1100.0, 16.0)));
    }

    #[test]
    fn a_display_holds_the_cells_that_fit_and_both_edges_keep_the_same_margin() {
        for (width, height, across, down) in [
            (1280.0, 700.0, 7, 3),
            (1470.0, 830.0, 8, 4),
            (1920.0, 960.0, 10, 5),
            (2560.0, 1320.0, 14, 7),
            (1080.0, 1800.0, 5, 9),
        ] {
            let columns: Vec<f32> = columns(WIDGET_SMALL, width).collect();
            assert_eq!((columns.len(), fitting(height)), (across, down));
            assert_eq!(columns[0], WIDGET_GAP);
            assert_eq!(columns[across - 1], width - CELL);
            assert!(columns.windows(2).all(|pair| pair[1] - pair[0] >= CELL));
        }
    }

    #[test]
    fn a_larger_widget_takes_whole_cells_and_stays_inside() {
        let medium = Size2D::new(344.0, 164.0);
        let extra_large = Size2D::new(704.0, 344.0);
        let last = |size| origin(settled(at((5000.0, 5000.0), size), &[], SCREEN));
        assert_eq!(last(medium), Some((920.0, 376.0)));
        assert_eq!(last(extra_large), Some((560.0, 196.0)));
        assert_eq!(cells(extra_large, Size2D::new(700.0, 700.0)), []);
    }

    #[test]
    fn a_widget_dropped_on_another_goes_to_the_nearest_free_place() {
        let calendar = small(16.0, 16.0);
        let dropped = settled(small(120.0, 20.0), &[calendar], SCREEN);
        assert_eq!(origin(dropped), Some((196.0, 16.0)));
    }

    #[test]
    fn a_free_place_leaves_the_gap_to_every_neighbor() {
        let others = [small(16.0, 16.0), small(196.0, 16.0)];
        let medium = at((196.0, 16.0), Size2D::new(344.0, 164.0));
        let added = settled(medium, &others, SCREEN);
        assert_eq!(origin(added), Some((196.0, 196.0)));
    }

    #[test]
    fn widgets_added_from_the_corner_go_down_the_left_edge_first() {
        let mut placed = vec![small(16.0, 16.0)];
        placed.extend(settled(small(16.0, 16.0), &placed, SCREEN));
        assert_eq!(placed[1], small(16.0, 196.0));
        placed.extend(settled(small(16.0, 16.0), &placed, SCREEN));
        assert_eq!(placed[2], small(196.0, 16.0));
    }

    #[test]
    fn an_arrow_key_moves_a_widget_one_cell_and_past_a_neighbor() {
        let moved =
            |x, others: &[Area], toward| origin(nudged(small(x, 16.0), others, toward, SCREEN));
        let calendar = [small(196.0, 16.0)];
        assert_eq!(moved(16.0, &[], (1.0, 0.0)), Some((196.0, 16.0)));
        assert_eq!(moved(16.0, &[], (0.0, 1.0)), Some((16.0, 196.0)));
        assert_eq!(moved(376.0, &calendar, (-1.0, 0.0)), Some((16.0, 16.0)));
        assert_eq!(moved(16.0, &calendar, (1.0, 0.0)), Some((376.0, 16.0)));
        assert_eq!(moved(196.0, &[small(16.0, 16.0)], (-1.0, 0.0)), None);
        assert_eq!(moved(1100.0, &[], (1.0, 0.0)), None);
    }

    #[test]
    fn a_full_screen_takes_no_more_widgets() {
        let screen = Size2D::new(200.0, 200.0);
        assert_eq!(settled(small(0.0, 0.0), &[small(16.0, 16.0)], screen), None);
    }

    #[test]
    fn a_smaller_screen_keeps_every_widget_inside_and_apart() {
        let screen = Size2D::new(800.0, 500.0);
        let placed = laid_out(
            [small(16.0, 16.0), small(1100.0, 16.0), small(1000.0, 16.0)].into_iter(),
            screen,
        );
        assert_eq!(placed[0], small(16.0, 16.0));
        assert_eq!(placed[1], small(620.0, 16.0));
        assert_eq!(placed[2], small(620.0, 196.0));
    }

    #[test]
    fn a_column_pairs_small_widgets_and_gives_a_wide_one_its_own_row() {
        let (small, medium) = (Size2D::new(164.0, 164.0), Size2D::new(344.0, 164.0));
        let areas = flowed(&[small, small, small, medium, small], 344.0);
        assert_eq!(
            areas
                .iter()
                .map(|area| area.origin.to_tuple())
                .collect::<Vec<_>>(),
            [
                (0.0, 0.0),
                (180.0, 0.0),
                (0.0, 180.0),
                (0.0, 360.0),
                (0.0, 540.0)
            ]
        );
    }

    #[test]
    fn a_widget_dragged_over_the_column_goes_to_the_nearest_place_in_it() {
        let others = [Size2D::new(344.0, 164.0); 2];
        let over = |x, y| index_in_flow(small(x, y), &others, 344.0);
        assert_eq!(over(0.0, 10.0), 0);
        assert_eq!(over(60.0, 170.0), 1);
        assert_eq!(over(0.0, 600.0), 2);
    }
}
