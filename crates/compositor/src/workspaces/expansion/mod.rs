pub mod layout;
mod sheets;
pub mod strip;

use std::cell::Cell;
use std::iter;
use std::time::Duration;

use ::config::SpaceLayout;
use smithay::backend::input::InputTime;
use smithay::desktop::{Space, layer_map_for_output};
use smithay::output::Output;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::wayland_server::Resource;
use smithay::utils::{FrameExtents, IsAlive, Logical, Point, Rectangle, SERIAL_COUNTER, Size};
use smithay::wayland::shell::xdg::ToplevelSurface;

use crate::displays::{identity, output_geometry};
use crate::effects::{app_id, with_text};
use crate::layers::layout_menu;
use crate::shell_call::{CLOSE_EXPANSION, OPEN_EXPANSION};
use crate::spring::{Motion, Spring};
use crate::state::State;
use crate::windows::frame::Window;
use crate::windows::mosaic::{arranged, screen_of};
use crate::windows::sheet::{sheet_parent, system_window};
use crate::windows::window_grab::{Drag, WindowGrab};
use crate::workspaces::axis::Axis;
use crate::workspaces::desktops::{Direction, dismiss_popups_of, move_window, send_changed_state};
use crate::workspaces::full_screen::{
    asks_full_screen, desktop_of, full_screen_window, is_full_screen, waiting,
};
use layout::{arrange, drawn_with, grid, preview, ribbon, to_scale};
use strip::{Hit, Strip, fitted, miniature, split_shares};

const OMEGA: f64 = design::EXPANSION_OMEGA as f64;
const DAMPING: f64 = design::EXPANSION_DAMPING as f64;
const DROP_OMEGA: f64 = design::EXPANSION_DROP_OMEGA as f64;
const DROP_DAMPING: f64 = design::EXPANSION_DROP_DAMPING as f64;
const LABEL_FADE_MS: f64 = design::SPACES_SPLIT_LABEL_FADE_MS as f64;
const DRAG_THRESHOLD: f64 = ctdesign::DRAG.threshold as f64;
const DRAG_FLOOR_SCALE: f64 = design::EXPANSION_DRAG_FLOOR_SCALE as f64;
const REVEAL_EDGE: i32 = design::EXPANSION_REVEAL_EDGE;
const STRIP_ENTRY: (f64, f64) = (
    design::SPACES_STRIP_ENTRY_OMEGA as f64,
    design::SPACES_STRIP_ENTRY_DAMPING as f64,
);
const STRIP_EXIT: (f64, f64) = (
    design::SPACES_STRIP_EXIT_OMEGA as f64,
    design::SPACES_STRIP_EXIT_DAMPING as f64,
);

#[derive(Default)]
pub struct Expansion {
    pub open: bool,
    pub menu_asked: bool,
    pub display: String,
    pub pressed: bool,
    pub drag_origin: Option<Point<f64, Logical>>,
    pub dragged: Option<Dragged>,
    pub strip: Strip,
    pub desktop: usize,
    pub progress: Spring,
    strip_in: Spring,
    pub held: bool,
    unsettled: Spring,
    openings: u32,
    frames: Vec<Rectangle<f64, Logical>>,
    slots: Vec<Rectangle<f64, Logical>>,
    pushes: Vec<(Point<f64, Logical>, u32)>,
    pub previewed: Option<Window>,
    preview_target: (Point<f64, Logical>, f64),
    enlarged: bool,
    previewing: Spring,
    pub app: Option<Window>,
    pub flight: Option<Flight>,
    pub ghost: Option<Ghost>,
    work: Rectangle<i32, Logical>,
    elsewhere: Vec<Rectangle<i32, Logical>>,
    ribbons: Vec<(Window, Rectangle<i32, Logical>)>,
    pub revealed: bool,
    reveal: Spring,
    screen: Rectangle<i32, Logical>,
}

pub struct Dragged {
    window: Window,
    grip: Point<f64, Logical>,
    start: Point<f64, Logical>,
    start_scale: f64,
    split: Option<(usize, Direction, f64)>,
}

pub struct Flight {
    window: Window,
    from: (Point<f64, Logical>, f64),
    size: Size<i32, Logical>,
    landing: Landing,
    flown: Spring,
}

#[derive(Clone, Copy)]
enum Landing {
    Slot,
    Desktop(usize),
    Split(usize, Direction, f64),
    FullScreen(usize),
}

pub struct Lifted<'a> {
    pub window: &'a Window,
    pub entry: Option<usize>,
    pub frame: Rectangle<i32, Logical>,
    pub drawn: (Point<f64, Logical>, f64),
}

pub struct Ghost {
    pub window: Window,
    pub app: Window,
    pub side: Direction,
    since: Duration,
    pub opacity: f64,
}

fn pushed_out(
    frame: Rectangle<i32, Logical>,
    screen: Rectangle<i32, Logical>,
) -> Point<f64, Logical> {
    let screen = Rectangle::new(
        screen.loc + Point::from((REVEAL_EDGE, REVEAL_EDGE)),
        screen.size - Size::from((2 * REVEAL_EDGE, 2 * REVEAL_EDGE)),
    );
    let (frame, screen) = (frame.to_f64(), screen.to_f64());
    let centre = |area: Rectangle<f64, Logical>| area.loc + area.size.to_point().downscale(2.0);
    let off = centre(frame) - centre(screen);
    if off.x.abs() * screen.size.h >= off.y.abs() * screen.size.w {
        let x = if off.x >= 0.0 {
            screen.loc.x + screen.size.w - frame.loc.x
        } else {
            screen.loc.x - frame.loc.x - frame.size.w
        };
        Point::from((x, 0.0))
    } else {
        let y = if off.y >= 0.0 {
            screen.loc.y + screen.size.h - frame.loc.y
        } else {
            screen.loc.y - frame.loc.y - frame.size.h
        };
        Point::from((0.0, y))
    }
}

fn holding(
    desktops: &[Space<Window>],
    window: &Window,
) -> Option<(usize, Rectangle<i32, Logical>)> {
    desktops
        .iter()
        .enumerate()
        .find_map(|(index, entry)| entry.element_geometry(window).map(|frame| (index, frame)))
        .filter(|(_, frame)| !frame.size.is_empty())
}

fn entry_of(desktops: &[Space<Window>], id: usize) -> Option<usize> {
    desktops.iter().position(|entry| entry.id() == id)
}

fn travel(
    (from, from_scale): (Point<f64, Logical>, f64),
    (to, to_scale): (Point<f64, Logical>, f64),
    size: Size<i32, Logical>,
) -> f64 {
    let moved = to - from;
    let longest_side = f64::from(size.w.max(size.h));
    moved
        .x
        .abs()
        .max(moved.y.abs())
        .max((to_scale - from_scale).abs() * longest_side)
}

