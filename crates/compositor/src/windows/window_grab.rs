use std::cell::Cell;
use std::time::Duration;

use smithay::input::pointer::{
    AxisFrame, ButtonEvent, Focus, GestureHoldBeginEvent, GestureHoldEndEvent,
    GesturePinchBeginEvent, GesturePinchEndEvent, GesturePinchUpdateEvent, GestureSwipeBeginEvent,
    GestureSwipeEndEvent, GestureSwipeUpdateEvent, GrabStartData, MotionEvent, PointerGrab,
    PointerInnerHandle, RelativeMotionEvent,
};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::{self, ResizeEdge};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, Rectangle, Serial, Size};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::{ToplevelSurface, XdgToplevelSurfaceData};

use ctdesign::DRAG;

use crate::state::State;
use crate::windows::frame::Window;
use crate::windows::sheet::relocate_with_sheets;
use crate::windows::tiling::{Tile, forget_size, forget_tile, leave_tile, size_limits};

#[derive(Clone, Copy)]
struct Resize {
    direction: Point<i32, Logical>,
    size: Size<i32, Logical>,
    last: Option<Serial>,
}

pub struct WindowGrab {
    pub start_data: GrabStartData<State>,
    pub window: Window,
    pub drag: Drag,
}

pub enum Drag {
    Move {
        initial: Rectangle<i32, Logical>,
        pinned_since: Option<Duration>,
        aimed: Option<(Tile, Rectangle<i32, Logical>)>,
    },
    Resize(Vec<Stretch>),
    Divider {
        initial_width: i32,
        width: i32,
    },
    MainEdge(f64),
    Tab {
        slid: bool,
    },
}

pub struct Stretch {
    window: Window,
    direction: Point<i32, Logical>,
    initial: Size<i32, Logical>,
    size: Size<i32, Logical>,
}

impl Stretch {
    fn new(window: &Window, direction: Point<i32, Logical>) -> Stretch {
        let size = window.client_geometry().size;
        window
            .user_data()
            .get_or_insert(|| Cell::new(None::<Resize>))
            .set(Some(Resize {
                direction,
                size,
                last: None,
            }));
        Stretch {
            window: window.clone(),
            direction,
            initial: size,
            size,
        }
    }

    fn allowed(&self, data: &State, delta: Point<i32, Logical>) -> Point<i32, Logical> {
        let (min, mut max) = size_limits(&self.window);
        if self.direction.y < 0
            && let Some(room) = room_above(data, &self.window)
        {
            max.h = if max.h == 0 { room } else { max.h.min(room) };
        }
        let along = |initial: i32, direction: i32, delta: i32, min: i32, max: i32| match direction {
            0 => delta,
            _ => direction * (resized_length(initial, direction, delta, min, max) - initial),
        };
        Point::from((
            along(self.initial.w, self.direction.x, delta.x, min.w, max.w),
            along(self.initial.h, self.direction.y, delta.y, min.h, max.h),
        ))
    }

    fn stretch(&mut self, delta: Point<i32, Logical>) -> bool {
        let size = Size::from((
            self.initial.w + self.direction.x * delta.x,
            self.initial.h + self.direction.y * delta.y,
        ));
        if size == self.size {
            return false;
        }
        self.size = size;
        let toplevel = self.window.toplevel().unwrap();
        toplevel.with_pending_state(|state| {
            state.states.set(xdg_toplevel::State::Resizing);
            state.states.unset(xdg_toplevel::State::Maximized);
            state.size = Some(size);
        });
        send_if_all_acked(toplevel);
        true
    }

    fn settle(&self) {
        let toplevel = self.window.toplevel().unwrap();
        toplevel.with_pending_state(|state| {
            state.states.unset(xdg_toplevel::State::Resizing);
        });
        let last = toplevel.send_pending_configure();
        let Some(cell) = self.window.user_data().get::<Cell<Option<Resize>>>() else {
            return;
        };
        cell.set(last.and_then(|last| {
            cell.get().map(|resize| Resize {
                last: Some(last),
                ..resize
            })
        }));
    }
}

