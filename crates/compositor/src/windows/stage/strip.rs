use std::f64::consts::PI;

use design::{
    STAGE_CARD, STAGE_CARD_GAP, STAGE_CARD_RADIUS, STAGE_DEPTH_STEP, STAGE_DISTANCE, STAGE_EDGE,
    STAGE_GAP, STAGE_ICON, STAGE_ICON_GAP, STAGE_ICON_OVERHANG, STAGE_LARGEST, STAGE_ROWS,
    STAGE_TURN,
};
use smithay::utils::{Logical, Point, Rectangle, Size};

use crate::effects::turned;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub centre: Point<f64, Logical>,
    pub size: Size<f64, Logical>,
    pub turn: f64,
    pub radius: f64,
    pub waiting: f64,
}

fn between(from: f64, to: f64, share: f64) -> f64 {
    from + (to - from) * share
}

impl Place {
    pub fn on_stage(frame: Rectangle<i32, Logical>) -> Place {
        let frame = frame.to_f64();
        Place {
            centre: frame.loc + frame.size.downscale(2.0).to_point(),
            size: frame.size,
            turn: 0.0,
            radius: f64::from(ctdesign::CORNER_WINDOW.radius),
            waiting: 0.0,
        }
    }

    pub fn towards(self, other: Place, share: f64) -> Place {
        let mixed = |of: fn(&Place) -> f64| between(of(&self), of(&other), share);
        Place {
            centre: (mixed(|at| at.centre.x), mixed(|at| at.centre.y)).into(),
            size: (mixed(|at| at.size.w), mixed(|at| at.size.h)).into(),
            turn: mixed(|at| at.turn),
            radius: mixed(|at| at.radius),
            waiting: mixed(|at| at.waiting),
        }
    }

    pub fn grown(self, factor: f64) -> Place {
        Place {
            size: self.size.upscale(factor),
            ..self
        }
    }