fn mixed(
    (from, from_scale): (Point<f64, Logical>, f64),
    (to, to_scale): (Point<f64, Logical>, f64),
    progress: f64,
) -> (Point<f64, Logical>, f64) {
    (
        from + (to - from).upscale(progress),
        from_scale + (to_scale - from_scale) * progress,
    )
}

fn held_scale(at: f64, start: f64, strip_edge: f64, start_scale: f64) -> f64 {
    let risen = ((start - at) / (start - strip_edge).max(f64::EPSILON)).clamp(0.0, 1.0);
    start_scale + (DRAG_FLOOR_SCALE - start_scale) * risen
}

struct Spot {
    screen: Rectangle<i32, Logical>,
    area: Rectangle<f64, Logical>,
    work: Rectangle<i32, Logical>,
    layout: SpaceLayout,
}

struct Slot {
    loc: Cell<(Point<f64, Logical>, f64)>,
    before_growth: Cell<(Point<f64, Logical>, f64)>,
    off_slot: Cell<(Point<f64, Logical>, f64)>,
    home: Cell<Option<(Point<f64, Logical>, f64)>>,
    opening: Cell<u32>,
    attached: Cell<bool>,
}

pub fn start_from(window: &Window, home: Option<(Point<f64, Logical>, f64)>) {
    if let Some(slot) = window.user_data().get::<Slot>() {
        slot.home.set(home);
    }
}

pub fn of_app(window: &Window, app: Option<&Window>) -> bool {
    let Some(app) = app else {
        return true;
    };
    if window == app {
        return true;
    }
    let surface = window.toplevel().unwrap().wl_surface();
    let app_surface = app.toplevel().unwrap().wl_surface();
    with_text(surface, app_id, |id| {
        with_text(app_surface, app_id, |other| other == id) == Some(true)
    })
    .unwrap_or_else(|| {
        with_text(app_surface, app_id, |_| ()).is_none() && surface.client() == app_surface.client()
    })
}

fn laid_out<'a>(
    desktop: &'a Space<Window>,
    app: Option<&Window>,
    elsewhere: &[Rectangle<i32, Logical>],
) -> impl DoubleEndedIterator<Item = (&'a Window, Rectangle<i32, Logical>)> {
    desktop
        .elements()
        .filter(move |window| window.alive() && of_app(window, app))
        .filter_map(move |window| {
            desktop
                .element_geometry(window)
                .filter(|frame| !frame.size.is_empty())
                .filter(|frame| {
                    let centre = frame.loc + frame.size.downscale(2);
                    let seen_from = screen_of(window).map_or(centre, |screen| screen.loc);
                    !elsewhere.iter().any(|screen| screen.contains(seen_from))
                })
                .map(|frame| (window, frame))
        })
}

fn area_within(
    output: Rectangle<i32, Logical>,
    work: Rectangle<i32, Logical>,
    strip: Size<i32, Logical>,
) -> Rectangle<f64, Logical> {
    let side = design::EXPANSION_MARGIN_SIDE;
    let top = strip.h + design::EXPANSION_MARGIN_TOP;
    let work = work.intersection(output).unwrap_or(output);
    let left = strip.w.max(work.loc.x - output.loc.x);
    let right = output.loc.x + output.size.w - work.loc.x - work.size.w;
    let bottom = output.loc.y + output.size.h - work.loc.y - work.size.h;
    let area = (output
        - FrameExtents::new(
            left + side,
            right + side,
            top,
            bottom + design::EXPANSION_MARGIN_BOTTOM,
        ))
    .to_f64();
    Rectangle::new(
        area.loc,
        (area.size.w.max(1.0), area.size.h.max(1.0)).into(),
    )
}

fn side_by_side(layout: SpaceLayout) -> bool {
    matches!(
        layout,
        SpaceLayout::MainAndStack | SpaceLayout::Columns | SpaceLayout::Grid | SpaceLayout::Spiral
    )
}

fn home(
    frame: Rectangle<f64, Logical>,
    screens: impl Iterator<Item = Rectangle<i32, Logical>>,
) -> usize {
    let covered = |screen: Rectangle<i32, Logical>| {
        frame
            .intersection(screen.to_f64())
            .map_or(0.0, |overlap| overlap.size.w * overlap.size.h)
    };
    let most_covered = |(best, most), (index, screen)| match covered(screen) {
        area if area > most => (index, area),
        _ => (best, most),
    };
    screens.enumerate().fold((0, 0.0), most_covered).0
}

impl Expansion {
    pub fn new(domains: Axis) -> Expansion {
        Expansion {
            strip: Strip {
                axis: domains,
                ..Strip::default()
            },
            ..Expansion::default()
        }
    }

    pub fn desktop_revealed(&self) -> f32 {
        self.reveal.value.clamp(0.0, 1.0) as f32
    }

    pub fn drawn(
        &self,
        window: &Window,
        frame: Rectangle<i32, Logical>,
    ) -> (Point<f64, Logical>, f64) {
        let (loc, scale) = self.spread(window, frame);
        if self.reveal.value == 0.0 {
            return (loc, scale);
        }
        let pushed = pushed_out(frame, self.screen).upscale(self.reveal.value);
        (loc + pushed, scale)
    }

    fn spread(
        &self,
        window: &Window,
        frame: Rectangle<i32, Logical>,
    ) -> (Point<f64, Logical>, f64) {
        let placed = self.placed(window, frame.loc.to_f64());
        match self.previewed.as_ref() == Some(window) {
            true => mixed(placed, self.preview_target, self.previewing.value),
            false => placed,
        }
    }

    fn placed(&self, window: &Window, own: Point<f64, Logical>) -> (Point<f64, Logical>, f64) {
        let Some(slot) = self.slot_of(window) else {
            return (own, 1.0);
        };
        let (loc, scale) = self.aimed(slot, own);
        let (off, scale_off) = slot.off_slot.get();
        (
            loc + off.upscale(self.unsettled.value),
            scale + scale_off * self.unsettled.value,
        )
    }

    pub fn seen_parts(
        &self,
        desktop: &Space<Window>,
    ) -> impl Iterator<Item = Rectangle<f64, Logical>> {
        self.ribbons.iter().filter_map(|(window, work)| {
            let own = desktop.element_location(window)?.to_f64();
            Some(drawn_with(work.to_f64(), own, self.placed(window, own)))
        })
    }

    pub fn attached(&self, window: &Window) -> bool {
        self.slot_of(window).is_some_and(|slot| slot.attached.get())
    }

