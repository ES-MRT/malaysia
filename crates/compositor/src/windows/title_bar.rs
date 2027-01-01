use std::cell::Cell;
use std::sync::atomic::Ordering;
use std::time::Duration;

use ctappearance::traffic::TrafficPointer;
use ctdesign::ButtonKind;
use config::{DoubleClickAction, TabButtons};
use smithay::backend::input::{InputTime, MouseButton};
use smithay::desktop::Space;
use smithay::input::SeatHandler;
use smithay::input::pointer::{ClickGrab, CursorIcon, CursorImageStatus};
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode;
use smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration::{
    Mode as KdeMode, OrgKdeKwinServerDecoration,
};
use smithay::reexports::wayland_server::WEnum;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{IsAlive, Logical, Point, Serial, Size};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::kde::decoration::{KdeDecorationHandler, KdeDecorationState};
use smithay::wayland::shell::xdg::ToplevelSurface;
use smithay::wayland::shell::xdg::decoration::XdgDecorationHandler;

use crate::spring::{REDUCED_MOTION, spring};
use crate::state::State;
use crate::windows::frame::{BAR, KdeServerSide, Part, Window, ask_own_bar, third_toward};
use crate::windows::mosaic::{arranged, served, tabs};
use crate::windows::sheet::{eased, sheet_parent};
use crate::windows::tile_drag::Seam;
use crate::windows::tiling::{filled, fixed_width};
use crate::windows::window_grab::Drag;
use crate::workspaces::full_screen::{double_click, is_full_screen};

