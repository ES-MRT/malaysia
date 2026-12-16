use smithay::backend::input::InputTime;
use smithay::input::pointer::{PointerHandle, RelativeMotionEvent};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, Rectangle, Size};
use smithay::wayland::pointer_constraints::{
    PointerConstraint, PointerConstraintsHandler, with_pointer_constraint,
};
use smithay::wayland::seat::WaylandFocus;

use crate::state::State;

enum Held {
    Free,
    Locked,
    Confined,
}

impl State {
    pub fn move_pointer_by(
        &mut self,
        delta: Point<f64, Logical>,
        delta_unaccel: Point<f64, Logical>,
        time: InputTime,
    ) {
        let pointer = self.seat.get_pointer().unwrap();
        let location = pointer.current_location();
        let under = self.surface_under(location);
        let held = under.as_ref().map_or(Held::Free, |(surface, origin)| {
            held(surface, &pointer, location - *origin)
        });
        pointer.relative_motion(
            self,
            under.clone(),
            &RelativeMotionEvent {
                delta,
                delta_unaccel,
                time,
            },
        );
        if let Held::Locked = held {
            return pointer.frame(self);
        }
        let geometry = self.output_geometry().unwrap();
        let inside = Rectangle::new(geometry.loc, geometry.size - Size::from((1, 1))).to_f64();
        let mut target = (location + delta).constrain(inside);
        if let (Held::Confined, Some((surface, origin))) = (&held, &under) {
            let allowed = |point: Point<f64, Logical>| {
                with_pointer_constraint(surface, &pointer, |constraint| {
                    constraint.is_none_or(|constraint| covers(&constraint, point - *origin))
                })
            };
            if !allowed(Point::from((target.x, location.y))) {
                target.x = location.x;
            }
            if !allowed(Point::from((location.x, target.y))) {
                target.y = location.y;
            }
            if self.surface_under(target).map(|(under, _)| under).as_ref() != Some(surface) {
                return pointer.frame(self);
            }
        }
        self.move_pointer(target, time);
        if let Some((surface, origin)) = self.surface_under(target) {
            activate(&surface, &pointer, target - origin);
        }
    }
}

fn held(surface: &WlSurface, pointer: &PointerHandle<State>, inside: Point<f64, Logical>) -> Held {
    with_pointer_constraint(surface, pointer, |constraint| match constraint {
        Some(constraint) if constraint.is_active() && covers(&constraint, inside) => {
            match &*constraint {
                PointerConstraint::Locked(_) => Held::Locked,
                PointerConstraint::Confined(_) => Held::Confined,
            }
        }
        _ => Held::Free,
    })
}

fn activate(surface: &WlSurface, pointer: &PointerHandle<State>, inside: Point<f64, Logical>) {
    with_pointer_constraint(surface, pointer, |constraint| {
        if let Some(constraint) = constraint
            && !constraint.is_active()
            && covers(&constraint, inside)
        {
            constraint.activate();
        }
    });
}

fn covers(constraint: &PointerConstraint, inside: Point<f64, Logical>) -> bool {
    constraint
        .region()
        .is_none_or(|region| region.contains(inside.to_i32_round()))
}

impl PointerConstraintsHandler for State {
    fn new_constraint(&mut self, surface: &WlSurface, pointer: &PointerHandle<Self>) {
        if pointer
            .current_focus()
            .is_some_and(|focus| focus.wl_surface().as_deref() == Some(surface))
        {
            with_pointer_constraint(surface, pointer, |constraint| {
                if let Some(constraint) = constraint {
                    constraint.activate();
                }
            });
        }
    }
}