    fn slot_of<'a>(&self, window: &'a Window) -> Option<&'a Slot> {
        window
            .user_data()
            .get::<Slot>()
            .filter(|slot| slot.opening.get() == self.openings)
    }

    fn space_flight(&self) -> Option<(&Window, usize)> {
        match &self.flight {
            Some(Flight {
                window,
                landing: Landing::FullScreen(at),
                ..
            }) => Some((window, *at)),
            _ => None,
        }
    }

    pub fn space_index(&self, window: &Window) -> Option<usize> {
        self.space_flight()
            .filter(|(flown, _)| *flown == window)
            .map(|(_, at)| at)
    }

    pub fn gap_window(&self) -> Option<&Window> {
        self.dragged
            .as_ref()
            .map(|dragged| &dragged.window)
            .or_else(|| self.space_flight().map(|(window, _)| window))
    }

    pub fn area(&self, output: Rectangle<i32, Logical>) -> Rectangle<f64, Logical> {
        let strip = match self.app.is_some() {
            true => Size::default(),
            false => self.strip.room(),
        };
        area_within(output, self.work, strip)
    }

    pub fn preview_moving(&self, window: &Window) -> bool {
        self.previewing.moving() && self.previewed.as_ref() == Some(window)
    }

    fn preview_at(&self, now: Duration) -> (f64, f64) {
        self.previewing
            .at(OMEGA, DAMPING, f64::from(self.enlarged), now)
    }

    fn clear_preview(&mut self) {
        self.previewed = None;
        self.enlarged = false;
        self.previewing = Spring::default();
    }

    fn aimed(&self, slot: &Slot, own: Point<f64, Logical>) -> (Point<f64, Logical>, f64) {
        mixed(
            slot.home.get().unwrap_or((own, 1.0)),
            mixed(
                slot.before_growth.get(),
                slot.loc.get(),
                self.strip.growth.value,
            ),
            self.progress.value,
        )
    }

    pub fn at_rest(&self) -> bool {
        !self.held
            && !self.flying()
            && !self.progress.moving()
            && !self.strip_in.moving()
            && !self.unsettled.moving()
            && self.strip.at_rest()
    }

    pub fn flying(&self) -> bool {
        self.flight
            .as_ref()
            .is_some_and(|flight| flight.flown.moving())
    }

    pub fn strip_shift(&self) -> Option<Point<f64, Logical>> {
        (self.strip_in.value > 0.0).then(|| self.strip.shift(self.strip_in.value))
    }

    fn strip_spring(&self) -> (f64, f64) {
        if self.open { STRIP_ENTRY } else { STRIP_EXIT }
    }

    fn strip_at(&self, now: Duration) -> (f64, f64) {
        let (omega, damping) = self.strip_spring();
        self.strip_in.at(omega, damping, f64::from(self.open), now)
    }

    fn held_drawn(
        &self,
        dragged: &Dragged,
        size: Size<i32, Logical>,
        pointer: Point<f64, Logical>,
    ) -> (Point<f64, Logical>, f64) {
        let scale = if self.app.is_some() {
            dragged.start_scale
        } else {
            let [at, start] = [pointer, dragged.start].map(|point| self.strip.axis.across(point));
            held_scale(at, start, self.strip.expanded_edge(), dragged.start_scale)
        };
        let size = size.to_f64().upscale(scale);
        let grip = Point::from((dragged.grip.x * size.w, dragged.grip.y * size.h));
        (pointer - grip, scale)
    }

    fn landing(
        &self,
        desktops: &[Space<Window>],
        flight: &Flight,
        frame: Rectangle<i32, Logical>,
        output: Size<f64, Logical>,
    ) -> Option<(Point<f64, Logical>, f64)> {
        let thumbnail = |id| {
            let index = entry_of(desktops, id)?;
            let mut thumbnail = self.strip.thumbnail(index, desktops.len(), output);
            thumbnail.loc += self.strip_shift()?;
            Some(thumbnail)
        };
        match flight.landing {
            Landing::Slot => Some(self.drawn(&flight.window, frame)),
            Landing::FullScreen(_) => Some(flight.from),
            Landing::Desktop(id) => {
                thumbnail(id).map(|thumbnail| miniature(thumbnail, frame.loc.to_f64(), output))
            }
            Landing::Split(id, side, left) => thumbnail(id).map(|thumbnail| {
                let (left_share, right_share) = split_shares(thumbnail, left);
                fitted(
                    side.left_right(left_share, right_share).0,
                    frame.size.to_f64(),
                )
            }),
        }
    }

    fn flown(
        &self,
        desktops: &[Space<Window>],
        flight: &Flight,
        frame: Rectangle<i32, Logical>,
        output: Size<f64, Logical>,
    ) -> Option<(Point<f64, Logical>, f64)> {
        let to = self.landing(desktops, flight, frame, output)?;
        Some(mixed(flight.from, to, flight.flown.value))
    }

    pub fn lifted(
        &self,
        desktops: &[Space<Window>],
        output: Size<f64, Logical>,
        pointer: Point<f64, Logical>,
    ) -> Option<Lifted<'_>> {
        if let Some(dragged) = &self.dragged {
            let (entry, frame) = holding(desktops, &dragged.window)?;
            return Some(Lifted {
                window: &dragged.window,
                entry: Some(entry),
                frame,
                drawn: self.held_drawn(dragged, frame.size, pointer),
            });
        }
        let flight = self.flight.as_ref()?;
        let (entry, frame) = holding(desktops, &flight.window)?;
        Some(Lifted {
            window: &flight.window,
            entry: matches!(flight.landing, Landing::Slot).then_some(entry),
            frame,
            drawn: self.flown(desktops, flight, frame, output)?,
        })
    }

    pub fn split_preview(
        &self,
        desktops: &[Space<Window>],
    ) -> Option<(usize, &Window, Direction, f64)> {
        if let Some(dragged) = &self.dragged {
            return dragged
                .split
                .map(|(index, side, left)| (index, &dragged.window, side, left));
        }
        let flight = self.flight.as_ref()?;
        let Landing::Split(id, side, left) = flight.landing else {
            return None;
        };
        Some((entry_of(desktops, id)?, &flight.window, side, left))
    }

    pub fn window_at<'a>(
        &self,
        desktops: &'a [Space<Window>],
        location: Point<f64, Logical>,
    ) -> Option<(&'a Window, Point<f64, Logical>, f64)> {
        let desktop = &desktops[self.desktop];
        let previewed = self.previewed.as_ref();
        laid_out(desktop, self.app.as_ref(), &self.elsewhere)
            .filter(|(window, _)| Some(*window) == previewed)
            .chain(laid_out(desktop, self.app.as_ref(), &self.elsewhere).rev())
            .find_map(|(window, frame)| {
                let (loc, factor) = self.drawn(window, frame);
                Rectangle::new(loc, frame.size.to_f64().upscale(factor))
                    .contains(location)
                    .then_some((window, loc, factor))
            })
    }

    pub fn at(&self, now: Duration) -> (f64, f64) {
        self.progress.at(OMEGA, DAMPING, f64::from(self.open), now)
    }

    fn unsettle(&mut self, desktops: &[Space<Window>], now: Duration) {
        for slot in desktops
            .iter()
            .flat_map(Space::elements)
            .filter_map(|window| window.user_data().get::<Slot>())
        {
            let (off, scale_off) = slot.off_slot.get();
            slot.off_slot.set((
                off.upscale(self.unsettled.value),
                scale_off * self.unsettled.value,
            ));
        }
        self.unsettled = Spring::new(1.0, 0.0, now);
    }

    fn settle_from(
        &self,
        slot: &Slot,
        own: Point<f64, Logical>,
        (loc, scale): (Point<f64, Logical>, f64),
    ) {
        let (aimed, aimed_scale) = self.aimed(slot, own);
        slot.off_slot.set((loc - aimed, scale - aimed_scale));
    }
}

