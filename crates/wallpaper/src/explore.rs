use sctk::dispatch2::Dispatch2;
use sctk::reexports::client::protocol::wl_keyboard::{
    Event as KeyboardEvent, KeyState, WlKeyboard,
};
use sctk::reexports::client::protocol::wl_pointer::{
    Axis, ButtonState, Event as PointerEvent, WlPointer,
};
use sctk::reexports::client::protocol::wl_seat::{Capability, Event as SeatEvent, WlSeat};
use sctk::reexports::client::{Connection, Proxy, QueueHandle, WEnum};
use sctk::reexports::protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{
    Shape, WpCursorShapeDeviceV1,
};
use sctk::reexports::protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1;
use sctk::shell::WaylandSurface;
use sctk::shell::wlr_layer::{KeyboardInteractivity, Layer};
use shaders::Universe;

use crate::{App, NoEvents, wallpaper_of};

const LEFT_BUTTON: u32 = 0x110;
const ESCAPE: u32 = 1;
const SHIFTS: [u32; 2] = [42, 54];
const FAST: f64 = 4.0;
const ZOOM_PER_POINT: f64 = -0.02;
const FLIGHT_KEYS: [(u32, [f64; 3]); 6] = [
    (17, [0.0, 0.0, 1.0]),
    (31, [0.0, 0.0, -1.0]),
    (30, [-1.0, 0.0, 0.0]),
    (32, [1.0, 0.0, 0.0]),
    (18, [0.0, 1.0, 0.0]),
    (16, [0.0, -1.0, 0.0]),
];
const LOOK_KEYS: [(u32, [f64; 2]); 4] = [
    (105, [-0.06, 0.0]),
    (106, [0.06, 0.0]),
    (103, [0.0, 0.06]),
    (108, [0.0, -0.06]),
];
const ZOOM_KEYS: [(u32, f64); 4] = [(13, 0.25), (78, 0.25), (12, -0.25), (74, -0.25)];

pub struct Seat {
    seat: WlSeat,
    shapes: Option<WpCursorShapeManagerV1>,
    capabilities: Capability,
}

pub struct Explorer {
    keyboard: WlKeyboard,
    pointer: Option<(WlPointer, Option<WpCursorShapeDeviceV1>)>,
    entered: u32,
    over: Option<u32>,
    at: [f64; 2],
    grabbed: bool,
    held: Vec<u32>,
}

pub struct Explores;

impl Seat {
    pub fn new(seat: WlSeat, shapes: Option<WpCursorShapeManagerV1>) -> Seat {
        Seat {
            seat,
            shapes,
            capabilities: Capability::empty(),
        }
    }
}

impl Explorer {
    fn start(seat: &Seat, qh: &QueueHandle<App>) -> Option<Explorer> {
        if !seat.capabilities.contains(Capability::Keyboard) {
            return None;
        }
        let points = seat.capabilities.contains(Capability::Pointer);
        Some(Explorer {
            keyboard: seat.seat.get_keyboard(qh, Explores),
            pointer: points.then(|| {
                let pointer = seat.seat.get_pointer(qh, Explores);
                let shapes = seat.shapes.as_ref();
                let shape = shapes.map(|shapes| shapes.get_pointer(&pointer, qh, NoEvents));
                (pointer, shape)
            }),
            entered: 0,
            over: None,
            at: [0.0; 2],
            grabbed: false,
            held: Vec::new(),
        })
    }

    fn show_hand(&self) {
        if let Some((_, Some(shape))) = &self.pointer {
            shape.set_shape(
                self.entered,
                match self.grabbed {
                    true => Shape::Grabbing,
                    false => Shape::Grab,
                },
            );
        }
    }

    fn flight(&self) -> [f64; 3] {
        let held = |key: &u32| self.held.contains(key);
        let pace = if SHIFTS.iter().any(held) { FAST } else { 1.0 };
        let ways = FLIGHT_KEYS.iter().filter(|(key, _)| held(key));
        ways.fold([0.0; 3], |sum, (_, way)| {
            std::array::from_fn(|side| sum[side] + way[side] * pace)
        })
    }

    fn leave(self) {
        if let Some((pointer, shape)) = self.pointer {
            if let Some(shape) = shape {
                shape.destroy();
            }
            pointer.release();
        }
        self.keyboard.release();
    }
}

impl App {
    pub fn explore(&mut self, qh: &QueueHandle<App>) {
        let (Some(scene), None) = (&mut self.gpu.solar, &self.explorer) else {
            return;
        };
        self.explorer = self
            .seat
            .as_ref()
            .and_then(|seat| Explorer::start(seat, qh));
        let Some(explorer) = &mut self.explorer else {
            tracing::warn!("exploring needs a keyboard");
            return;
        };
        let universe = &scene.solar.universe;
        scene.hint = Some(match universe.on_the_ground() {
            true => "explore-ground",
            false => "explore-fly",
        });
        let main = self.wallpapers.iter().position(|wallpaper| {
            let shown = universe.monitor(wallpaper.output.id().protocol_id());
            shown.is_some_and(|monitor| universe.is_main(monitor))
        });
        for (index, wallpaper) in self.wallpapers.iter_mut().enumerate() {
            wallpaper.layer.set_layer(Layer::Overlay);
            if index == main.unwrap_or(0) {
                wallpaper
                    .layer
                    .set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
                explorer.over = Some(wallpaper.output.id().protocol_id());
            }
            wallpaper.layer.commit();
            wallpaper.explored = true;
        }
    }

