use std::cell::{Cell, RefCell};
use std::rc::Rc;

use config::TabButtons;
use ctappearance::traffic::ButtonLayout;
use ctdesign::TAB_BAR;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, Rectangle};

use super::piece;
use crate::effects::TabInk;
use crate::windows::frame::{BAR, Part, Window, lights_at};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Pointed {
    #[default]
    Away,
    Tab,
    Close,
    Pressed,
}

pub struct Tab {
    pub surface: WlSurface,
    pub pointed: Cell<Pointed>,
    pub ink: RefCell<TabInk>,
}

pub struct Tabs {
    pub below: bool,
    pub floating: bool,
    pub shown: usize,
    pub buttons: TabButtons,
    pub list: Vec<Rc<Tab>>,
}

pub fn tabs(window: &Window) -> Option<Rc<Tabs>> {
    piece(window).tabs.borrow().clone()
}

pub fn tab_bar_below(window: &Window) -> Option<bool> {
    let tabs = piece(window).tabs.borrow();
    tabs.as_ref().map(|tabs| tabs.below)
}

pub fn leads(window: &Window) -> bool {
    let piece = piece(window);
    piece.tabs.borrow().is_some() && !piece.concealed.get() && !piece.carried.get()
}

pub fn tab_of(window: &Window) -> Rc<Tab> {
    let tab = piece(window).tab.get_or_init(|| {
        Rc::new(Tab {
            surface: window.toplevel().unwrap().wl_surface().clone(),
            pointed: Cell::default(),
            ink: RefCell::default(),
        })
    });
    tab.clone()
}

const WIDEST: f64 = design::TILING_TAB_WIDTH as f64;

#[derive(Clone, Copy)]
pub struct Row {
    left: f64,
    width: f64,
    step: f64,
    count: usize,
}

impl Row {
    fn new((left, right): (f64, f64), count: usize, widest: f64) -> Row {
        let (room, parts) = ((right - left).max(0.0), count as f64);
        let gap = f64::from(TAB_BAR.gap).min(room / parts / 2.0);
        let step = ((room + gap) / parts).min(widest + gap);
        Row {
            left,
            width: step - gap,
            step,
            count,
        }
    }

    pub fn tab(&self, index: usize) -> (f64, f64) {
        (self.left + self.step * index as f64, self.width)
    }

    fn tab_at(&self, x: f64) -> Option<usize> {
        let index = self.nearest(x);
        let (left, width) = self.tab(index);
        (left..left + width).contains(&x).then_some(index)
    }

    pub fn nearest(&self, x: f64) -> usize {
        (((x - self.left) / self.step).floor().max(0.0) as usize).min(self.count - 1)
    }

    pub fn gap_at(&self, x: f64) -> usize {
        (((x - self.left) / self.step).round().max(0.0) as usize).min(self.count)
    }
}

impl Tabs {
    pub fn place_of(&self, window: &Window) -> Option<usize> {
        let surface = window.toplevel().unwrap().wl_surface();
        self.list.iter().position(|tab| tab.surface == *surface)
    }

    pub fn row(&self, width: f64, layout: &ButtonLayout) -> Row {
        let margin = f64::from(TAB_BAR.leading);
        let fixed = layout
            .span(width)
            .filter(|_| self.buttons == TabButtons::Fixed);
        let (left, right) = match fixed {
            Some((lights, _)) if layout.trailing => (margin, lights - margin),
            Some((_, lights)) => (lights + margin, width - margin),
            None => (margin, width - margin),
        };
        let (grip, widest) = match (self.buttons, self.floating) {
            (TabButtons::ActiveTab, _) => (0.0, f64::INFINITY),
            (TabButtons::Fixed, true) => (f64::from(design::TILING_TAB_GRIP), WIDEST),
            (TabButtons::Fixed, false) => (0.0, WIDEST),
        };
        Row::new((left, right - grip), self.list.len(), widest)
    }

    pub fn lights_in(&self, width: f64, layout: &ButtonLayout) -> Option<(f64, f64)> {
        match self.buttons {
            TabButtons::Fixed => Some((0.0, width)),
            TabButtons::ActiveTab => {
                let (left, tab) = self.row(width, layout).tab(self.shown);
                let (from, to) = layout.span(tab)?;
                (from > 0.0 && to < tab).then_some((left, tab))
            }
        }
    }

    pub fn close_at(&self, index: usize, width: f64, layout: &ButtonLayout) -> Option<f64> {
        let (left, tab) = self.row(width, layout).tab(index);
        let inset = f64::from(TAB_BAR.close_inset);
        let has_lights = index == self.shown
            && self.buttons == TabButtons::ActiveTab
            && self.lights_in(width, layout).is_some();
        let fits = tab >= f64::from(TAB_BAR.close) + 2.0 * inset;
        (fits && !has_lights).then_some(left + inset)
    }

    pub fn part(&self, at: Point<f64, Logical>, width: f64, layout: &ButtonLayout) -> Part {
        let lights = self.lights_in(width, layout).and_then(|(left, width)| {
            let inside = Point::from((at.x - left, at.y));
            lights_at(inside, width, layout)
        });
        if let Some(lights) = lights {
            return lights;
        }
        let Some(index) = self.row(width, layout).tab_at(at.x) else {
            return Part::Bar;
        };
        let side = f64::from(TAB_BAR.close);
        let closes = self.close_at(index, width, layout).is_some_and(|left| {
            let top = (f64::from(BAR) - side) / 2.0;
            Rectangle::new((left, top).into(), (side, side).into()).contains(at)
        });
        match closes {
            true => Part::CloseTab(index),
            false => Part::Tab(index),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_are_equal_and_stop_at_their_widest_or_fill_their_room_when_they_have_none() {
        for count in 1..=60 {
            for room in [(8.0, 300.0), (80.0, 1900.0), (10.0, 10.0)] {
                let row = Row::new(room, count, WIDEST);
                let (left, width) = row.tab(count - 1);
                assert!(width >= 0.0 && left + width <= room.1 + 0.001, "{count}");
                assert!(width <= WIDEST, "{count}");
                assert_eq!(row.tab(0).0, room.0);
                let (left, width) = Row::new(room, count, f64::INFINITY).tab(count - 1);
                assert!((left + width - room.1).abs() < 0.001, "{count}");
            }
        }
    }

    #[test]
    fn a_point_is_on_a_tab_between_two_or_past_the_last_one() {
        let row = Row::new((10.0, 318.0), 3, WIDEST);
        let (second, width) = row.tab(1);
        assert_eq!(row.tab_at(second), Some(1));
        assert_eq!(row.tab_at(second + width + 1.0), None);
        assert_eq!(row.tab_at(0.0), None);
        assert_eq!(row.nearest(0.0), 0);
        assert_eq!(row.nearest(900.0), 2);
        assert_eq!(row.gap_at(second - 1.0), 1);
        assert_eq!(row.gap_at(second + width), 2);
        assert_eq!(row.gap_at(900.0), 3);
    }
}