impl State {
    pub fn advance_expansion(&mut self, now: Duration) {
        let longest_side = f64::from(
            self.output
                .current_mode()
                .map_or(0, |mode| mode.size.w.max(mode.size.h)),
        );
        if self.expansion.strip.advance(now, longest_side) {
            self.needs_redraw = true;
        }
        self.advance_flight(now);
        let expansion = &mut self.expansion;
        if let Some(ghost) = &mut expansion.ghost {
            let elapsed = now.saturating_sub(ghost.since).as_secs_f64() * 1000.0;
            ghost.opacity = (-elapsed / LABEL_FADE_MS).exp();
            if ghost.opacity < 0.5 / 255.0 {
                expansion.ghost = None;
            }
            self.needs_redraw = true;
        }
        let unsettled = expansion
            .unsettled
            .advance(OMEGA, DAMPING, 0.0, now, longest_side);
        self.needs_redraw |= unsettled == Some(true);
        let enlarged = f64::from(expansion.enlarged);
        if let Some(moving) =
            expansion
                .previewing
                .advance(OMEGA, DAMPING, enlarged, now, longest_side)
        {
            self.needs_redraw |= moving;
            if !moving && !expansion.enlarged {
                expansion.previewed = None;
            }
        }
        let revealed = f64::from(expansion.revealed);
        let revealing = expansion
            .reveal
            .advance(OMEGA, DAMPING, revealed, now, longest_side);
        self.needs_redraw |= revealing == Some(true);
        let target = f64::from(expansion.open);
        let (omega, damping) = expansion.strip_spring();
        let strip_in = expansion
            .strip_in
            .advance(omega, damping, target, now, longest_side);
        self.needs_redraw |= strip_in == Some(true);
        let Some(moving) = expansion
            .progress
            .advance(OMEGA, DAMPING, target, now, longest_side)
        else {
            return;
        };
        if moving {
            self.needs_redraw = true;
        } else if !expansion.open {
            expansion.openings += 1;
            expansion.strip = expansion.strip.closed();
            expansion.strip_in = Spring::default();
            expansion.ribbons.clear();
            expansion.app = None;
            self.suspend_hidden_desktops();
        }
    }

    fn advance_flight(&mut self, now: Duration) {
        let expansion = &self.expansion;
        let Some(flight) = &expansion.flight else {
            return;
        };
        if !flight.flown.moving() {
            let held = waiting(&flight.window) || matches!(flight.landing, Landing::FullScreen(_));
            if !(flight.window.alive() && held) {
                self.expansion.flight = None;
            }
            return;
        }
        let stride = self
            .output_geometry()
            .zip(holding(&self.desktops, &flight.window))
            .and_then(|(output, (_, frame))| {
                let to = expansion.landing(&self.desktops, flight, frame, output.size.to_f64())?;
                Some(travel(flight.from, to, frame.size))
            });
        let Some(flight) = &mut self.expansion.flight else {
            return;
        };
        if stride.is_none() && !matches!(flight.landing, Landing::Slot) {
            flight.landing = Landing::Slot;
            self.needs_redraw = true;
            return;
        }
        let moving = stride.and_then(|stride| {
            flight
                .flown
                .advance(DROP_OMEGA, DROP_DAMPING, 1.0, now, stride)
        });
        match moving {
            Some(true) => self.needs_redraw = true,
            _ if matches!(flight.landing, Landing::Split(..) | Landing::FullScreen(_)) => {
                flight.flown = Spring::resting(1.0);
                self.needs_redraw = true;
                if let Some(flight) = &self.expansion.flight {
                    self.split_flight(flight);
                }
            }
            _ => {
                flight.flown.motion = None;
                self.land_flight();
            }
        }
    }

    fn land_flight(&mut self) {
        let Some(flight) = self.expansion.flight.take() else {
            return;
        };
        let window = &flight.window;
        let Some((origin, frame)) =
            holding(&self.desktops, window).filter(|_| window.alive() && !is_full_screen(window))
        else {
            return;
        };
        self.needs_redraw = true;
        match flight.landing {
            Landing::Slot | Landing::FullScreen(_) => {
                let Some(output) = self.output_geometry() else {
                    return;
                };
                if flight.flown.moving()
                    && let Some(slot) = window.user_data().get::<Slot>()
                    && let Some(drawn) =
                        self.expansion
                            .flown(&self.desktops, &flight, frame, output.size.to_f64())
                {
                    self.expansion
                        .unsettle(&self.desktops, self.start_time.elapsed());
                    self.expansion.settle_from(slot, frame.loc.to_f64(), drawn);
                }
            }
            Landing::Desktop(id) => {
                let Some(target) = entry_of(&self.desktops, id).filter(|&target| target != origin)
                else {
                    return;
                };
                window.set_activated(false);
                send_changed_state(window);
                let [from, to] = self.desktops.get_disjoint_mut([origin, target]).unwrap();
                move_window(window, from, to);
                self.rearrange_expansion();
            }
            Landing::Split(..) => {
                if flight.flown.moving() {
                    self.split_flight(&flight);
                }
            }
        }
    }

    fn split_flight(&self, flight: &Flight) {
        if let Landing::Split(id, side, _) = flight.landing
            && flight.window.alive()
            && !is_full_screen(&flight.window)
            && let Some(index) = entry_of(&self.desktops, id)
        {
            self.split_with(&flight.window, index, side);
        }
    }

    fn aim_expansion(&mut self, open: bool) {
        let now = self.start_time.elapsed();
        let (from, velocity) = self.expansion.at(now);
        let (strip_from, strip_velocity) = self.expansion.strip_at(now);
        let entering = open
            && !self.expansion.held
            && !self.expansion.progress.moving()
            && self.expansion.progress.value == 0.0;
        let strip_start = if entering {
            now + Duration::from_millis(design::SPACES_STRIP_ENTRY_DELAY_MS)
        } else {
            now
        };
        if self.expansion.open != open {
            let call = if open {
                &OPEN_EXPANSION
            } else {
                &CLOSE_EXPANSION
            };
            let _ = self.shell_calls.send((call, None));
        }
        self.expansion.open = open;
        self.expansion.held = false;
        self.expansion.progress.motion = Some(Motion::new(from, velocity, now));
        self.expansion.strip_in.motion = Some(Motion::new(strip_from, strip_velocity, strip_start));
        self.needs_redraw = true;
    }