impl Drag {
    pub fn moving(window: &Window, from: Point<i32, Logical>) -> Self {
        Self::Move {
            initial: Rectangle::new(from, window.geometry().size),
            pinned_since: None,
            aimed: None,
        }
    }

    fn pull(
        data: &mut State,
        window: &Window,
        slid: &mut bool,
        from: Point<f64, Logical>,
        at: Point<f64, Logical>,
    ) -> Option<Self> {
        let moved = at - from;
        *slid |= moved.x.hypot(moved.y) >= f64::from(DRAG.threshold);
        if !*slid || data.slide_tab(window, at) {
            return None;
        }
        let before = window.geometry().size;
        let initial = data.pull_tab(window, from, at)?;
        if initial.size != before {
            send_size(window, window.client_size(initial.size));
        }
        Some(Self::Move {
            initial,
            pinned_since: None,
            aimed: None,
        })
    }

    pub fn resize(window: &Window, edges: ResizeEdge) -> Option<Self> {
        let direction = match edges {
            ResizeEdge::Top => (0, -1),
            ResizeEdge::Bottom => (0, 1),
            ResizeEdge::Left => (-1, 0),
            ResizeEdge::Right => (1, 0),
            ResizeEdge::TopLeft => (-1, -1),
            ResizeEdge::TopRight => (1, -1),
            ResizeEdge::BottomLeft => (-1, 1),
            ResizeEdge::BottomRight => (1, 1),
            _ => return None,
        };
        Some(Self::resize_toward(window, direction.into()))
    }

    pub fn resize_toward(window: &Window, direction: Point<i32, Logical>) -> Self {
        Self::resize_together([(window, direction)])
    }

    pub fn resize_together<'a>(
        windows: impl IntoIterator<Item = (&'a Window, Point<i32, Logical>)>,
    ) -> Self {
        let stretched = windows
            .into_iter()
            .map(|(window, direction)| Stretch::new(window, direction));
        Self::Resize(stretched.collect())
    }
}

pub fn resizing(window: &Window) -> bool {
    window
        .user_data()
        .get::<Cell<Option<Resize>>>()
        .is_some_and(|resize| resize.get().is_some())
}

impl State {
    pub fn grab_window(&mut self, window: Window, drag: Drag, button: u32, serial: Serial) {
        let pointer = self.seat.get_pointer().unwrap();
        let grab = WindowGrab {
            start_data: GrabStartData {
                focus: None,
                button,
                location: pointer.current_location(),
            },
            window,
            drag,
        };
        pointer.set_grab(self, grab, serial, Focus::Clear);
    }

    pub fn anchor_resized(&mut self, window: &Window) {
        let Some(cell) = window.user_data().get::<Cell<Option<Resize>>>() else {
            return;
        };
        let Some(mut resize) = cell.get() else {
            return;
        };
        let size = window.client_geometry().size;
        if size != resize.size {
            let shift = Point::from((
                resize.direction.x.min(0) * (size.w - resize.size.w),
                resize.direction.y.min(0) * (size.h - resize.size.h),
            ));
            for desktop in &mut self.desktops {
                if let Some(location) = desktop.element_location(window) {
                    desktop.relocate_element(window, location + shift);
                }
            }
            resize.size = size;
        }
        let toplevel = window.toplevel().unwrap();
        let Some(last) = resize.last else {
            cell.set(Some(resize));
            send_if_all_acked(toplevel);
            return;
        };
        let finished = acked(toplevel, last);
        if finished {
            forget_size(toplevel);
        }
        cell.set((!finished).then_some(resize));
    }
}

pub fn acked(toplevel: &ToplevelSurface, serial: Serial) -> bool {
    toplevel.with_cached_state(|state| {
        state
            .last_acked
            .as_ref()
            .is_some_and(|acked| acked.serial >= serial)
    })
}

pub fn send_if_all_acked(toplevel: &ToplevelSurface) {
    let all_acked = with_states(toplevel.wl_surface(), |states| {
        states
            .data_map
            .get::<XdgToplevelSurfaceData>()
            .unwrap()
            .lock()
            .unwrap()
            .pending_configures()
            .is_empty()
    });
    if all_acked {
        toplevel.send_pending_configure();
    }
}

