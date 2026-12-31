use std::iter::successors;

use smithay::backend::input::InputTime;
use smithay::input::pointer::{PointerHandle, RelativeMotionEvent};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point};
use smithay::wayland::compositor::get_parent;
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
            self.held(surface, &pointer, location - *origin)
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
        let mut target = self.pointer_target(location, location + delta);
        if let (Held::Confined, Some((surface, origin))) = (&held, &under) {
            let allowed = |point: Point<f64, Logical>| {
                self.surface_under(point)
                    .is_some_and(|(under, _)| under == *surface)
                    && with_pointer_constraint(surface, &pointer, |constraint| {
                        constraint.is_none_or(|constraint| covers(&constraint, point - *origin))
                    })
            };
            if !allowed(Point::from((target.x, location.y))) {
                target.x = location.x;
            }
            if !allowed(Point::from((location.x, target.y))) {
                target.y = location.y;
            }
            if !allowed(target) {
                return pointer.frame(self);
            }
        }
        if let Some((surface, origin)) = self.move_pointer(target, time) {
            self.activate_constraint(&surface, &pointer, target - origin);
        }
    }

    fn held(
        &self,
        surface: &WlSurface,
        pointer: &PointerHandle<State>,
        inside: Point<f64, Logical>,
    ) -> Held {
        let held = with_pointer_constraint(surface, pointer, |constraint| match constraint {
            Some(constraint) if constraint.is_active() && covers(&constraint, inside) => {
                match &*constraint {
                    PointerConstraint::Locked(_) => Held::Locked,
                    PointerConstraint::Confined(_) => Held::Confined,
                }
            }
            _ => Held::Free,
        });
        if matches!(held, Held::Free) || self.has_keys(surface) {
            return held;
        }
        with_pointer_constraint(surface, pointer, |constraint| {
            if let Some(constraint) = constraint {
                constraint.deactivate();
            }
        });
        Held::Free
    }

    fn activate_constraint(
        &self,
        surface: &WlSurface,
        pointer: &PointerHandle<State>,
        inside: Point<f64, Logical>,
    ) {
        let waits = with_pointer_constraint(surface, pointer, |constraint| {
            constraint
                .is_some_and(|constraint| !constraint.is_active() && covers(&constraint, inside))
        });
        if waits && self.has_keys(surface) {
            with_pointer_constraint(surface, pointer, |constraint| {
                if let Some(constraint) = constraint {
                    constraint.activate();
                }
            });
        }
    }

    fn has_keys(&self, surface: &WlSurface) -> bool {
        let window = |surface: &WlSurface| {
            let tree = successors(Some(surface.clone()), get_parent).last();
            tree.map(|tree| self.root_surface(&tree))
        };
        let focused = self.seat.get_keyboard().unwrap().current_focus();
        focused.is_some_and(|focused| window(&focused) == window(surface))
    }
}

fn covers(constraint: &PointerConstraint, inside: Point<f64, Logical>) -> bool {
    constraint
        .region()
        .is_none_or(|region| region.contains(inside.to_i32_round()))
}

impl PointerConstraintsHandler for State {
    fn new_constraint(&mut self, surface: &WlSurface, pointer: &PointerHandle<Self>) {
        let location = pointer.current_location();
        if pointer
            .current_focus()
            .is_some_and(|focus| focus.wl_surface().as_deref() == Some(surface))
            && let Some((under, origin)) = self.surface_under(location)
            && under == *surface
        {
            self.activate_constraint(surface, pointer, location - origin);
        }
    }
}