fn resize_icon(direction: Point<i32, Logical>) -> CursorIcon {
    match (direction.x, direction.y) {
        (0, -1) => CursorIcon::NResize,
        (0, 1) => CursorIcon::SResize,
        (-1, 0) => CursorIcon::WResize,
        (1, 0) => CursorIcon::EResize,
        (-1, -1) => CursorIcon::NwResize,
        (1, -1) => CursorIcon::NeResize,
        (-1, 1) => CursorIcon::SwResize,
        (1, 1) => CursorIcon::SeResize,
        _ => CursorIcon::Default,
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct LightsFade {
    pub glyphs: f32,
    pub press: Option<(ButtonKind, f32)>,
}

#[derive(Default)]
struct LightsMotion {
    seen: Cell<TrafficPointer>,
    left: Cell<Option<Duration>>,
    released: Cell<Option<(ButtonKind, Duration, bool)>>,
    drawn: Cell<LightsFade>,
}

pub fn lights_fade(window: &Window) -> LightsFade {
    window
        .user_data()
        .get::<LightsMotion>()
        .map_or_else(LightsFade::default, |motion| motion.drawn.get())
}

fn glyphs_left(elapsed: Duration) -> f32 {
    let (left, _) = spring(
        f64::from(ctdesign::TRAFFIC_LEAVE_OMEGA),
        f64::from(ctdesign::TRAFFIC_LEAVE_DAMPING),
        1.0,
        0.0,
        elapsed.as_secs_f64(),
    );
    left as f32
}

fn press_left(elapsed: Duration, outside: bool) -> Option<f32> {
    let (milliseconds, curve) = match outside {
        true => (
            ctdesign::TRAFFIC_RELEASE_OUTSIDE_MS,
            ctdesign::TRAFFIC_RELEASE_OUTSIDE_CURVE,
        ),
        false => (ctdesign::TRAFFIC_RELAX_MS, ctdesign::TRAFFIC_RELAX_CURVE),
    };
    (elapsed.as_millis() < u128::from(milliseconds))
        .then(|| (1.0 - eased(elapsed, milliseconds, curve)).max(0.0))
}

fn advance(motion: &LightsMotion, pointer: TrafficPointer, now: Duration) -> LightsFade {
    let before = motion.seen.replace(pointer);
    if before.hovered() && !pointer.hovered() {
        motion.left.set(Some(now));
    }
    if let (Some(kind), None) = (before.pressed_visual(), pointer.pressed_visual()) {
        motion
            .released
            .set(Some((kind, now, pointer.armed().is_some())));
    }
    if pointer.hovered() || REDUCED_MOTION.load(Ordering::Relaxed) {
        motion.left.set(None);
    }
    if pointer.pressed_visual().is_some() || REDUCED_MOTION.load(Ordering::Relaxed) {
        motion.released.set(None);
    }
    let glyphs = motion
        .left
        .get()
        .map(|left| glyphs_left(now.saturating_sub(left)))
        .filter(|glyphs| glyphs * f32::from(u8::MAX) >= 0.5);
    if glyphs.is_none() {
        motion.left.set(None);
    }
    let press = motion.released.get().and_then(|(kind, released, outside)| {
        press_left(now.saturating_sub(released), outside).map(|left| (kind, left))
    });
    if press.is_none() {
        motion.released.set(None);
    }
    LightsFade {
        glyphs: glyphs.unwrap_or(0.0),
        press,
    }
}

fn set_kde_server_side(surface: &WlSurface, server_side: Option<bool>) {
    with_states(surface, |states| {
        states.cached_state.get::<KdeServerSide>().pending().0 = server_side;
    });
}

impl State {
    fn part_under(&self, location: Point<f64, Logical>) -> Option<(Window, Part)> {
        let pointer = self.seat.get_pointer().unwrap();
        let dragging = pointer
            .with_grab(|_, grab| !grab.is::<ClickGrab<State>>())
            .unwrap_or(false);
        if self.expansion.open
            || self.expansion.revealed
            || dragging
            || pointer.current_focus().is_some()
            || self.shell_under(location).is_some()
        {
            return None;
        }
        let (window, origin) = self.window_under(location)?;
        Some((
            window.clone(),
            window.part_at(location - origin.to_f64(), &self.button_layout)?,
        ))
    }

    pub fn track_frame(&mut self, location: Point<f64, Logical>) {
        let pointer = self.seat.get_pointer().unwrap();
        let grabbed = pointer.is_grabbed();
        let seam = self.handle_under(location).filter(|_| !grabbed);
        let on_seam = seam.as_ref().map(Seam::icon);
        if !grabbed {
            self.tile_drag.handle.show(seam, self.start_time.elapsed());
        }
        let under = self.part_under(location).filter(|_| on_seam.is_none());
        self.point_at_tab(under.as_ref());
        if pointer.current_focus().is_none() && !grabbed {
            let icon = CursorImageStatus::Named(match under {
                Some((_, Part::Edge(direction))) => resize_icon(direction),
                _ => on_seam.unwrap_or(CursorIcon::Default),
            });
            if self.cursor_status != icon {
                let seat = self.seat.clone();
                self.cursor_image(&seat, icon);
            }
        }
        for window in self.desktops.iter().flat_map(Space::elements) {
            let mut lights = window.lights().get();
            self.needs_redraw |= match &under {
                Some((hovered, Part::Lights(hit))) if hovered == window => {
                    lights.on_group_enter()
                        | match hit {
                            Some(kind) => lights.on_button_enter(*kind),
                            None => lights.on_leave_button(),
                        }
                }
                _ => lights.on_leave(),
            };
            window.lights().set(lights);
        }
    }

    pub fn press_frame(
        &mut self,
        window: &Window,
        part: Part,
        button: u32,
        time: InputTime,
        serial: Serial,
    ) {
        if let Part::Lights(Some(kind)) = part {
            let enabled = match kind {
                ButtonKind::Close => !window.close_blocked().get(),
                ButtonKind::Minimize => !is_full_screen(window),
                ButtonKind::Maximize => window.resizable(),
            };
            if enabled {
                let mut lights = window.lights().get();
                self.needs_redraw |= lights.on_press(Some(kind), true);
                window.lights().set(lights);
            }
            return;
        }
        if let Part::CloseTab(index) = part {
            return self.press_tab_close(window, index);
        }
        let tied = tabs(window);
        if let (Part::Tab(index), Some(tied)) = (part, &tied)
            && index != tied.shown
        {
            self.last_press = None;
            if let Some(tab) = self.tab_window(window, index) {
                self.focus_window(&tab, serial);
                self.grab_window(tab, Drag::Tab { slid: false }, button, serial);
            }
            return;
        }
        self.focus_window(window, serial);
        if let Part::Edge(direction) = part {
            if !is_full_screen(window) {
                let drag = Drag::resize_toward(window, direction);
                self.grab_window(window.clone(), drag, button, serial);
            }
            return;
        }
        let location = self.seat.get_pointer().unwrap().current_location();
        if double_click(self.last_press.take(), time, location) {
            match self.dock.action_on_double_click {
                DoubleClickAction::Zoom if self.top_window().as_ref() == Some(window) => {
                    self.toggle_fill()
                }
                DoubleClickAction::Minimize => self.minimize_tied(window),
                _ => {}
            }
            return;
        }
        self.last_press = Some((time, location));
        if is_full_screen(window) {
            return;
        }
        if let Some(initial_location) = self
            .shown_desktop_of(window)
            .and_then(|desktop| desktop.element_location(window))
        {
            let drag = match (tied, part) {
                (Some(tied), Part::Tab(_)) if !tied.floating => Drag::Tab { slid: false },
                (Some(tied), _) if !tied.floating => return,
                _ => Drag::moving(window, initial_location),
            };
            self.grab_window(window.clone(), drag, button, serial);
        }
    }

    pub fn press_inside(
        &mut self,
        window: &Window,
        button: Option<MouseButton>,
        code: u32,
        serial: Serial,
    ) -> bool {
        let modifiers = self.seat.get_keyboard().unwrap().modifier_state();
        let chord = modifiers.ctrl && modifiers.logo && !modifiers.alt && !modifiers.shift;
        let Some(location) = self
            .shown_desktop_of(window)
            .and_then(|desktop| desktop.element_location(window))
        else {
            return false;
        };
        if !chord || is_full_screen(window) || sheet_parent(window).is_some() {
            return false;
        }
        let (drag, icon) = match button {
            Some(MouseButton::Left) => (Drag::moving(window, location), CursorIcon::Default),
            Some(MouseButton::Middle | MouseButton::Right)
                if window.resizable() && !arranged(window) =>
            {
                let pointer = self.seat.get_pointer().unwrap().current_location();
                let frame = window.geometry().size.to_f64();
                let direction = third_toward(pointer - location.to_f64(), frame);
                if direction == Point::default() {
                    return false;
                }
                (
                    Drag::resize_toward(window, direction),
                    resize_icon(direction),
                )
            }
            _ => return false,
        };
        self.focus_window(window, serial);
        let seat = self.seat.clone();
        self.cursor_image(&seat, CursorImageStatus::Named(icon));
        self.grab_window(window.clone(), drag, code, serial);
        true
    }

    pub fn advance_lights(&mut self, now: Duration) {
        let mut moving = false;
        for desktop in &self.desktops {
            for window in desktop.elements() {
                let motion = window.user_data().get_or_insert(LightsMotion::default);
                let fade = advance(motion, window.lights().get(), now);
                motion.drawn.set(fade);
                moving |= fade != LightsFade::default();
                window.close_blocked().set(false);
            }
            let parents = desktop
                .elements()
                .filter(|sheet| sheet.alive())
                .filter_map(sheet_parent);
            for parent in parents {
                if let Some(window) = desktop
                    .elements()
                    .find(|window| window.toplevel().unwrap().wl_surface() == &parent)
                {
                    window.close_blocked().set(true);
                }
            }
        }
        self.needs_redraw |= moving;
    }

    pub fn release_lights(&mut self) {
        self.release_tab_close();
        let mut fired = None;
        for window in self.desktops.iter().flat_map(Space::elements) {
            let mut lights = window.lights().get();
            if let Some(kind) = lights.on_release(lights.pressed_visual(), lights.hovered()) {
                fired = Some((window.clone(), kind));
            }
            window.lights().set(lights);
        }
        let Some((window, kind)) = fired else {
            return;
        };
        self.needs_redraw = true;
        let toplevel = window.toplevel().unwrap();
        let tied = tabs(&window).filter(|tied| tied.buttons == TabButtons::Fixed);
        match kind {
            ButtonKind::Close if tied.is_some() => {
                for tab in self.tied_to(&window) {
                    if !tab.close_blocked().get() {
                        self.close_window(&tab);
                    }
                }
            }
            ButtonKind::Close => self.close_window(&window),
            ButtonKind::Maximize if tied.as_ref().is_some_and(|tied| tied.floating) => {
                if let Some(frame) = self.tiling_frame(&window) {
                    self.toggle_window_fill(&window, frame);
                }
            }
            ButtonKind::Maximize if is_full_screen(&window) => {
                self.request_leave_full_screen(toplevel)
            }
            ButtonKind::Maximize if fixed_width(&window) => {
                self.zoom_or_full_screen(toplevel, !filled(&window))
            }
            ButtonKind::Maximize => self.request_full_screen(toplevel),
            ButtonKind::Minimize if tied.is_some() => self.minimize_tied(&window),
            ButtonKind::Minimize => self.minimize(&window),
        }
    }

    fn decorate(&self, toplevel: &ToplevelSurface, mode: Mode) {
        let bar = if mode == Mode::ServerSide { BAR } else { 0 };
        let bounds = self
            .work_area_of(&self.active_output())
            .map(|area| area.size - Size::from((0, bar)));
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(mode);
            state.bounds = bounds;
        });
        if toplevel.is_initial_configure_sent() {
            toplevel.send_configure();
        }
    }
}