pub fn left_under_pointer(left: i32, width: i32, restored: i32, pointer: f64) -> i32 {
    let held = (pointer - f64::from(left)) / f64::from(width);
    (pointer - held * f64::from(restored)).round() as i32
}

fn send_size(window: &Window, size: Size<i32, Logical>) {
    let toplevel = window.toplevel().unwrap();
    toplevel.with_pending_state(|state| state.size = Some(size));
    let last = toplevel.send_configure();
    window
        .user_data()
        .get_or_insert(|| Cell::new(None::<Resize>))
        .set(Some(Resize {
            direction: Point::default(),
            size: window.client_geometry().size,
            last: Some(last),
        }));
}

fn room_above(data: &State, window: &Window) -> Option<i32> {
    let top = data.work_area_of(&data.window_output(window))?.loc.y;
    let location = data.shown_desktop_of(window)?.element_location(window)?;
    Some(location.y + window.client_geometry().size.h - top)
}

fn resized_length(initial: i32, direction: i32, delta: i32, min: i32, max: i32) -> i32 {
    if direction == 0 {
        return initial;
    }
    let max = if max == 0 { i32::MAX } else { max };
    (initial + direction * delta).max(min.max(1)).min(max)
}

impl PointerGrab<State> for WindowGrab {
    fn motion(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        _focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        handle.motion(data, None, event);
        if let Drag::Tab { slid } = &mut self.drag {
            let from = self.start_data.location;
            let Some(pulled) = Drag::pull(data, &self.window, slid, from, event.location) else {
                return;
            };
            self.drag = pulled;
            self.start_data.location = event.location;
        }
        match &mut self.drag {
            Drag::Move {
                initial,
                pinned_since,
                aimed,
            } => {
                let moved: Point<i32, Logical> =
                    (event.location - self.start_data.location).to_i32_round();
                if moved != Point::default()
                    && !data.carry(&self.window)
                    && let Some(size) = leave_tile(&self.window)
                {
                    initial.loc.x = left_under_pointer(
                        initial.loc.x,
                        initial.size.w,
                        size.w,
                        self.start_data.location.x,
                    );
                    initial.size = size;
                    send_size(&self.window, self.window.client_size(size));
                }
                let mut location = (initial.loc.to_f64()
                    + (event.location - self.start_data.location))
                    .to_i32_round::<i32>();
                if let Some(area) = data
                    .output_at(event.location)
                    .and_then(|output| data.work_area_of(output))
                {
                    location.y = location.y.max(area.loc.y);
                }
                let Some(entry) = data.entry_holding(&self.window) else {
                    return;
                };
                relocate_with_sheets(&mut data.desktops[entry], &self.window, location);
                data.follow_display(&self.window);
                data.needs_redraw = true;
                if moved != Point::default() || aimed.is_some() {
                    *aimed = data.aim_tile(&self.window, event.location);
                }
                let pinned = data.dock.top_window_drag
                    && data
                        .output_geometry()
                        .map(|output| output.to_f64())
                        .is_some_and(|output| {
                            output.contains(event.location) && event.location.y <= output.loc.y
                        });
                if !pinned {
                    *pinned_since = None;
                } else if pinned_since.is_none() {
                    *pinned_since = Some(data.arm_carry());
                }
            }
            Drag::Resize(stretched) => {
                let delta = stretched.iter().fold(
                    (event.location - self.start_data.location).to_i32_round(),
                    |delta, stretched| stretched.allowed(data, delta),
                );
                let alone = stretched.len() == 1;
                for stretched in stretched {
                    if stretched.stretch(delta) && alone {
                        forget_tile(&stretched.window);
                    }
                }
            }
            Drag::Divider {
                initial_width,
                width,
            } => {
                *width =
                    *initial_width + (event.location.x - self.start_data.location.x).round() as i32;
                data.resize_split(&self.window, *width, true);
            }
            Drag::MainEdge(from_pointer) => {
                data.drag_main_edge(&self.window, event.location.x + *from_pointer);
            }
            Drag::Tab { .. } => {}
        }
    }

