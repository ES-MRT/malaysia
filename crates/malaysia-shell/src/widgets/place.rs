use malaysia_design::{WIDGET_GAP, WIDGET_SNAP};
use torin::prelude::{Area, Point2D, Size2D, Vector2D};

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

fn stops((start, end): (f32, f32), length: f32) -> [f32; 4] {
    [
        start,
        end - length,
        end + WIDGET_GAP,
        start - WIDGET_GAP - length,
    ]
}

fn across(area: &Area) -> (f32, f32) {
    (area.min_x(), area.max_x())
}

fn down(area: &Area) -> (f32, f32) {
    (area.min_y(), area.max_y())
}

fn edges(length: f32, room: f32) -> [f32; 2] {
    [WIDGET_GAP, room - WIDGET_GAP - length]
}

fn snapped(area: Area, others: &[Area], screen: Size2D) -> Area {
    let reach = WIDGET_GAP + WIDGET_SNAP;
    let near: Vec<&Area> = others
        .iter()
        .filter(|other| area.inflate(reach, reach).intersects(other))
        .collect();
    let nearest = |start: f32, stops: &mut dyn Iterator<Item = f32>| {
        stops
            .filter(|stop| (stop - start).abs() <= WIDGET_SNAP)
            .min_by(|a, b| (a - start).abs().total_cmp(&(b - start).abs()))
            .unwrap_or(start)
    };
    let x = nearest(
        area.min_x(),
        &mut near
            .iter()
            .flat_map(|other| stops(across(other), area.width()))
            .chain(edges(area.width(), screen.width)),
    );
    let y = nearest(
        area.min_y(),
        &mut near
            .iter()
            .flat_map(|other| stops(down(other), area.height()))
            .chain(edges(area.height(), screen.height)),
    );
    at((x, y), area.size)
}

pub fn settled(area: Area, others: &[Area], screen: Size2D) -> Option<Area> {
    let wanted = inside(snapped(inside(area, screen), others, screen), screen);
    let free = |area: &Area| !others.iter().any(|other| other.intersects(area));
    if free(&wanted) {
        return Some(wanted);
    }
    let crowded = |area: &Area| {
        let reach = WIDGET_GAP - 1.0;
        let around = area.inflate(reach, reach);
        others.iter().any(|other| other.intersects(&around))
    };
    let rows: Vec<f32> = others
        .iter()
        .flat_map(|other| stops(down(other), area.height()))
        .chain(edges(area.height(), screen.height))
        .chain([wanted.min_y()])
        .collect();
    others
        .iter()
        .flat_map(|other| stops(across(other), area.width()))
        .chain(edges(area.width(), screen.width))
        .chain([wanted.min_x()])
        .flat_map(|x| rows.iter().map(move |y| at((x, *y), area.size)))
        .filter(|place| inside(*place, screen) == *place && free(place))
        .min_by(|a, b| {
            let distance = |place: &Area| (place.origin - wanted.origin).square_length();
            crowded(a)
                .cmp(&crowded(b))
                .then(distance(a).total_cmp(&distance(b)))
                .then(a.min_x().total_cmp(&b.min_x()))
        })
}

pub fn nudged(
    area: Area,
    others: &[Area],
    (right, down): (f32, f32),
    screen: Size2D,
) -> Option<Area> {
    let mut moved = area.translate(Vector2D::new(right, down) * WIDGET_GAP);
    while let Some(other) = others
        .iter()
        .map(|other| other.inflate(WIDGET_GAP, WIDGET_GAP))
        .find(|other| other.intersects(&moved))
    {
        moved.origin = match (right, down) {
            (1.0, _) => Point2D::new(other.max_x(), moved.min_y()),
            (-1.0, _) => Point2D::new(other.min_x() - area.width(), moved.min_y()),
            (_, 1.0) => Point2D::new(moved.min_x(), other.max_y()),
            _ => Point2D::new(moved.min_x(), other.min_y() - area.height()),
        };
    }
    (inside(moved, screen) == moved).then_some(moved)
}

pub fn laid_out(wanted: impl Iterator<Item = Area>, screen: Size2D) -> Vec<Area> {
    let mut placed: Vec<Area> = Vec::new();
    for area in wanted {
        let kept = inside(area, screen);
        let free = !placed.iter().any(|other| other.intersects(&kept));
        let place = match free {
            true => kept,
            false => settled(kept, &placed, screen).unwrap_or(kept),
        };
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
    fn a_widget_dropped_near_another_lines_up_with_it_one_gap_away() {
        let calendar = small(16.0, 16.0);
        let dropped = settled(small(190.0, 25.0), &[calendar], SCREEN);
        assert_eq!(origin(dropped), Some((196.0, 16.0)));
        let below = settled(small(9.0, 203.0), &[calendar], SCREEN);
        assert_eq!(origin(below), Some((16.0, 196.0)));
    }

    #[test]
    fn a_widget_dropped_far_from_the_others_stays_where_it_was_dropped() {
        let dropped = settled(small(603.0, 311.0), &[small(16.0, 16.0)], SCREEN);
        assert_eq!(origin(dropped), Some((603.0, 311.0)));
    }

    #[test]
    fn a_widget_dropped_on_another_goes_to_the_nearest_free_place() {
        let calendar = small(16.0, 16.0);
        let dropped = settled(small(120.0, 20.0), &[calendar], SCREEN);
        assert_eq!(origin(dropped), Some((196.0, 16.0)));
    }

    #[test]
    fn a_free_place_leaves_the_gap_to_every_neighbor() {
        let others = [small(16.0, 16.0), small(196.0, 16.0), small(210.0, 366.0)];
        let medium = at((196.0, 16.0), Size2D::new(344.0, 164.0));
        let added = settled(medium, &others, SCREEN);
        assert_eq!(origin(added), Some((376.0, 16.0)));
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
    fn an_arrow_key_moves_a_widget_one_gap_and_past_a_neighbor() {
        let moved =
            |x, others: &[Area], toward| origin(nudged(small(x, 16.0), others, toward, SCREEN));
        let calendar = [small(196.0, 16.0)];
        assert_eq!(moved(400.0, &calendar, (-1.0, 0.0)), Some((384.0, 16.0)));
        assert_eq!(moved(376.0, &calendar, (-1.0, 0.0)), Some((16.0, 16.0)));
        assert_eq!(moved(16.0, &calendar, (1.0, 0.0)), Some((376.0, 16.0)));
        assert_eq!(moved(196.0, &[small(16.0, 16.0)], (-1.0, 0.0)), None);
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
        assert_eq!(placed[1], small(636.0, 16.0));
        assert_eq!(placed[2], small(456.0, 16.0));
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