    pub fn hold_expansion(&mut self, progress: f64) {
        self.expansion.progress = Spring::resting(progress);
        self.expansion.strip_in = Spring::resting(progress);
        self.expansion.held = true;
        self.needs_redraw = true;
    }

    pub fn release_expansion(&mut self, open: bool, velocity: f64, time: InputTime) {
        if open {
            self.aim_expansion(true);
        } else {
            self.close_expansion(None, time);
        }
        let expansion = &mut self.expansion;
        for motion in [
            &mut expansion.progress.motion,
            &mut expansion.strip_in.motion,
        ]
        .into_iter()
        .flatten()
        {
            motion.velocity = velocity;
        }
    }

    pub fn toggle_reveal(&mut self) {
        let Some(screen) = self.output_geometry().filter(|_| !self.expansion.open) else {
            return;
        };
        self.expansion.screen = screen;
        self.dismiss_popups();
        let revealed = !self.expansion.revealed;
        self.set_revealed(revealed);
        let serial = SERIAL_COUNTER.next_serial();
        match revealed {
            true => self.clear_focus(serial),
            false => self.focus_top_window(serial),
        }
    }

    pub fn set_revealed(&mut self, revealed: bool) {
        let expansion = &mut self.expansion;
        if expansion.revealed == revealed {
            return;
        }
        let now = self.start_time.elapsed();
        let was = f64::from(expansion.revealed);
        let (from, velocity) = expansion.reveal.at(OMEGA, DAMPING, was, now);
        expansion.revealed = revealed;
        expansion.reveal.motion = Some(Motion::new(from, velocity, now));
        self.needs_redraw = true;
    }

    pub fn open_expansion(&mut self, app: Option<Window>, time: InputTime) {
        self.set_revealed(false);
        self.expansion.app = app.filter(|app| !system_window(app));
        let pointer = self.seat.get_pointer().unwrap();
        let serial = SERIAL_COUNTER.next_serial();
        pointer.unset_grab(self, serial, time);
        self.growth.clear();
        self.dismiss_popups();
        if self.exclusive_surface().is_none() {
            self.focus_keys(None, serial);
        }
        self.expansion.strip.layouts = self.offers_layouts();
        self.aim_expansion(true);
        self.rearrange_expansion();
        self.move_pointer(pointer.current_location(), time);
    }

    pub fn arm_carry(&mut self) -> Duration {
        let armed = self.start_time.elapsed();
        let delay = Duration::from_millis(u64::from(ctdesign::FULLSCREEN_BAR.reveal_delay_ms));
        if let Err(error) =
            self.loop_handle
                .insert_source(Timer::from_duration(delay), move |_, _, state| {
                    state.carry_if_pinned(armed);
                    TimeoutAction::Drop
                })
        {
            tracing::error!(%error, "carry timer failed");
        }
        armed
    }

    fn carry_if_pinned(&mut self, armed: Duration) {
        let held = self
            .seat
            .get_pointer()
            .unwrap()
            .with_grab(|_, grab| {
                grab.downcast_ref::<WindowGrab>()
                    .filter(|grab| {
                        matches!(grab.drag, Drag::Move { pinned_since: Some(at), .. } if at == armed)
                    })
                    .map(|grab| (grab.window.clone(), grab.start_data.location))
            })
            .flatten();
        if let Some((window, start)) = held {
            self.carry_into_expansion(window, start);
        }
    }

    fn carry_into_expansion(&mut self, window: Window, start: Point<f64, Logical>) {
        let Some(frame) = self
            .shown_desktop_of(&window)
            .and_then(|desktop| desktop.element_geometry(&window))
        else {
            return;
        };
        let location = self.seat.get_pointer().unwrap().current_location();
        self.open_expansion(None, InputTime::now());
        self.expansion.pressed = true;
        self.hold_in_expansion(window, location, frame.loc.to_f64(), 1.0, start);
    }

    fn hold_in_expansion(
        &mut self,
        window: Window,
        location: Point<f64, Logical>,
        top_left: Point<f64, Logical>,
        factor: f64,
        start: Point<f64, Logical>,
    ) {
        if self.expansion.app.is_none() && !self.expansion.strip.grown {
            self.expansion.strip.grow(self.start_time.elapsed());
            self.wake_desktops();
            self.rearrange_expansion();
        }
        let start_scale = self
            .expansion
            .slot_of(&window)
            .map_or(1.0, |slot| slot.loc.get().1);
        let size = window.geometry().size.to_f64().upscale(factor);
        let grip = location - top_left;
        self.expansion.dragged = Some(Dragged {
            window,
            grip: Point::from((grip.x / size.w, grip.y / size.h)),
            start,
            start_scale,
            split: None,
        });
    }

    fn on_strip(
        &self,
        location: Point<f64, Logical>,
    ) -> Option<(Point<f64, Logical>, Size<f64, Logical>)> {
        if self.expansion.app.is_some() {
            return None;
        }
        let shift = self.expansion.strip_shift()?;
        let output = self.output_geometry()?;
        Some((location - shift, output.size.to_f64()))
    }

    fn strip_hit(&self, location: Point<f64, Logical>) -> Option<Hit> {
        let (point, output) = self.on_strip(location)?;
        let hit = self
            .expansion
            .strip
            .hit(point, self.desktops.len(), output)?;
        Some(match hit {
            Hit::Layout(index) if !self.is_desktop(index) => Hit::Bar,
            hit => hit,
        })
    }

    fn offers_layouts(&self) -> bool {
        let tiling = self.mosaic.settings();
        let chosen = !tiling.own_layouts.is_empty() || !tiling.rules.is_empty();
        tiling.automatic || chosen || self.layouts_in_bar
    }

    fn open_layout_menu(&mut self, index: usize) {
        let under = self
            .output_geometry()
            .zip(self.expansion.strip_shift())
            .and_then(|(output, shift)| {
                let count = self.desktops.len();
                let strip = &self.expansion.strip;
                let button = strip.layout_button(index, count, output.size.to_f64())?;
                let under = Point::from((button.size.w / 2.0, button.size.h));
                Some(button.loc + shift + under)
            });
        if let Some((under, desktop)) = under.zip(desktop_of(&self.desktops, index)) {
            self.expansion.menu_asked = true;
            self.ask_layout_menu(&self.output, desktop, under.to_i32_round());
        }
    }

    pub fn layout_menu_open(&self) -> bool {
        layout_menu(&layer_map_for_output(&self.output), &self.expansion).is_some()
    }