impl XdgDecorationHandler for State {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        self.decorate(&toplevel, Mode::ServerSide);
    }

    fn request_mode(&mut self, toplevel: ToplevelSurface, mode: Mode) {
        ask_own_bar(toplevel.wl_surface(), mode == Mode::ClientSide);
        let window = self.window_for_surface(toplevel.wl_surface());
        let mode = match window.is_some_and(served) {
            true => Mode::ServerSide,
            false => mode,
        };
        self.decorate(&toplevel, mode);
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        ask_own_bar(toplevel.wl_surface(), false);
        self.decorate(&toplevel, Mode::ServerSide);
    }

    fn decoration_destroyed(&mut self, toplevel: ToplevelSurface) {
        self.decorate(&toplevel, Mode::ClientSide);
    }
}

impl KdeDecorationHandler for State {
    fn kde_decoration_state(&self) -> &KdeDecorationState {
        &self.kde_decoration_state
    }

    fn request_mode(
        &mut self,
        surface: &WlSurface,
        decoration: &OrgKdeKwinServerDecoration,
        mode: WEnum<KdeMode>,
    ) {
        let server_side = mode == WEnum::Value(KdeMode::Server);
        set_kde_server_side(surface, Some(server_side));
        decoration.mode(if server_side {
            KdeMode::Server
        } else {
            KdeMode::Client
        });
    }

    fn release(&mut self, _decoration: &OrgKdeKwinServerDecoration, surface: &WlSurface) {
        set_kde_server_side(surface, None);
    }
}
