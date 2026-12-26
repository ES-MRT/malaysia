pub type Area = [f32; 4];
pub type Point = (f32, f32);

const SIDES: [(f32, f32); 8] = [
    (-1.0, -1.0),
    (0.0, -1.0),
    (1.0, -1.0),
    (-1.0, 0.0),
    (1.0, 0.0),
    (-1.0, 1.0),
    (0.0, 1.0),
    (1.0, 1.0),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grab {
    Move,
    Side(f32, f32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Keys {
    pub shift: bool,
    pub option: bool,
    pub space: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    pub grab: Grab,
    pub start: Area,
    pub from: Point,
}

pub fn handles([x, y, width, height]: Area) -> [Point; 8] {
    SIDES.map(|(side_x, side_y)| {
        (
            x + width * (side_x + 1.0) / 2.0,
            y + height * (side_y + 1.0) / 2.0,
        )
    })
}

pub fn contains([x, y, width, height]: Area, at: Point) -> bool {
    (x..x + width).contains(&at.0) && (y..y + height).contains(&at.1)
}

pub fn grabbed(area: Option<Area>, at: Point, reach: f32) -> Drag {
    let new = Drag {
        grab: Grab::Side(1.0, 1.0),
        start: [at.0, at.1, 0.0, 0.0],
        from: at,
    };
    let Some(area) = area else {
        return new;
    };
    let near =
        |handle: &Point| (handle.0 - at.0).abs() <= reach && (handle.1 - at.1).abs() <= reach;
    let grab = match handles(area).iter().position(near) {
        Some(handle) => Grab::Side(SIDES[handle].0, SIDES[handle].1),
        None if contains(area, at) => Grab::Move,
        None => return new,
    };
    Drag {
        grab,
        start: area,
        from: at,
    }
}

pub fn dragged(drag: Drag, to: Point, keys: Keys, screen: Point) -> Area {
    let [x, y, width, height] = drag.start;
    let (by_x, by_y) = (to.0 - drag.from.0, to.1 - drag.from.1);
    let (side_x, side_y) = match drag.grab {
        Grab::Side(side_x, side_y) if !keys.space => (side_x, side_y),
        _ => {
            return [
                (x + by_x).clamp(0.0, (screen.0 - width).max(0.0)),
                (y + by_y).clamp(0.0, (screen.1 - height).max(0.0)),
                width,
                height,
            ];
        }
    };
    let (mut by_x, mut by_y) = (by_x * side_x.abs(), by_y * side_y.abs());
    if keys.shift && side_x != 0.0 && side_y != 0.0 {
        let shape = if width > 0.0 && height > 0.0 {
            width / height
        } else {
            1.0
        };
        let (grown_x, grown_y) = (width + by_x * side_x, height + by_y * side_y);
        match grown_x.abs() >= (grown_y * shape).abs() {
            true => by_y = (grown_x / shape - height) * side_y,
            false => by_x = (grown_y * shape - width) * side_x,
        }
    }
    let span = |start: f32, length: f32, side: f32, by: f32, limit: f32| {
        let moving = (start + length * (side + 1.0) / 2.0 + by).clamp(0.0, limit);
        let anchor = match (side == 0.0, keys.option) {
            (true, _) => return (start, length),
            (false, true) => 2.0 * (start + length / 2.0) - moving,
            (false, false) => start + length * (1.0 - side) / 2.0,
        };
        let anchor = anchor.clamp(0.0, limit);
        (moving.min(anchor), (moving - anchor).abs())
    };
    let (left, wide) = span(x, width, side_x, by_x, screen.0);
    let (top, tall) = span(y, height, side_y, by_y, screen.1);
    [left, top, wide, tall]
}

pub fn rounded([x, y, width, height]: Area) -> Area {
    let (right, bottom) = ((x + width).round(), (y + height).round());
    [x.round(), y.round(), right - x.round(), bottom - y.round()]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Point = (1000.0, 800.0);
    const AREA: Area = [100.0, 200.0, 300.0, 150.0];
    const NONE: Keys = Keys {
        shift: false,
        option: false,
        space: false,
    };

    fn drag_from(area: Option<Area>, from: Point, to: Point, keys: Keys) -> Area {
        dragged(grabbed(area, from, 6.0), to, keys, SCREEN)
    }

    #[test]
    fn a_drag_on_empty_screen_selects_the_area_between_both_points_in_any_direction() {
        let area = [10.0, 20.0, 30.0, 40.0];
        assert_eq!(drag_from(None, (10.0, 20.0), (40.0, 60.0), NONE), area);
        assert_eq!(drag_from(None, (40.0, 60.0), (10.0, 20.0), NONE), area);
        assert_eq!(
            drag_from(Some(AREA), (700.0, 20.0), (730.0, 60.0), NONE),
            [700.0, 20.0, 30.0, 40.0]
        );
    }

    #[test]
    fn a_drag_inside_moves_the_area_and_keeps_it_on_the_screen() {
        assert_eq!(
            drag_from(Some(AREA), (150.0, 250.0), (160.0, 240.0), NONE),
            [110.0, 190.0, 300.0, 150.0]
        );
        assert_eq!(
            drag_from(Some(AREA), (150.0, 250.0), (2000.0, -500.0), NONE),
            [700.0, 0.0, 300.0, 150.0]
        );
    }

    #[test]
    fn a_handle_moves_only_its_own_sides_and_a_side_handle_only_one_axis() {
        assert_eq!(
            drag_from(Some(AREA), (400.0, 350.0), (450.0, 400.0), NONE),
            [100.0, 200.0, 350.0, 200.0]
        );
        assert_eq!(
            drag_from(Some(AREA), (100.0, 275.0), (80.0, 500.0), NONE),
            [80.0, 200.0, 320.0, 150.0]
        );
        assert_eq!(
            drag_from(Some(AREA), (400.0, 350.0), (50.0, 100.0), NONE),
            [50.0, 100.0, 50.0, 100.0]
        );
    }

    #[test]
    fn option_grows_from_the_centre_and_shift_keeps_the_shape() {
        let option = Keys {
            option: true,
            ..NONE
        };
        assert_eq!(
            drag_from(Some(AREA), (400.0, 350.0), (410.0, 360.0), option),
            [90.0, 190.0, 320.0, 170.0]
        );
        let shift = Keys {
            shift: true,
            ..NONE
        };
        assert_eq!(
            drag_from(Some(AREA), (400.0, 350.0), (500.0, 351.0), shift),
            [100.0, 200.0, 400.0, 200.0]
        );
        assert_eq!(
            drag_from(None, (10.0, 10.0), (60.0, 30.0), shift),
            [10.0, 10.0, 50.0, 50.0]
        );
    }

    #[test]
    fn space_moves_the_area_while_a_handle_is_held() {
        let space = Keys {
            space: true,
            ..NONE
        };
        assert_eq!(
            drag_from(Some(AREA), (400.0, 350.0), (410.0, 360.0), space),
            [110.0, 210.0, 300.0, 150.0]
        );
    }

    #[test]
    fn a_handle_is_grabbed_within_its_reach_and_the_inside_moves() {
        assert_eq!(
            grabbed(Some(AREA), (404.0, 346.0), 6.0).grab,
            Grab::Side(1.0, 1.0)
        );
        assert_eq!(
            grabbed(Some(AREA), (250.0, 203.0), 6.0).grab,
            Grab::Side(0.0, -1.0)
        );
        assert_eq!(grabbed(Some(AREA), (250.0, 275.0), 6.0).grab, Grab::Move);
        assert_eq!(
            grabbed(Some(AREA), (600.0, 600.0), 6.0).start,
            [600.0, 600.0, 0.0, 0.0]
        );
    }

    #[test]
    fn an_area_rounds_to_whole_points_without_gaps() {
        assert_eq!(rounded([10.4, 20.6, 30.3, 40.2]), [10.0, 21.0, 31.0, 40.0]);
    }
}