    fn drag_in_expansion(&mut self, location: Point<f64, Logical>) {
        let Some(origin) = self.expansion.drag_origin else {
            return;
        };
        let moved = location - origin;
        if moved.x.abs().max(moved.y.abs()) <= DRAG_THRESHOLD {
            return;
        }
        self.expansion.drag_origin = None;
        self.land_flight();
        match self.strip_hit(origin) {
            None => {
                let Some((window, top_left, factor)) = self
                    .expansion
                    .window_at(&self.desktops, origin)
                    .filter(|(window, ..)| !is_full_screen(window))
                    .map(|(window, top_left, factor)| (window.clone(), top_left, factor))
                else {
                    return;
                };
                self.hold_in_expansion(window, location, top_left, factor, location);
            }
            Some(Hit::Thumbnail(index)) => {
                if let Some((point, output)) = self.on_strip(origin) {
                    let strip = &mut self.expansion.strip;
                    let start = strip.span(index, self.desktops.len(), output).start;
                    strip.moving = Some((index, strip.axis.along(point) - start));
                    strip.opening = None;
                }
            }
            Some(_) => {}
        }
    }

    fn split_target(
        &self,
        window: &Window,
        location: Point<f64, Logical>,
    ) -> Option<(usize, Direction, f64)> {
        let (point, output) = self.on_strip(location)?;
        let strip = &self.expansion.strip;
        if !strip.within(point) {
            return None;
        }
        let count = self.desktops.len();
        let along = strip.axis.along(point);
        let index = (0..count)
            .filter(|&index| !self.is_desktop(index))
            .find(|&index| strip.span(index, count, output).contains(&along))?;
        let thumbnail = strip.thumbnail(index, count, output);
        let side = if point.x < thumbnail.loc.x + thumbnail.size.w / 2.0 {
            Direction::Left
        } else {
            Direction::Right
        };
        let [(_, _, left), (_, _, right)] = self.joined_tiles(window, index, side)?;
        Some((index, side, f64::from(left) / f64::from(left + right)))
    }

    pub fn hover_expansion(&mut self, location: Point<f64, Logical>) {
        self.expansion
            .dragged
            .take_if(|dragged| !dragged.window.alive());
        if self.layout_menu_open() {
            return;
        }
        self.drag_in_expansion(location);
        let now = self.start_time.elapsed();
        let split = self
            .expansion
            .dragged
            .as_ref()
            .and_then(|dragged| self.split_target(&dragged.window, location));
        if let Some(dragged) = &mut self.expansion.dragged {
            if let Some((index, side, _)) = dragged.split
                && split.is_none_or(|(next, ..)| next != index)
                && let Some(app) = self.desktops.get(index).and_then(full_screen_window)
            {
                self.expansion.ghost = Some(Ghost {
                    window: dragged.window.clone(),
                    app: app.clone(),
                    side,
                    since: now,
                    opacity: 1.0,
                });
            }
            dragged.split = split;
        }
        self.needs_redraw = true;
        let Some((point, output)) = self.on_strip(location) else {
            return;
        };
        let was_grown = self.expansion.strip.grown;
        let was_hovered = self.expansion.strip.hovered;
        let addable = self.new_desktop_index().is_some();
        self.expansion
            .strip
            .hover(point, self.desktops.len(), addable, output, now);
        let gap = match self.expansion.space_flight() {
            _ if self.expansion.dragged.is_some() && split.is_none() && addable => self
                .expansion
                .strip
                .gap_at(point, self.desktops.len(), output),
            Some((_, at)) if self.expansion.dragged.is_none() => Some(at),
            _ => None,
        };
        self.expansion.strip.hold_gap(gap, now);
        if self.expansion.dragged.is_some()
            || self.expansion.strip.moving.is_some()
            || self
                .expansion
                .strip
                .hovered
                .is_some_and(|index| !self.is_desktop(index) || self.heir(index).is_none())
        {
            self.expansion.strip.hovered = None;
        }
        if self.expansion.strip.hovered != was_hovered {
            self.delay_close(now);
        }
        if !was_grown && self.expansion.strip.grown {
            self.wake_desktops();
            self.rearrange_expansion();
        }
    }

    fn delay_close(&mut self, now: Duration) {
        let strip = &mut self.expansion.strip;
        strip.closable = false;
        strip.hovered_since = now;
        if strip.hovered.is_none() {
            return;
        }
        let delay = Duration::from_millis(design::SPACES_CLOSE_DELAY_MS);
        if let Err(error) =
            self.loop_handle
                .insert_source(Timer::from_duration(delay), move |_, _, state| {
                    let strip = &mut state.expansion.strip;
                    if strip.hovered_since == now {
                        strip.closable = true;
                        state.needs_redraw = true;
                    }
                    TimeoutAction::Drop
                })
        {
            tracing::error!(%error, "close timer failed");
        }
    }

    pub fn rearrange_expansion(&mut self) {
        self.expansion.display = identity(&self.output);
        self.expansion.clear_preview();
        self.expansion.frames.clear();
        self.arrange_expansion();
    }

    pub fn close_expansion(&mut self, picked: Option<Window>, time: InputTime) {
        let location = self.seat.get_pointer().unwrap().current_location();
        if let Some(flight) = self
            .expansion
            .dragged
            .take()
            .and_then(|dragged| self.take_off(dragged, location))
        {
            self.expansion.flight = Some(flight);
        }
        self.land_flight();
        if let Some(menu) = layout_menu(&layer_map_for_output(&self.output), &self.expansion) {
            dismiss_popups_of(menu.wl_surface());
        }
        self.expansion.menu_asked = false;
        self.expansion.ghost = None;
        self.expansion.pressed = false;
        self.expansion.drag_origin = None;
        self.expansion.strip.moving = None;
        self.expansion.clear_preview();
        self.aim_expansion(false);
        let serial = SERIAL_COUNTER.next_serial();
        match picked {
            Some(window) => self.focus_window(&window, serial),
            None => self.focus_top_window(serial),
        }
        self.move_pointer(location, time);
    }

    pub fn toggle_preview(&mut self) {
        if self.expansion.pressed
            || self.expansion.dragged.is_some()
            || self.expansion.flight.is_some()
        {
            return;
        }
        let now = self.start_time.elapsed();
        let location = self.seat.get_pointer().unwrap().current_location();
        let expansion = &mut self.expansion;
        let (mut from, mut velocity) = expansion.preview_at(now);
        if expansion.enlarged {
            expansion.enlarged = false;
        } else {
            let desktop = &self.desktops[expansion.desktop];
            let Some(output) = desktop.output_geometry(&self.output) else {
                return;
            };
            let Some((window, frame, slot)) = expansion
                .window_at(&self.desktops, location)
                .and_then(|(window, ..)| {
                    let frame = desktop.element_geometry(window)?;
                    let slot = expansion.slot_of(window)?;
                    Some((window, frame, slot))
                })
            else {
                return;
            };
            if expansion.previewed.as_ref() != Some(window) {
                (from, velocity) = (0.0, 0.0);
            }
            let (loc, scale) = expansion.aimed(slot, frame.loc.to_f64());
            let size = frame.size.to_f64();
            let target = preview(
                expansion.area(output),
                Rectangle::new(frame.loc.to_f64(), size),
                Rectangle::new(loc, size.upscale(scale)),
            );
            expansion.previewed = Some(window.clone());
            expansion.preview_target = target;
            expansion.enlarged = true;
        }
        expansion.previewing.motion = Some(Motion::new(from, velocity, now));
        self.needs_redraw = true;
    }

