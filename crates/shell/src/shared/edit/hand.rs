use bk::gesture::Point;

#[derive(Clone, Default, PartialEq)]
pub(crate) enum Hand<T> {
    #[default]
    Empty,
    Held(Point, T),
    Cancelled(Point),
}

impl<T: Clone> Hand<T> {
    pub(crate) fn held(&self) -> Option<T> {
        match self {
            Hand::Held(_, piece) => Some(piece.clone()),
            _ => None,
        }
    }

    pub(crate) fn hold(
        &mut self,
        start: Point,
        take: impl FnOnce(Option<T>) -> Option<T>,
    ) -> Option<T> {
        let held = match self {
            Hand::Cancelled(from) if *from == start => return None,
            Hand::Held(from, piece) if *from == start => Some(piece.clone()),
            _ => None,
        };
        *self = Hand::Held(start, take(held)?);
        self.held()
    }

    pub(crate) fn cancel(&mut self) -> Option<T> {
        let held = self.held();
        if let Hand::Held(start, _) = self {
            *self = Hand::Cancelled(*start);
        }
        held
    }

    pub(crate) fn empty(&mut self) -> Option<T> {
        std::mem::take(self).held()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRESS: Point = (4.0, 9.0);

    #[test]
    fn a_cancelled_drag_drops_nothing_and_holds_nothing_until_another_begins() {
        let mut hand = Hand::Empty;
        hand.hold(PRESS, |_| Some("clock"));
        assert_eq!(hand.cancel(), Some("clock"));
        assert_eq!(hand.held(), None);
        assert_eq!(hand.hold(PRESS, |_| Some("clock")), None);
        assert_eq!(hand.hold((60.0, 9.0), |_| Some("photos")), Some("photos"));
    }

    #[test]
    fn a_drag_whose_end_never_came_leaves_its_piece_to_no_other_drag() {
        let mut lost = Hand::Held(PRESS, "clock");
        assert_eq!(lost.hold(PRESS, |held| held), Some("clock"));
        let next = lost.hold((60.0, 9.0), |held| held.or(Some("photos")));
        assert_eq!(next, Some("photos"));
    }

    #[test]
    fn a_press_on_nothing_holds_nothing() {
        assert_eq!(Hand::<&str>::Empty.hold(PRESS, |held| held), None);
    }
}
