use config::DomainsAxis;
use smithay::utils::{Coordinate, Point, Rectangle, Size};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Axis {
    #[default]
    Horizontal,
    Vertical,
}

impl From<DomainsAxis> for Axis {
    fn from(domains: DomainsAxis) -> Axis {
        match domains {
            DomainsAxis::Horizontal => Axis::Horizontal,
            DomainsAxis::Vertical => Axis::Vertical,
        }
    }
}

impl Axis {
    fn pair<N>(self, along: N, across: N) -> (N, N) {
        match self {
            Axis::Horizontal => (along, across),
            Axis::Vertical => (across, along),
        }
    }

    pub fn point<N: Coordinate, Kind>(self, along: N, across: N) -> Point<N, Kind> {
        self.pair(along, across).into()
    }

    pub fn size<N: Coordinate, Kind>(self, along: N, across: N) -> Size<N, Kind> {
        self.pair(along, across).into()
    }

    pub fn along<N: Coordinate, Kind>(self, point: Point<N, Kind>) -> N {
        self.pair(point.x, point.y).0
    }

    pub fn across<N: Coordinate, Kind>(self, point: Point<N, Kind>) -> N {
        self.pair(point.x, point.y).1
    }

    pub fn length<N: Coordinate, Kind>(self, size: Size<N, Kind>) -> N {
        self.pair(size.w, size.h).0
    }

    pub fn breadth<N: Coordinate, Kind>(self, size: Size<N, Kind>) -> N {
        self.pair(size.w, size.h).1
    }

    pub fn turned<N: Coordinate, Kind>(self, area: Rectangle<N, Kind>) -> Rectangle<N, Kind> {
        Rectangle::new(
            self.point(area.loc.x, area.loc.y),
            self.size(area.size.w, area.size.h),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smithay::utils::Logical;

    #[test]
    fn what_lies_along_one_axis_lies_across_the_other_and_turning_twice_changes_nothing() {
        let area = Rectangle::<i32, Logical>::new((3, 5).into(), (160, 90).into());
        for axis in [Axis::Horizontal, Axis::Vertical] {
            let (along, across) = (axis.along(area.loc), axis.across(area.loc));
            assert_eq!(axis.point(along, across), area.loc);
            let (length, breadth) = (axis.length(area.size), axis.breadth(area.size));
            assert_eq!(axis.size(length, breadth), area.size);
            assert_eq!(axis.turned(axis.turned(area)), area);
            assert_eq!(axis.turned(area).loc, Point::from((along, across)));
        }
        assert_eq!(Axis::Vertical.along(area.loc), 5);
        assert_eq!(Axis::Vertical.length(area.size), 90);
    }
}