    pub fn pick_in_expansion(&mut self, time: InputTime) {
        self.land_flight();
        let location = self.seat.get_pointer().unwrap().current_location();
        if self.expansion.strip.moving.is_some() {
            let moved = self.on_strip(location).and_then(|(point, output)| {
                self.expansion
                    .strip
                    .moved(point, self.desktops.len(), output)
            });
            self.expansion.strip.moving = None;
            if let Some((from, to, _)) = moved {
                self.move_entry(from, to);
            }
            self.hover_expansion(location);
            return;
        }
        let hit = self.strip_hit(location);
        if let Some(dragged) = self.expansion.dragged.take() {
            self.drop_window(dragged, location, hit);
            self.hover_expansion(location);
            self.needs_redraw = true;
            return;
        }
        match hit {
            Some(Hit::Thumbnail(index)) => {
                self.go_to_desktop(index, time);
                if !self.seat.get_keyboard().unwrap().modifier_state().alt {
                    self.close_expansion(None, time);
                }
            }
            Some(Hit::Layout(index)) => self.open_layout_menu(index),
            Some(Hit::Add) => {
                self.add_desktop();
                self.needs_redraw = true;
            }
            Some(Hit::Close(index)) => {
                if let Some(heir) = self.heir(index) {
                    self.remove_entry(index, heir);
                }
                self.hover_expansion(location);
                self.needs_redraw = true;
            }
            Some(Hit::Bar) => {}
            None if self.shell_under(location).is_none()
                && self
                    .on_strip(location)
                    .is_some_and(|(point, _)| self.expansion.strip.beside_dock(point)) => {}
            None => self.close_expansion(
                self.expansion
                    .window_at(&self.desktops, location)
                    .map(|(window, ..)| window.clone()),
                time,
            ),
        }
    }

    fn take_off(&self, dragged: Dragged, location: Point<f64, Logical>) -> Option<Flight> {
        let frame = self.desktops[self.expansion.desktop]
            .element_geometry(&dragged.window)
            .filter(|_| dragged.window.alive())?;
        Some(Flight {
            from: self.expansion.held_drawn(&dragged, frame.size, location),
            size: frame.size,
            window: dragged.window,
            landing: Landing::Slot,
            flown: Spring::new(0.0, 0.0, self.start_time.elapsed()),
        })
    }

    fn drop_window(&mut self, dragged: Dragged, location: Point<f64, Logical>, hit: Option<Hit>) {
        let Some(mut flight) = self.take_off(dragged, location) else {
            return;
        };
        let landing = if let Some((index, side, left)) = self.split_target(&flight.window, location)
        {
            Landing::Split(self.desktops[index].id(), side, left)
        } else {
            match hit {
                Some(Hit::Thumbnail(index) | Hit::Layout(index))
                    if index != self.expansion.desktop && self.is_desktop(index) =>
                {
                    Landing::Desktop(self.desktops[index].id())
                }
                Some(Hit::Add) => self.add_desktop_for_drop(),
                Some(Hit::Bar) => {
                    let at = self
                        .on_strip(location)
                        .and_then(|(point, output)| {
                            self.expansion
                                .strip
                                .gap_at(point, self.desktops.len(), output)
                        })
                        .unwrap_or(self.expansion.desktop + 1);
                    let toplevel = flight.window.toplevel().unwrap();
                    self.request_full_screen(toplevel);
                    if toplevel.with_pending_state(|state| asks_full_screen(&state.states)) {
                        Landing::FullScreen(at)
                    } else {
                        Landing::Slot
                    }
                }
                _ => Landing::Slot,
            }
        };
        flight.landing = landing;
        self.expansion.flight = Some(flight);
    }

    pub fn fly_to_space(&mut self, index: usize) {
        let id = self.desktops[index].id();
        let now = self.start_time.elapsed();
        let Some(flight) = self.expansion.flight.as_mut().filter(|flight| {
            matches!(flight.landing, Landing::FullScreen(_))
                && self.desktops[index]
                    .elements()
                    .any(|window| *window == flight.window)
        }) else {
            return;
        };
        if let Some(frame) = self.desktops[index].element_geometry(&flight.window) {
            flight.from.1 *= f64::from(flight.size.w) / f64::from(frame.size.w.max(1));
            flight.size = frame.size;
        }
        flight.landing = Landing::Desktop(id);
        flight.flown = Spring::new(0.0, 0.0, now);
        self.needs_redraw = true;
    }

    fn add_desktop_for_drop(&mut self) -> Landing {
        self.add_desktop().map_or(Landing::Slot, |index| {
            Landing::Desktop(self.desktops[index].id())
        })
    }