    fn relative_motion(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &RelativeMotionEvent,
    ) {
        handle.relative_motion(data, focus, event);
    }

    fn button(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);
        if handle.current_pressed().is_empty() {
            if let Drag::Move { initial, aimed, .. } = self.drag {
                let at = handle.current_location();
                match aimed {
                    _ if data.drop_in_strip(&self.window, initial.loc, at) => {}
                    Some(aimed) => {
                        if data.output_at(at) != Some(&data.window_output(&self.window)) {
                            let half = |size: Size<i32, Logical>| size.downscale(2).to_point();
                            let (_, target) = aimed;
                            let size = self.window.geometry().size;
                            data.relocate(
                                &self.window,
                                target.loc + half(target.size) - half(size),
                            );
                            data.follow_display(&self.window);
                        }
                        let untiled = data.leave_arrangement(&self.window).unwrap_or(initial);
                        data.drop_on_tile(&self.window, untiled, aimed);
                    }
                    None => data.drop_carried(&self.window, at),
                }
            }
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn axis(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        details: AxisFrame,
    ) {
        handle.axis(data, details);
    }

    fn frame(&mut self, data: &mut State, handle: &mut PointerInnerHandle<'_, State>) {
        handle.frame(data);
    }

    fn gesture_swipe_begin(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GestureSwipeBeginEvent,
    ) {
        handle.gesture_swipe_begin(data, event);
    }

    fn gesture_swipe_update(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GestureSwipeUpdateEvent,
    ) {
        handle.gesture_swipe_update(data, event);
    }

    fn gesture_swipe_end(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GestureSwipeEndEvent,
    ) {
        handle.gesture_swipe_end(data, event);
    }

    fn gesture_pinch_begin(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GesturePinchBeginEvent,
    ) {
        handle.gesture_pinch_begin(data, event);
    }

    fn gesture_pinch_update(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GesturePinchUpdateEvent,
    ) {
        handle.gesture_pinch_update(data, event);
    }

    fn gesture_pinch_end(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GesturePinchEndEvent,
    ) {
        handle.gesture_pinch_end(data, event);
    }

    fn gesture_hold_begin(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GestureHoldBeginEvent,
    ) {
        handle.gesture_hold_begin(data, event);
    }

    fn gesture_hold_end(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GestureHoldEndEvent,
    ) {
        handle.gesture_hold_end(data, event);
    }

    fn start_data(&self) -> &GrabStartData<State> {
        &self.start_data
    }

    fn unset(&mut self, data: &mut State) {
        match &self.drag {
            Drag::Divider { width, .. } => data.resize_split(&self.window, *width, false),
            Drag::Resize(stretched) => stretched.iter().for_each(Stretch::settle),
            Drag::MainEdge(_) => data.keep_main_width(),
            Drag::Tab { .. } => {}
            Drag::Move { .. } => {
                data.end_carry();
                let now = data.start_time.elapsed();
                data.tile_drag.preview.show(None, now);
                data.needs_redraw = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_the_left_edge_right_stops_at_the_minimum_or_at_one_without_minimum() {
        assert_eq!(resized_length(400, -1, 500, 120, 0), 120);
        assert_eq!(resized_length(400, -1, 500, 0, 0), 1);
    }

    #[test]
    fn a_maximum_of_zero_means_no_limit_and_a_set_maximum_stops_the_growth() {
        assert_eq!(resized_length(300, 1, 5000, 0, 0), 5300);
        assert_eq!(resized_length(300, 1, 5000, 0, 600), 600);
    }

    #[test]
    fn an_axis_the_edge_does_not_drag_keeps_its_length() {
        assert_eq!(resized_length(300, 0, 80, 0, 0), 300);
    }

    #[test]
    fn a_dragged_maximized_window_regains_its_width_under_the_pointer() {
        assert_eq!(left_under_pointer(0, 1920, 800, 1440.0), 1440 - 600);
    }

    #[test]
    fn a_maximum_below_the_minimum_wins() {
        assert_eq!(resized_length(400, 1, 10, 500, 200), 200);
    }
}
