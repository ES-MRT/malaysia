use bk::gesture::Point;
use freya_core::prelude::*;

#[derive(Clone, Debug, PartialEq)]
enum Grab<T> {
    Free,
    Held(Point, T),
    Cancelled(Point),
}

impl<T: Clone> Grab<T> {
    fn held(&self) -> Option<T> {
        match self {
            Grab::Held(_, piece) => Some(piece.clone()),
            _ => None,
        }
    }

    fn moved(&self, start: Point, take: impl FnOnce(Option<T>) -> Option<T>) -> Option<Grab<T>> {
        let held = match self {
            Grab::Cancelled(from) if *from == start => return None,
            Grab::Held(from, piece) if *from == start => Some(piece.clone()),
            _ => None,
        };
        take(held).map(|piece| Grab::Held(start, piece))
    }

    fn cancelled(&self) -> Option<Grab<T>> {
        match self {
            Grab::Held(start, _) => Some(Grab::Cancelled(*start)),
            _ => None,
        }
    }
}

pub(crate) struct Hand<T: 'static>(State<Grab<T>>);

impl<T: 'static> Clone for Hand<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Hand<T> {}

impl<T: 'static> PartialEq for Hand<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

pub(crate) fn use_hand<T: 'static>() -> Hand<T> {
    Hand(use_state(|| Grab::Free))
}

impl<T: Clone + 'static> Hand<T> {
    pub(crate) fn global() -> Self {
        Hand(State::create_global(Grab::Free))
    }

    pub(crate) fn held(self) -> Option<T> {
        self.0.read().held()
    }

    pub(crate) fn hold(
        mut self,
        start: Point,
        take: impl FnOnce(Option<T>) -> Option<T>,
    ) -> Option<T> {
        let grab = self.0.peek().clone().moved(start, take)?;
        self.0.set(grab.clone());
        grab.held()
    }

    pub(crate) fn cancel(mut self) -> Option<T> {
        let grab = self.0.peek().clone();
        self.0.set(grab.cancelled()?);
        grab.held()
    }

    pub(crate) fn empty(mut self) -> Option<T> {
        let grab = self.0.peek().clone();
        self.0.set(Grab::Free);
        grab.held()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRESS: Point = (4.0, 9.0);

    #[test]
    fn a_cancelled_drag_drops_nothing_and_holds_nothing_until_another_begins() {
        let held = Grab::Free.moved(PRESS, |_| Some("clock")).unwrap();
        let cancelled = held.cancelled().unwrap();
        assert_eq!(cancelled.held(), None);
        assert_eq!(cancelled.moved(PRESS, |_| Some("clock")), None);
        let next = cancelled.moved((60.0, 9.0), |_| Some("photos")).unwrap();
        assert_eq!(next.held(), Some("photos"));
    }

    #[test]
    fn a_drag_whose_end_never_came_leaves_its_piece_to_no_other_drag() {
        let lost = Grab::Held(PRESS, "clock");
        assert_eq!(lost.moved(PRESS, |held| held), Some(lost.clone()));
        let next = lost.moved((60.0, 9.0), |held| held.or(Some("photos")));
        assert_eq!(next.unwrap().held(), Some("photos"));
    }

    #[test]
    fn a_press_on_nothing_holds_nothing() {
        assert_eq!(Grab::<&str>::Free.moved(PRESS, |held| held), None);
    }
}