    pub fn arrange_expansion(&mut self) {
        if !self.expansion.open {
            return;
        }
        let Some(work) = self.work_area() else {
            return;
        };
        let hidden_dock = self.hidden_dock();
        let beside_dock = |output: &Output, work: Rectangle<i32, Logical>| match &hidden_dock {
            Some((holder, room)) if holder == output => work - *room,
            _ => work,
        };
        let work = beside_dock(&self.output, work);
        let current = self.current_on(&self.output);
        let desktop = &self.desktops[current];
        let Some(output) = self.output_geometry() else {
            return;
        };
        let room = work.loc.x - output.loc.x;
        let behind = match room > self.screen_frame.width() {
            true => room,
            false => 0,
        };
        let sliding = self.view(&self.output).slide.is_some();
        let (others, elsewhere): (Vec<Output>, Vec<Output>) = self
            .outputs()
            .filter(|other| **other != self.output && self.mirror_source(other).is_none())
            .cloned()
            .partition(|other| self.current_on(other) == current);
        let elsewhere: Vec<_> = elsewhere.iter().map(output_geometry).collect();
        let expansion = &mut self.expansion;
        let reflowed = expansion.work != work || expansion.elsewhere != elsewhere;
        expansion.work = work;
        expansion.strip.behind = f64::from(behind);
        expansion.elsewhere = elsewhere;
        let settling = expansion.desktop == current || !sliding;
        expansion.desktop = current;
        if !reflowed
            && laid_out(desktop, expansion.app.as_ref(), &expansion.elsewhere)
                .map(|(_, frame)| frame.to_f64())
                .eq(expansion.frames.iter().copied())
        {
            return;
        }
        expansion.clear_preview();
        expansion.frames.clear();
        expansion.frames.extend(
            laid_out(desktop, expansion.app.as_ref(), &expansion.elsewhere)
                .map(|(_, frame)| frame.to_f64()),
        );
        let spot = |display: &Output, screen, area| {
            Some(Spot {
                screen,
                area,
                work: self.work_area_of(display)?,
                layout: self.layout_on(display),
            })
        };
        let spots: Vec<_> = iter::once(spot(&self.output, output, self.expansion.area(output)))
            .chain(others.iter().map(|other| {
                let screen = desktop.output_geometry(other)?;
                let work = beside_dock(other, self.work_area_of(other)?);
                spot(other, screen, area_within(screen, work, Size::default()))
            }))
            .flatten()
            .collect();
        let edge = f64::from(self.tiled_edge_gap());
        let expansion = &mut self.expansion;
        expansion.ribbons.clear();
        let homes: Vec<usize> = laid_out(desktop, expansion.app.as_ref(), &expansion.elsewhere)
            .map(|(window, frame)| {
                let seen_from = screen_of(window).unwrap_or(frame).to_f64();
                home(seen_from, spots.iter().map(|spot| spot.screen))
            })
            .collect();
        let parents: Vec<Option<usize>> =
            laid_out(desktop, expansion.app.as_ref(), &expansion.elsewhere)
                .map(|(sheet, _)| {
                    let parent = sheet_parent(sheet)?;
                    laid_out(desktop, expansion.app.as_ref(), &expansion.elsewhere)
                        .position(|(window, _)| *window.toplevel().unwrap().wl_surface() == parent)
                })
                .collect();
        let mut placed = vec![(Rectangle::default(), 1.0); homes.len()];
        let windows: Vec<&Window> = laid_out(desktop, expansion.app.as_ref(), &expansion.elsewhere)
            .map(|(window, _)| window)
            .collect();
        for (index, spot) in spots.iter().enumerate() {
            let (homed, mut frames): (Vec<usize>, Vec<_>) = homes
                .iter()
                .zip(&expansion.frames)
                .enumerate()
                .filter(|(at, (home, _))| **home == index && parents[*at].is_none())
                .map(|(at, (_, frame))| (at, *frame))
                .unzip();
            let (area, work, slots) = (spot.area, spot.work.to_f64(), &mut expansion.slots);
            let tiled = |at: usize| arranged(windows[homed[at]]);
            let first = (0..homed.len()).find(|at| tiled(*at));
            let scale = match (&expansion.app, spot.layout, first) {
                (Some(_), ..) => grid(area, &frames, slots),
                (None, SpaceLayout::Ribbon, Some(first)) => {
                    let (scale, wider) = ribbon(area, (work, edge), &mut frames, tiled, slots);
                    let seen = (windows[homed[first]].clone(), spot.work);
                    expansion.ribbons.extend(wider.then_some(seen));
                    scale
                }
                (None, layout, Some(_)) if side_by_side(layout) && (0..homed.len()).all(tiled) => {
                    to_scale(area, work, &frames, slots)
                }
                _ => arrange(area, &frames, slots, &mut expansion.pushes),
            };
            for (at, slot) in homed.into_iter().zip(&expansion.slots) {
                placed[at] = (*slot, scale);
            }
        }
        for sheet in 0..placed.len() {
            let window = iter::successors(Some(sheet), |window| parents[*window])
                .last()
                .unwrap_or(sheet);
            if window != sheet {
                let (slot, scale) = placed[window];
                let frames = &expansion.frames;
                let loc = sheets::beside(slot.loc, scale, frames[window].loc, frames[sheet].loc);
                placed[sheet] = (Rectangle::new(loc, slot.size), scale);
            }
        }
        if settling {
            expansion.unsettle(&self.desktops, self.start_time.elapsed());
        }
        let before_growth = !expansion.strip.grown;
        for (((window, frame), (slot, scale)), parent) in
            laid_out(desktop, expansion.app.as_ref(), &expansion.elsewhere)
                .zip(placed)
                .zip(parents)
        {
            let kept = window.user_data().get_or_insert(|| Slot {
                loc: Cell::new((slot.loc, scale)),
                before_growth: Cell::new((slot.loc, scale)),
                off_slot: Cell::default(),
                home: Cell::default(),
                opening: Cell::default(),
                attached: Cell::default(),
            });
            kept.attached.set(parent.is_some());
            let was = expansion.drawn(window, frame);
            let arranged_before = kept.opening.replace(expansion.openings) == expansion.openings;
            kept.loc.set((slot.loc, scale));
            if before_growth {
                kept.before_growth.set((slot.loc, scale));
            }
            if arranged_before && settling {
                expansion.settle_from(kept, frame.loc.to_f64(), was);
            }
        }
        self.needs_redraw = true;
    }

    pub fn forget_expansion_app(&mut self, toplevel: &ToplevelSurface) {
        let Some(app) = self
            .expansion
            .app
            .as_ref()
            .filter(|app| app.toplevel() == Some(toplevel))
        else {
            return;
        };
        let sibling = self.desktops[self.expansion.desktop]
            .elements()
            .find(|window| *window != app && window.alive() && of_app(window, Some(app)))
            .cloned();
        if sibling.is_some() {
            self.expansion.app = sibling;
        } else if self.expansion.open {
            self.close_expansion(None, InputTime::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn show_desktop_pushes_a_window_past_the_screen_edge_nearest_its_centre_along_the_display_shape()
     {
        let screen = Rectangle::new(Point::from((0, 0)), Size::from((1600, 1000)));
        let at = |x, y| Rectangle::new(Point::from((x, y)), Size::from((400, 300)));
        assert_eq!(pushed_out(at(1000, 350), screen), Point::from((600.0, 0.0)));
        assert_eq!(pushed_out(at(100, 350), screen), Point::from((-500.0, 0.0)));
        assert_eq!(pushed_out(at(600, 50), screen), Point::from((0.0, -350.0)));
        assert_eq!(pushed_out(at(600, 650), screen), Point::from((0.0, 350.0)));
        assert_eq!(pushed_out(at(1100, 600), screen), Point::from((500.0, 0.0)));
    }

    #[test]
    fn a_held_window_shrinks_linearly_with_the_pointers_rise_to_the_floor_at_the_strips_bottom_and_never_past_its_start_scale()
     {
        const EDGE: f64 = design::SPACES_STRIP_EXPANDED_HEIGHT as f64;
        let floor = 2400.0 * DRAG_FLOOR_SCALE;
        for (start_y, y, width) in [
            (840.0, 1200.0, 1020.0),
            (840.0, 840.0, 1020.0),
            (840.0, 800.0, 972.0),
            (840.0, 600.0, 728.0),
            (840.0, 400.0, 486.0),
            (840.0, 200.0, 242.0),
            (840.0, EDGE, floor),
            (840.0, -10.0, floor),
            (EDGE - 20.0, EDGE - 40.0, floor),
            (EDGE - 20.0, EDGE - 10.0, 1020.0),
        ] {
            let drawn = 2400.0 * held_scale(y, start_y, EDGE, 1020.0 / 2400.0);
            assert!((drawn - width).abs() < 1.5, "{start_y} {y} {drawn}");
        }
    }
}