    pub fn bounds(&self) -> Rectangle<f64, Logical> {
        let half = self.size.downscale(2.0);
        let (left, left_near) = turned(-half.w, self.turn, STAGE_DISTANCE);
        let (right, right_near) = turned(half.w, self.turn, STAGE_DISTANCE);
        let tall = half.h * left_near.max(right_near);
        Rectangle::from_extremities(
            self.centre + Point::from((left, -tall)),
            self.centre + Point::from((right, tall)),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    pub work: Rectangle<f64, Logical>,
    pub at_right: bool,
}

impl Strip {
    pub fn rows(&self) -> usize {
        let [fewest, most] = STAGE_ROWS;
        let free = self.work.size.h - 2.0 * STAGE_EDGE + STAGE_CARD_GAP;
        let fit = (free / (STAGE_CARD[1] + STAGE_CARD_GAP)).floor();
        fit.clamp(fewest, most) as usize
    }

    pub fn room() -> f64 {
        STAGE_EDGE + STAGE_CARD[0] + STAGE_GAP
    }

    pub fn zone(&self) -> Rectangle<f64, Logical> {
        let size = Size::from((Strip::room(), self.work.size.h));
        let x = match self.at_right {
            true => self.work.loc.x + self.work.size.w - size.w,
            false => self.work.loc.x,
        };
        Rectangle::new((x, self.work.loc.y).into(), size)
    }

    pub fn beyond(&self, at: Point<f64, Logical>) -> bool {
        self.at_edge(at, 0.0)
    }

    pub fn at_edge(&self, at: Point<f64, Logical>, reach: f64) -> bool {
        match self.at_right {
            true => at.x >= self.work.loc.x + self.work.size.w - reach,
            false => at.x < self.work.loc.x + reach,
        }
    }

    pub fn beside(&self) -> Rectangle<i32, Logical> {
        let mut free = self.work.to_i32_round::<i32>();
        let room = Strip::room().round() as i32;
        free.size.w -= room;
        if !self.at_right {
            free.loc.x += room;
        }
        free
    }

    pub fn height_of(&self, slot: usize, shown: usize) -> f64 {
        (slot as f64 - (shown.max(1) - 1) as f64 / 2.0) * (STAGE_CARD[1] + STAGE_CARD_GAP)
    }

    pub fn hidden_by(&self, shown: f64) -> f64 {
        let away = (1.0 - shown) * (Strip::room() + STAGE_EDGE);
        match self.at_right {
            true => away,
            false => -away,
        }
    }

    pub fn place(&self, window: Size<i32, Logical>, height: f64, depth: usize) -> Place {
        let window = window.to_f64();
        let fit = (STAGE_CARD[0] / window.w.max(1.0)).min(STAGE_CARD[1] / window.h.max(1.0));
        let [step, smaller] = STAGE_DEPTH_STEP;
        let size = window.upscale(fit.min(STAGE_LARGEST) * smaller.powi(depth as i32));
        let inward = match self.at_right {
            true => -1.0,
            false => 1.0,
        };
        let turn = inward * STAGE_TURN * PI / 180.0;
        let (near, _) = turned(-inward * size.w / 2.0, turn, STAGE_DISTANCE);
        let edge = match self.at_right {
            true => self.work.loc.x + self.work.size.w - STAGE_EDGE,
            false => self.work.loc.x + STAGE_EDGE,
        };
        Place {
            centre: Point::from((
                edge - near + inward * step * depth as f64,
                self.work.loc.y + self.work.size.h / 2.0 + height,
            )),
            size,
            turn,
            radius: STAGE_CARD_RADIUS,
            waiting: 1.0,
        }
    }

    pub fn icon(&self, card: Rectangle<f64, Logical>, index: usize) -> Rectangle<f64, Logical> {
        let [beyond, below] = STAGE_ICON_OVERHANG;
        let along = index as f64 * STAGE_ICON_GAP - beyond;
        let x = match self.at_right {
            true => card.loc.x + card.size.w - STAGE_ICON - along,
            false => card.loc.x + along,
        };
        let y = card.loc.y + card.size.h - STAGE_ICON + below;
        Rectangle::new((x, y).into(), (STAGE_ICON, STAGE_ICON).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(at_right: bool) -> Strip {
        Strip {
            work: Rectangle::new((0.0, 30.0).into(), (1440.0, 790.0).into()),
            at_right,
        }
    }

    #[test]
    fn a_taller_display_holds_more_rows_and_never_more_than_the_most() {
        let tall = |height: f64| {
            let work = Rectangle::new((0.0, 0.0).into(), (1440.0, height).into());
            Strip {
                work,
                at_right: false,
            }
            .rows()
        };
        assert_eq!([tall(300.0), tall(790.0), tall(4000.0)], [3, 5, 6]);
    }

    #[test]
    fn a_card_touches_the_edge_of_its_side_and_turns_its_near_side_to_it() {
        let size = Size::from((1200, 800));
        let left = strip(false).place(size, 0.0, 0);
        let right = strip(true).place(size, 0.0, 0);
        assert!((left.bounds().loc.x - STAGE_EDGE).abs() < 1e-9);
        let far = right.bounds().loc.x + right.bounds().size.w;
        assert!((far - (1440.0 - STAGE_EDGE)).abs() < 1e-9);
        assert_eq!(left.turn, -right.turn);
        assert!(left.bounds().size.w < STAGE_CARD[0] && left.size.h <= STAGE_CARD[1]);
    }

    #[test]
    fn the_rows_are_centred_and_the_space_beside_the_strip_is_what_is_left() {
        let strip = strip(false);
        assert_eq!(strip.height_of(1, 3), 0.0);
        assert_eq!(strip.height_of(0, 2), -strip.height_of(1, 2));
        let beside = strip.beside();
        assert_eq!(f64::from(beside.loc.x), Strip::room());
        assert_eq!(f64::from(beside.size.w), 1440.0 - Strip::room());
    }

    #[test]
    fn half_way_between_the_stage_and_the_strip_a_window_has_half_its_turn() {
        let stage = Place::on_stage(Rectangle::new((400, 100).into(), (900, 600).into()));
        let waiting = strip(false).place((900, 600).into(), 0.0, 0);
        let half = stage.towards(waiting, 0.5);
        assert_eq!(half.turn, waiting.turn / 2.0);
        assert_eq!(stage.towards(waiting, 1.0), waiting);
    }
}
