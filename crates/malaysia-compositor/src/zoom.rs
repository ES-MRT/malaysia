use std::time::Duration;

use malaysia_config::Accessibility;
use smithay::backend::input::{Axis, AxisRelativeDirection, InputBackend, PointerAxisEvent};
use smithay::input::keyboard::ModifiersState;
use smithay::utils::{Buffer, Logical, Point, Rectangle, Size};

use crate::displays::output_geometry;
use crate::input::{NOTCH, scrolled};
use crate::spring::Spring;
use crate::state::State;

const STEP: f64 = malaysia_design::ZOOM_STEP as f64;
const FIRST: f64 = malaysia_design::ZOOM_FIRST as f64;
const OMEGA: f64 = malaysia_design::ZOOM_OMEGA as f64;
const DAMPING: f64 = malaysia_design::ZOOM_DAMPING as f64;

pub struct Zoom {
    scrolls: bool,
    minimum: f64,
    maximum: f64,
    target: f64,
    last: f64,
    growth: Spring,
}

#[derive(Clone, Copy, Debug)]
pub struct Zoomed {
    factor: f64,
    across: f64,
    down: f64,
}

impl Zoomed {
    pub fn view(self, picture: Size<f64, Buffer>) -> Rectangle<f64, Buffer> {
        let size = picture.downscale(self.factor);
        let corner = (
            (picture.w - size.w) * self.across,
            (picture.h - size.h) * self.down,
        );
        Rectangle::new(corner.into(), size)
    }
}

impl Zoom {
    pub fn new(settings: &Accessibility) -> Zoom {
        let mut zoom = Zoom {
            scrolls: false,
            minimum: 1.0,
            maximum: 1.0,
            target: 1.0,
            last: FIRST,
            growth: Spring::resting(1.0),
        };
        zoom.follow(settings, Duration::ZERO);
        zoom
    }

    pub fn follow(&mut self, settings: &Accessibility, now: Duration) {
        self.scrolls = settings.zoom_scroll;
        self.minimum = f64::from(settings.zoom_minimum);
        self.maximum = f64::from(settings.zoom_maximum).max(self.minimum);
        self.go_to(self.target, now);
    }

    fn go_to(&mut self, factor: f64, now: Duration) {
        let target = factor.clamp(self.minimum, self.maximum);
        if target != self.target {
            self.growth.retarget(OMEGA, DAMPING, self.target, now);
            self.target = target;
        }
    }

    fn step(&mut self, steps: f64, now: Duration) {
        self.go_to(self.target * STEP.powf(steps), now);
    }

    fn toggle(&mut self, now: Duration) {
        if self.target > self.minimum {
            self.last = self.target;
            self.go_to(self.minimum, now);
        } else {
            self.go_to(self.last, now);
        }
    }

    pub fn on(
        &self,
        pointer: Point<f64, Logical>,
        area: Rectangle<f64, Logical>,
    ) -> Option<Zoomed> {
        let along = |at: f64, length: f64| (at / length).clamp(0.0, 1.0);
        let inside = pointer - area.loc;
        (self.growth.value > 1.0).then(|| Zoomed {
            factor: self.growth.value,
            across: along(inside.x, area.size.w),
            down: along(inside.y, area.size.h),
        })
    }
}

impl State {
    pub fn toggle_zoom(&mut self) {
        self.zoom.toggle(self.start_time.elapsed());
        self.needs_redraw = true;
    }

    pub fn zoom_by(&mut self, steps: f64) {
        self.zoom.step(steps, self.start_time.elapsed());
        self.needs_redraw = true;
    }

    pub fn zoom_steps<I: InputBackend>(&self, event: &impl PointerAxisEvent<I>) -> Option<f64> {
        let held = self.seat.get_keyboard()?.modifier_state();
        let up = match event.relative_direction(Axis::Vertical) {
            AxisRelativeDirection::Inverted => scrolled(event, Axis::Vertical),
            AxisRelativeDirection::Identical => -scrolled(event, Axis::Vertical),
        };
        (self.zoom.scrolls && control_alone(&held) && up != 0.0).then_some(up / NOTCH)
    }

    pub fn advance_zoom(&mut self, now: Duration) {
        let width = f64::from(output_geometry(&self.output).size.w);
        let zoom = &mut self.zoom;
        let moving = zoom.growth.advance(OMEGA, DAMPING, zoom.target, now, width);
        self.needs_redraw |= moving == Some(true);
    }
}

fn control_alone(held: &ModifiersState) -> bool {
    held.ctrl && !held.alt && !held.shift && !held.logo
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Duration = Duration::ZERO;

    fn zoom(minimum: f32, maximum: f32) -> Zoom {
        Zoom::new(&Accessibility {
            zoom_minimum: minimum,
            zoom_maximum: maximum,
            ..Accessibility::default()
        })
    }

    #[test]
    fn steps_stop_at_the_maximum_and_come_back_to_exactly_the_minimum() {
        let mut zoom = zoom(1.0, 5.0);
        zoom.step(100.0, NOW);
        assert_eq!(zoom.target, 5.0);
        zoom.step(-0.3, NOW);
        assert!(zoom.target < 5.0);
        zoom.step(-100.0, NOW);
        assert_eq!(zoom.target, 1.0);
    }

    #[test]
    fn a_new_range_pulls_the_zoom_inside_and_a_maximum_under_the_minimum_yields_to_it() {
        let mut wide = zoom(1.0, 20.0);
        wide.step(100.0, NOW);
        let narrow = Accessibility {
            zoom_maximum: 3.0,
            ..Accessibility::default()
        };
        wide.follow(&narrow, NOW);
        assert_eq!(wide.target, 3.0);
        assert_eq!(zoom(4.0, 2.0).target, 4.0);
    }

    #[test]
    fn the_toggle_goes_back_to_the_last_zoom() {
        let mut zoom = zoom(1.0, 10.0);
        zoom.toggle(NOW);
        assert_eq!(zoom.target, FIRST);
        zoom.step(2.0, NOW);
        let chosen = zoom.target;
        zoom.toggle(NOW);
        assert_eq!(zoom.target, 1.0);
        zoom.toggle(NOW);
        assert_eq!(zoom.target, chosen);
    }

    #[test]
    fn the_view_stays_on_the_picture_and_shows_the_pointer_where_it_is() {
        let picture = Size::from((1000.0, 500.0));
        let area = Rectangle::new((100.0, 0.0).into(), (1000.0, 500.0).into());
        let mut zoom = zoom(1.0, 10.0);
        assert!(zoom.on((0.0, 0.0).into(), area).is_none());
        zoom.growth = Spring::resting(4.0);
        let view = |x: f64, y: f64| zoom.on((x, y).into(), area).unwrap().view(picture);
        assert_eq!(view(-50.0, 0.0).loc, (0.0, 0.0).into());
        assert_eq!(view(5000.0, 500.0).loc, (750.0, 375.0).into());
        let seen = view(500.0, 100.0);
        assert_eq!((400.0 - seen.loc.x) * 4.0, 400.0);
        assert_eq!((100.0 - seen.loc.y) * 4.0, 100.0);
    }
}
