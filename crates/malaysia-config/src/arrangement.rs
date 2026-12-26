pub type Place = (i32, i32);

const SHARED_EDGE: i32 = 4;

pub fn overlaps((at, size): (Place, Place), (other, other_size): (Place, Place)) -> bool {
    at.0 < other.0 + other_size.0
        && other.0 < at.0 + size.0
        && at.1 < other.1 + other_size.1
        && other.1 < at.1 + size.1
}

fn touches((at, size): (Place, Place), other: (Place, Place)) -> bool {
    !overlaps((at, size), other)
        && (overlaps(((at.0 - 1, at.1), (size.0 + 2, size.1)), other)
            || overlaps(((at.0, at.1 - 1), (size.0, size.1 + 2)), other))
}

pub fn snapped(
    dropped: Place,
    size: Place,
    others: &[(Place, Place)],
    reach: i32,
) -> Option<Place> {
    let aligned = |free: i32, start: i32, length: i32, own: i32| {
        [start, start + length - own, start + (length - own) / 2]
            .into_iter()
            .filter(|edge| (edge - free).abs() <= reach)
            .min_by_key(|edge| (edge - free).abs())
            .unwrap_or(free)
    };
    let along = |free: i32, start: i32, length: i32, own: i32| {
        let shared = (length.min(own) / SHARED_EDGE).max(1);
        free.clamp(start - own + shared, start + length - shared)
    };
    let beside = |(at, other): (Place, Place)| {
        let (x, y) = (
            aligned(
                along(dropped.0, at.0, other.0, size.0),
                at.0,
                other.0,
                size.0,
            ),
            aligned(
                along(dropped.1, at.1, other.1, size.1),
                at.1,
                other.1,
                size.1,
            ),
        );
        [
            (at.0 + other.0, y),
            (at.0 - size.0, y),
            (x, at.1 + other.1),
            (x, at.1 - size.1),
        ]
    };
    others
        .iter()
        .flat_map(|other| beside(*other))
        .filter(|place| !others.iter().any(|other| overlaps((*place, size), *other)))
        .min_by_key(|place| distance(*place, dropped))
}

fn distance(a: Place, b: Place) -> i64 {
    let (dx, dy) = (i64::from(a.0 - b.0), i64::from(a.1 - b.1));
    dx * dx + dy * dy
}

pub fn joined(screens: &[(Place, Place)]) -> Vec<Place> {
    let mut places: Vec<Place> = screens.iter().map(|(at, _)| *at).collect();
    let mut loose: Vec<usize> = (1..screens.len()).collect();
    let mut settled: Vec<(Place, Place)> = screens.first().copied().into_iter().collect();
    while !loose.is_empty() {
        let fits = |index: &usize| {
            let screen = screens[*index];
            settled.iter().any(|other| touches(screen, *other))
                && !settled.iter().any(|other| overlaps(screen, *other))
        };
        let (position, place) = match loose.iter().position(fits) {
            Some(position) => (position, places[loose[position]]),
            None => {
                let nearest = loose
                    .iter()
                    .enumerate()
                    .filter_map(|(position, index)| {
                        let (at, size) = screens[*index];
                        Some((position, snapped(at, size, &settled, 0)?, at))
                    })
                    .min_by_key(|(_, place, at)| distance(*place, *at));
                let Some((position, place, _)) = nearest else {
                    break;
                };
                (position, place)
            }
        };
        let index = loose.remove(position);
        places[index] = place;
        settled.push((place, screens[index].1));
    }
    places
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANEL: Place = (1536, 960);
    const MONITOR: Place = (2560, 1440);
    const WIDE: Place = (1920, 1080);
    const TALL: Place = (1080, 1920);

    #[test]
    fn a_display_dropped_on_another_moves_to_the_nearest_edge_and_touches_it() {
        assert_eq!(
            snapped((1000, 100), MONITOR, &[((0, 0), PANEL)], 0),
            Some((1536, 100))
        );
        assert_eq!(
            snapped((100, 800), MONITOR, &[((0, 0), PANEL)], 0),
            Some((100, 960))
        );
    }

    #[test]
    fn a_display_dropped_far_away_comes_back_to_share_a_quarter_of_an_edge() {
        assert_eq!(
            snapped((9000, -5000), MONITOR, &[((0, 0), PANEL)], 0),
            Some((1536, -1200))
        );
    }

    #[test]
    fn a_display_dropped_near_an_aligned_edge_or_centre_lines_up_with_it() {
        let panel = &[((0, 0), PANEL)];
        assert_eq!(snapped((1600, 30), MONITOR, panel, 40), Some((1536, 0)));
        assert_eq!(
            snapped((1600, -450), MONITOR, panel, 40),
            Some((1536, -480))
        );
        assert_eq!(
            snapped((1600, -260), MONITOR, panel, 40),
            Some((1536, -240))
        );
        assert_eq!(snapped((-490, 1000), MONITOR, panel, 40), Some((-512, 960)));
        assert_eq!(snapped((1600, 200), MONITOR, panel, 40), Some((1536, 200)));
    }

    #[test]
    fn displays_that_touch_keep_their_places_in_any_order() {
        let screens = [
            ((0, 0), WIDE),
            ((3840, 0), WIDE),
            ((1920, 0), WIDE),
            ((-1080, -200), TALL),
        ];
        let places: Vec<Place> = screens.iter().map(|(at, _)| *at).collect();
        assert_eq!(joined(&screens), places);
    }

    #[test]
    fn displays_left_apart_or_on_top_of_each_other_are_joined_so_the_pointer_reaches_them_all() {
        let screens = [
            ((0, 0), WIDE),
            ((0, 0), WIDE),
            ((-3840, 0), TALL),
            ((-2000, 1080), WIDE),
        ];
        let places = joined(&screens);
        assert_eq!(places[0], (0, 0));
        let placed: Vec<_> = places
            .iter()
            .zip(screens)
            .map(|(at, (_, size))| (*at, size))
            .collect();
        for (index, screen) in placed.iter().enumerate() {
            let others = placed
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index);
            assert!(others.clone().all(|(_, other)| !overlaps(*screen, *other)));
            assert!(others.clone().any(|(_, other)| touches(*screen, *other)));
        }
    }
}