    pub fn stop_exploring(&mut self) {
        let Some(explorer) = self.explorer.take() else {
            return;
        };
        explorer.leave();
        for wallpaper in &mut self.wallpapers {
            wallpaper.layer.set_layer(Layer::Background);
            wallpaper
                .layer
                .set_keyboard_interactivity(KeyboardInteractivity::None);
            wallpaper.layer.commit();
            wallpaper.explored = false;
        }
        let Some(scene) = &mut self.gpu.solar else {
            return;
        };
        scene.hint = None;
        for (display, aim) in scene.solar.universe.explored() {
            let stored = config::Wallpaper::store_solar_aim(&self.spot, display.as_deref(), &aim);
            if let Err(error) = stored {
                tracing::warn!(%error, "the camera does not stay where it was left");
            }
        }
    }

    fn steer(&mut self, move_it: impl FnOnce(&mut Universe, usize)) {
        let (Some(scene), Some(explorer)) = (&mut self.gpu.solar, &self.explorer) else {
            return;
        };
        let universe = &mut scene.solar.universe;
        let over = explorer.over.and_then(|output| universe.monitor(output));
        if let Some(monitor) = over.or(universe.main_monitor()) {
            scene.hint = None;
            move_it(universe, monitor);
        }
    }

    fn press_key(&mut self, key: u32, pressed: bool) {
        let Some(explorer) = &mut self.explorer else {
            return;
        };
        if key == ESCAPE {
            if pressed {
                self.stop_exploring();
            }
            return;
        }
        explorer.held.retain(|held| *held != key);
        if pressed {
            explorer.held.push(key);
        }
        if SHIFTS.contains(&key) || FLIGHT_KEYS.iter().any(|(it, _)| *it == key) {
            let flight = explorer.flight();
            self.steer(|universe, monitor| universe.fly(monitor, flight));
        }
        if let Some((_, by)) = LOOK_KEYS.iter().find(|(it, _)| *it == key && pressed) {
            self.steer(|universe, monitor| universe.turn(monitor, *by));
        }
        if let Some((_, by)) = ZOOM_KEYS.iter().find(|(it, _)| *it == key && pressed) {
            self.steer(|universe, monitor| universe.zoom(monitor, *by));
        }
    }

    fn point(&mut self, at: [f64; 2]) {
        let Some(explorer) = &mut self.explorer else {
            return;
        };
        let from = std::mem::replace(&mut explorer.at, at);
        let over = explorer.over;
        let pointed = self
            .wallpapers
            .iter_mut()
            .find(|wallpaper| Some(wallpaper.output.id().protocol_id()) == over);
        if let Some(wallpaper) = pointed {
            wallpaper.above.pointer = Some(at.map(|part| part as f32));
        }
        if explorer.grabbed {
            let by = std::array::from_fn(|side| at[side] - from[side]);
            self.steer(|universe, monitor| universe.look(monitor, by));
        }
    }
}

impl Dispatch2<WlSeat, App> for Explores {
    fn event(
        &self,
        app: &mut App,
        _: &WlSeat,
        event: SeatEvent,
        _: &Connection,
        _: &QueueHandle<App>,
    ) {
        if let (SeatEvent::Capabilities { capabilities }, Some(seat)) = (event, &mut app.seat) {
            seat.capabilities = match capabilities {
                WEnum::Value(capabilities) => capabilities,
                WEnum::Unknown(_) => Capability::empty(),
            };
        }
    }
}

impl Dispatch2<WlKeyboard, App> for Explores {
    fn event(
        &self,
        app: &mut App,
        _: &WlKeyboard,
        event: KeyboardEvent,
        _: &Connection,
        _: &QueueHandle<App>,
    ) {
        match event {
            KeyboardEvent::Key { key, state, .. } => {
                app.press_key(key, state == WEnum::Value(KeyState::Pressed));
            }
            KeyboardEvent::Leave { .. } => app.stop_exploring(),
            _ => {}
        }
    }
}

impl Dispatch2<WlPointer, App> for Explores {
    fn event(
        &self,
        app: &mut App,
        _: &WlPointer,
        event: PointerEvent,
        _: &Connection,
        _: &QueueHandle<App>,
    ) {
        let Some(explorer) = &mut app.explorer else {
            return;
        };
        match event {
            PointerEvent::Enter {
                serial,
                surface,
                surface_x,
                surface_y,
            } => {
                let under = wallpaper_of(&mut app.wallpapers, &surface);
                explorer.over = under.map(|wallpaper| wallpaper.output.id().protocol_id());
                explorer.at = [surface_x, surface_y];
                explorer.entered = serial;
                explorer.show_hand();
            }
            PointerEvent::Motion {
                surface_x,
                surface_y,
                ..
            } => app.point([surface_x, surface_y]),
            PointerEvent::Button {
                button: LEFT_BUTTON,
                state,
                ..
            } => {
                explorer.grabbed = state == WEnum::Value(ButtonState::Pressed);
                explorer.show_hand();
            }
            PointerEvent::Axis {
                axis: WEnum::Value(Axis::VerticalScroll),
                value,
                ..
            } => app.steer(|universe, monitor| universe.zoom(monitor, value * ZOOM_PER_POINT)),
            _ => {}
        }
    }
}
