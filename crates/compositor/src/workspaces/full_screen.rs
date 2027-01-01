use std::cell::{Cell, RefCell};
use std::sync::atomic::Ordering;
use std::time::Duration;

use config::MAX_DESKTOPS;
use smithay::backend::input::InputTime;
use smithay::desktop::Space;
use smithay::output::Output;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State as ToplevelState;
use smithay::utils::{IsAlive, Logical, Point, Rectangle, SERIAL_COUNTER, Serial, Size};
use smithay::wayland::shell::xdg::{ToplevelStateSet, ToplevelSurface};

use crate::displays::output_geometry;
use crate::effects::{app_id, with_text};
use crate::protocols::focus::{follows_focus, places_own_bar};
use crate::spring::{REDUCED_MOTION, Spring};
use crate::state::State;
use crate::windows::frame::Window;
use crate::windows::mosaic::{concealed, seated};
use crate::windows::placement::placed;
use crate::windows::sheet::{center_sheets, sheet_root};
use crate::windows::stage::off_stage;
use crate::windows::tiling::{filled, fits, fixed_width, forget_size, size_limits};
use crate::windows::window_grab::{Drag, send_if_all_acked};
use crate::workspaces::desktops::{Direction, Slide, after_insertion, move_window, suspend};
use crate::workspaces::expansion::of_app;

const OMEGA: f64 = design::FULL_SCREEN_OMEGA as f64;
const DAMPING: f64 = design::FULL_SCREEN_DAMPING as f64;
const BROWSERS: [&str; 19] = [
    "firefox",
    "firefox-esr",
    "firefox-devedition",
    "firefox-nightly",
    "org.mozilla.firefox",
    "librewolf",
    "floorp",
    "zen",
    "waterfox",
    "chromium-browser",
    "chromium",
    "org.chromium.Chromium",
    "google-chrome",
    "brave-browser",
    "brave-origin-beta",
    "com.brave.Browser",
    "microsoft-edge",
    "vivaldi-stable",
    "opera",
];
const TILED: [ToplevelState; 4] = [
    ToplevelState::TiledLeft,
    ToplevelState::TiledRight,
    ToplevelState::TiledTop,
    ToplevelState::TiledBottom,
];

#[derive(Clone, Copy, PartialEq)]
pub enum Pace {
    FullScreen,
    Tile,
    Zoom { started: Duration, length: Duration },
}

pub struct Growth {
    pub window: Window,
    from: Rectangle<f64, Logical>,
    pub progress: Spring,
    pub pace: Pace,
}

fn sine(progress: f64) -> f64 {
    (1.0 - (std::f64::consts::PI * progress).cos()) / 2.0
}

pub fn zoom_length(from: Rectangle<i32, Logical>, to: Rectangle<i32, Logical>) -> Duration {
    let travel = [
        to.loc.x - from.loc.x,
        to.loc.y - from.loc.y,
        to.size.w - from.size.w,
        to.size.h - from.size.h,
    ]
    .into_iter()
    .map(i32::unsigned_abs)
    .max()
    .unwrap_or(0) as f32;
    let seconds =
        design::WINDOW_ZOOM_SECONDS_PER_LOG * (travel / design::WINDOW_ZOOM_LOG_STEP).ln_1p();
    Duration::from_secs_f32(seconds.min(design::WINDOW_ZOOM_LONGEST_S))
}

impl Growth {
    pub fn drawn(&self, to: Rectangle<f64, Logical>) -> Rectangle<f64, Logical> {
        mixed(self.from, to, self.progress.value)
    }
}

pub fn roundness(full_screen: bool, grown: Option<f64>) -> f32 {
    let grown = grown.map_or(1.0, |grown| grown.clamp(0.0, 1.0)) as f32;
    if full_screen { 1.0 - grown } else { grown }
}

fn mixed(
    from: Rectangle<f64, Logical>,
    to: Rectangle<f64, Logical>,
    progress: f64,
) -> Rectangle<f64, Logical> {
    let mix = |from: f64, to: f64| from + (to - from) * progress;
    Rectangle::new(
        (mix(from.loc.x, to.loc.x), mix(from.loc.y, to.loc.y)).into(),
        (mix(from.size.w, to.size.w), mix(from.size.h, to.size.h)).into(),
    )
}

pub fn cover(
    drawn: Rectangle<f64, Logical>,
    buffer: Size<i32, Logical>,
) -> (Rectangle<i32, Logical>, f64) {
    let buffer = buffer.to_f64();
    let factor = (drawn.size.w / buffer.w).max(drawn.size.h / buffer.h);
    (
        Rectangle::new(
            drawn.loc.to_i32_round(),
            drawn.size.downscale(factor).to_i32_round(),
        ),
        factor,
    )
}

#[derive(Default)]
struct FullScreen {
    entered: Cell<bool>,
    frame: Cell<Option<Rectangle<i32, Logical>>>,
    client_size: Cell<Option<Size<i32, Logical>>>,
    side: Cell<Option<Direction>>,
    origin: Cell<usize>,
    display: RefCell<Option<Output>>,
}

fn marker(window: &Window) -> &FullScreen {
    window.user_data().get_or_insert(FullScreen::default)
}

pub fn is_full_screen(window: &Window) -> bool {
    window
        .user_data()
        .get::<FullScreen>()
        .is_some_and(|marker| marker.entered.get())
}

fn side(window: &Window) -> Option<Direction> {
    window
        .user_data()
        .get::<FullScreen>()
        .and_then(|marker| marker.side.get())
}

pub fn fills_screen(window: &Window) -> bool {
    is_full_screen(window) && side(window).is_none()
}

pub fn split_windows(entry: &Space<Window>) -> Option<(&Window, &Window)> {
    let tile = |wanted| {
        entry
            .elements()
            .find(|window| is_full_screen(window) && side(window) == Some(wanted))
    };
    tile(Direction::Left).zip(tile(Direction::Right))
}

pub fn waiting(window: &Window) -> bool {
    side(window).is_some() && !is_full_screen(window)
}

fn waiting_partner<'a>(entry: &'a Space<Window>, window: &Window) -> Option<&'a Window> {
    entry
        .elements()
        .find(|other| *other != window && waiting(other))
}

fn keeps_bar(states: &ToplevelStateSet) -> bool {
    states.contains(ToplevelState::TiledTop) && !states.contains(ToplevelState::TiledLeft)
}

fn asks_split(states: &ToplevelStateSet) -> bool {
    let fills = [ToplevelState::Fullscreen, ToplevelState::Maximized];
    states.contains(ToplevelState::TiledLeft) && fills.iter().any(|fill| states.contains(*fill))
}

fn acked_split(window: &Window) -> bool {
    let toplevel = window.toplevel().unwrap();
    toplevel.with_committed_state(|state| state.is_some_and(|state| asks_split(&state.states)))
}

pub fn asks_full_screen(states: &ToplevelStateSet) -> bool {
    states.contains(ToplevelState::Fullscreen) || keeps_bar(states)
}

pub fn entering_full_screen(window: &Window) -> bool {
    let toplevel = window.toplevel().unwrap();
    !is_full_screen(window)
        && !waiting(window)
        && toplevel.with_pending_state(|state| asks_full_screen(&state.states))
}

fn clear_full_screen(states: &mut ToplevelStateSet, filled: bool) {
    if states.contains(ToplevelState::TiledTop) && !filled {
        states.unset(ToplevelState::Maximized);
    }
    states.unset(ToplevelState::Fullscreen);
    set_tiled(states, false);
}

pub fn set_tiled(states: &mut ToplevelStateSet, tiled: bool) -> bool {
    TILED.iter().fold(false, |changed, edge| {
        changed
            | match tiled {
                true => states.set(*edge),
                false => states.unset(*edge),
            }
    })
}

pub fn is_browser(window: &Window) -> bool {
    let surface = window.toplevel().unwrap().wl_surface();
    window.draws_own_bar() && with_text(surface, app_id, |id| BROWSERS.contains(&id)) == Some(true)
}

pub fn borrows_bar(window: &Window, beside_browser: bool) -> bool {
    let toplevel = window.toplevel().unwrap();
    if is_browser(window) {
        return !committed(toplevel, ToplevelState::Fullscreen);
    }
    let surface = toplevel.wl_surface();
    beside_browser && window.draws_own_bar() && (!follows_focus(surface) || places_own_bar(surface))
}

fn hides_its_bar_in_full_screen(window: &Window) -> bool {
    window.draws_own_bar()
        && !is_browser(window)
        && !follows_focus(window.toplevel().unwrap().wl_surface())
}

fn fill_screen(states: &mut ToplevelStateSet, keep_bar: bool, keep_tabs: bool) {
    if !keep_tabs {
        states.set(ToplevelState::Fullscreen);
    }
    if keep_bar || keep_tabs {
        states.set(ToplevelState::Maximized);
        states.set(ToplevelState::TiledTop);
    }
}

pub fn show_own_bar(window: &Window, shown: bool) {
    if !is_full_screen(window) || !hides_its_bar_in_full_screen(window) {
        return;
    }
    let toplevel = window.toplevel().unwrap();
    toplevel.with_pending_state(|state| {
        if state.states.contains(ToplevelState::TiledTop) {
            match shown {
                true => {
                    state.states.unset(ToplevelState::Fullscreen);
                    state.states.set(ToplevelState::Maximized)
                }
                false => state.states.set(ToplevelState::Fullscreen),
            };
        }
    });
    toplevel.send_pending_configure();
}

fn send_back(toplevel: &ToplevelSurface, saved: Option<Size<i32, Logical>>, filled: bool) {
    toplevel.with_pending_state(|state| {
        clear_full_screen(&mut state.states, filled);
        state.states.unset(ToplevelState::Resizing);
        state.size = saved;
    });
    if toplevel.is_initial_configure_sent() {
        toplevel.send_configure();
    }
}

fn split_widths(
    width: i32,
    wanted: i32,
    left: (i32, i32),
    right: (i32, i32),
) -> Option<(i32, i32)> {
    let room = width - design::SPLIT_DIVIDER_WIDTH;
    let widest = |max: i32| if max == 0 { i32::MAX } else { max };
    let narrowest = |min: i32| min.max(design::SPLIT_MIN_TILE);
    let lowest = narrowest(left.0).max(room - widest(right.1));
    let highest = widest(left.1).min(room - narrowest(right.0));
    (lowest <= highest).then(|| {
        let left = wanted.clamp(lowest, highest);
        (left, room - left)
    })
}

fn width_limits(window: &Window) -> (i32, i32) {
    let (min, max) = size_limits(window);
    (min.w, max.w)
}

fn split_tiles<'a>(
    left_window: &'a Window,
    right_window: &'a Window,
    wanted: i32,
    output: Size<i32, Logical>,
) -> Option<[(&'a Window, Direction, i32); 2]> {
    if fixed_width(left_window) || fixed_width(right_window) {
        return None;
    }
    let (left, right) = split_widths(
        output.w,
        wanted,
        width_limits(left_window),
        width_limits(right_window),
    )?;
    let tiles = [
        (left_window, Direction::Left, left),
        (right_window, Direction::Right, right),
    ];
    tiles
        .iter()
        .all(|(window, _, width)| fits(window, (*width, output.h).into()))
        .then_some(tiles)
}

pub fn divider(
    entry: &Space<Window>,
    output: Rectangle<i32, Logical>,
) -> Option<(&Window, Rectangle<i32, Logical>)> {
    let (left, right) = split_windows(entry)?;
    let left_tile = entry.element_geometry(left)?;
    let x = left_tile.loc.x + left_tile.size.w;
    let right_x = entry.element_geometry(right)?.loc.x;
    Some((
        left,
        Rectangle::new(
            (x, output.loc.y).into(),
            ((right_x - x).max(0), output.size.h).into(),
        ),
    ))
}

pub fn double_click(
    last: Option<(InputTime, Point<f64, Logical>)>,
    time: InputTime,
    location: Point<f64, Logical>,
) -> bool {
    let rule = ctdesign::TITLEBAR_DOUBLE_CLICK;
    last.is_some_and(|(last_time, last_location)| {
        let moved = location - last_location;
        time.millis().wrapping_sub(last_time.millis()) <= rule.interval_ms
            && moved.x.hypot(moved.y) <= rule.slop
    })
}

pub fn full_screen_window(entry: &Space<Window>) -> Option<&Window> {
    entry.elements().find(|window| is_full_screen(window))
}

pub fn in_view(entry: &Space<Window>, output: &Output, main: &Output, separate: bool) -> bool {
    !separate
        || full_screen_window(entry).is_none_or(|window| {
            let display = marker(window).display.borrow();
            display
                .as_ref()
                .filter(|_| side(window).is_none())
                .unwrap_or(main)
                == output
        })
}

pub fn forget_display(entries: &[Space<Window>], gone: &Output) {
    for window in entries.iter().flat_map(Space::elements) {
        if let Some(marker) = window.user_data().get::<FullScreen>() {
            marker
                .display
                .borrow_mut()
                .take_if(|display| display == gone);
        }
    }
}

pub fn desktop_of(entries: &[Space<Window>], index: usize) -> Option<u32> {
    let is_desktop = |index: usize| {
        entries
            .get(index)
            .is_some_and(|entry| full_screen_window(entry).is_none())
    };
    is_desktop(index).then(|| desktop_number(index, is_desktop) as u32)
}

pub fn reindex_origins(entries: &[Space<Window>], index_after: impl Fn(usize) -> usize) {
    for window in entries
        .iter()
        .flat_map(Space::elements)
        .filter(|window| is_full_screen(window))
    {
        let origin = &marker(window).origin;
        origin.set(index_after(origin.get()));
    }
}

fn same_app(window: &Window, other: &Window) -> bool {
    let (toplevel, other_toplevel) = (window.toplevel().unwrap(), other.toplevel().unwrap());
    toplevel.client() == other_toplevel.client()
        || toplevel.parent().as_ref() == Some(other_toplevel.wl_surface())
        || of_app(window, Some(other))
}

fn nearest_desktop(
    index: usize,
    count: usize,
    is_desktop: impl Fn(usize) -> bool,
) -> Option<usize> {
    (0..index)
        .rev()
        .chain(index + 1..count)
        .find(|&other| is_desktop(other))
}

pub fn desktop_number(index: usize, is_desktop: impl Fn(usize) -> bool) -> usize {
    (0..index).filter(|&other| is_desktop(other)).count() + 1
}

pub fn nth_desktop(
    number: usize,
    count: usize,
    is_desktop: impl Fn(usize) -> bool,
) -> Option<usize> {
    (0..count)
        .filter(|&index| is_desktop(index))
        .nth(number.checked_sub(1)?)
}

fn abandon_split(window: &Window) {
    marker(window).side.set(None);
    send_back(
        window.toplevel().unwrap(),
        marker(window).client_size.get(),
        filled(window),
    );
}

fn tile(window: &Window, side: Direction, width: i32, height: i32) {
    marker(window).side.set(Some(side));
    let toplevel = window.toplevel().unwrap();
    let keep_tabs = is_browser(window);
    toplevel.with_pending_state(|state| {
        clear_full_screen(&mut state.states, filled(window));
        state.states.set(match keep_tabs {
            true => ToplevelState::Maximized,
            false => ToplevelState::Fullscreen,
        });
        for tiled in TILED {
            state.states.set(tiled);
        }
        state.size = Some((width, height).into());
    });
    if toplevel.is_initial_configure_sent() {
        toplevel.send_configure();
    }
}

fn drop_target(entry: &Space<Window>) -> Option<&Window> {
    full_screen_window(entry)
        .filter(|window| side(window).is_some() && split_windows(entry).is_none())
}

fn committed(toplevel: &ToplevelSurface, wanted: ToplevelState) -> bool {
    toplevel.with_committed_state(|state| state.is_some_and(|state| state.states.contains(wanted)))
}

impl State {
    pub fn is_desktop(&self, index: usize) -> bool {
        full_screen_window(&self.desktops[index]).is_none()
    }

    pub fn heir(&self, index: usize) -> Option<usize> {
        nearest_desktop(index, self.desktops.len(), |other| self.is_desktop(other))
    }

    pub fn origin_of(&self, entry: usize) -> usize {
        full_screen_window(&self.desktops[entry])
            .map_or(entry, |window| marker(window).origin.get())
    }

    pub fn new_desktop_index(&self) -> Option<usize> {
        let count = self.desktops.len();
        (count < MAX_DESKTOPS).then_some(count)
    }

    pub fn request_full_screen(&mut self, toplevel: &ToplevelSurface) {
        if self
            .window_for_surface(toplevel.wl_surface())
            .is_some_and(fixed_width)
        {
            return;
        }
        self.enter_from(toplevel, true);
    }

    pub fn app_requests_full_screen(&mut self, toplevel: &ToplevelSurface) {
        let window = self.window_for_surface(toplevel.wl_surface());
        let filled = window.is_some_and(filled);
        if window.is_some_and(is_full_screen) {
            let browser = window.is_some_and(is_browser);
            toplevel.with_pending_state(|state| {
                if browser {
                    state.states.set(ToplevelState::Fullscreen);
                } else if keeps_bar(&state.states) {
                    clear_full_screen(&mut state.states, filled);
                    state.states.set(ToplevelState::Fullscreen);
                }
            });
        }
        self.enter_from(toplevel, false);
    }

    pub fn app_leaves_full_screen(&mut self, toplevel: &ToplevelSurface) {
        let browser = self
            .window_for_surface(toplevel.wl_surface())
            .is_some_and(|window| is_full_screen(window) && is_browser(window));
        let returns_to_tabs = browser
            && toplevel.with_pending_state(|state| {
                state.states.contains(ToplevelState::TiledTop)
                    && state.states.unset(ToplevelState::Fullscreen)
            });
        if returns_to_tabs {
            toplevel.send_configure();
        } else {
            self.request_leave_full_screen(toplevel);
        }
    }

    fn enter_from(&mut self, toplevel: &ToplevelSurface, keeps_bar: bool) {
        if let Some(window) = self
            .window_for_surface(toplevel.wl_surface())
            .filter(|window| !is_full_screen(window))
            .cloned()
            && self.desktops.len() < MAX_DESKTOPS
        {
            let display = self.window_output(&window);
            let output = output_geometry(&display);
            marker(&window).display.replace(Some(display));
            if waiting(&window) {
                self.cancel_splits();
            } else {
                self.remember_frame(&window);
            }
            let keep_bar = keeps_bar && hides_its_bar_in_full_screen(&window);
            let keep_tabs = keeps_bar && is_browser(&window);
            toplevel.with_pending_state(|state| {
                set_tiled(&mut state.states, false);
                fill_screen(&mut state.states, keep_bar, keep_tabs);
                state.size = Some(output.size);
            });
        }
        if toplevel.is_initial_configure_sent() {
            toplevel.send_configure();
        }
    }

    fn remember_frame(&self, window: &Window) {
        let frame = self
            .desktops
            .iter()
            .find_map(|entry| entry.element_geometry(window))
            .filter(|_| placed(window));
        marker(window).frame.set(frame);
        marker(window)
            .client_size
            .set(frame.map(|_| window.client_geometry().size));
    }

    fn cancel_splits(&self) -> bool {
        let mut cancelled = false;
        for window in self
            .desktops
            .iter()
            .flat_map(Space::elements)
            .filter(|window| waiting(window))
        {
            abandon_split(window);
            cancelled = true;
        }
        for target in self.desktops.iter().filter_map(drop_target) {
            self.promote(target);
            cancelled = true;
        }
        cancelled
    }

    pub fn request_split(&mut self, side: Direction) {
        if self.cancel_splits() {
            return;
        }
        let entry = self.current_on(&self.output);
        let current = &self.desktops[entry];
        let Some(output) = self.output_geometry() else {
            return;
        };
        let live = current.elements().rev().filter(|window| {
            window.alive()
                && window.toplevel().unwrap().parent().is_none()
                && self.on_display(window, &self.output)
        });
        let mut live: Vec<Window> = live.cloned().collect();
        live.sort_by_key(concealed);
        let [front, other, ..] = &live[..] else {
            return;
        };
        let (left_window, right_window) = side.left_right(front.clone(), other.clone());
        let halves = (output.size.w - design::SPLIT_DIVIDER_WIDTH) / 2;
        let Some(tiles) = split_tiles(&left_window, &right_window, halves, output.size)
            .filter(|_| !off_stage(front) && self.is_desktop(entry))
            .filter(|_| self.desktops.len() < MAX_DESKTOPS)
        else {
            return;
        };
        for (window, side, width) in tiles {
            self.remember_frame(window);
            tile(window, side, width, output.size.h);
        }
    }

    pub fn joined_tiles<'a>(
        &'a self,
        window: &'a Window,
        entry: usize,
        side: Direction,
    ) -> Option<[(&'a Window, Direction, i32); 2]> {
        let space = &self.desktops[entry];
        let output = self.output_geometry()?;
        let full = full_screen_window(space).filter(|_| {
            space.elements().count() == 1 && window.toplevel().unwrap().parent().is_none()
        })?;
        let width = window.geometry().size.w;
        let (left_window, right_window) = side.left_right(window, full);
        let (wanted, _) =
            side.left_right(width, output.size.w - design::SPLIT_DIVIDER_WIDTH - width);
        split_tiles(left_window, right_window, wanted, output.size)
    }

    pub fn split_with(&self, window: &Window, entry: usize, side: Direction) {
        let (Some(output), Some(tiles)) = (
            self.output_geometry(),
            self.joined_tiles(window, entry, side),
        ) else {
            return;
        };
        self.cancel_splits();
        self.remember_frame(window);
        for (window, side, width) in tiles {
            tile(window, side, width, output.size.h);
        }
    }

    pub fn press_divider(&mut self, button: u32, time: InputTime, serial: Serial) {
        let pointer = self.seat.get_pointer().unwrap();
        let location = pointer.current_location();
        let current = &self.desktops[self.current_on(&self.output)];
        let Some(output) = self.output_geometry() else {
            return;
        };
        let Some((left, _)) =
            divider(current, output).filter(|(_, area)| area.to_f64().contains(location))
        else {
            return;
        };
        let left = left.clone();
        if double_click(self.last_press.take(), time, location) {
            self.resize_split(
                &left,
                (output.size.w - design::SPLIT_DIVIDER_WIDTH) / 2,
                false,
            );
            return;
        }
        self.last_press = Some((time, location));
        let initial_width = left
            .toplevel()
            .unwrap()
            .with_pending_state(|state| state.size)
            .map_or(left.geometry().size.w, |size| size.w);
        let drag = Drag::Divider {
            initial_width,
            width: initial_width,
        };
        self.grab_window(left, drag, button, serial);
    }

    pub fn resize_split(&self, left: &Window, wanted: i32, resizing: bool) {
        let Some(output) = self.output_geometry() else {
            return;
        };
        let Some((left, right)) = self
            .desktops
            .iter()
            .filter_map(split_windows)
            .find(|(tile, _)| *tile == left)
        else {
            return;
        };
        let Some((left_width, right_width)) = split_widths(
            output.size.w,
            wanted,
            width_limits(left),
            width_limits(right),
        ) else {
            return;
        };
        for (window, width) in [(left, left_width), (right, right_width)] {
            let toplevel = window.toplevel().unwrap();
            toplevel.with_pending_state(|state| {
                if resizing {
                    state.states.set(ToplevelState::Resizing);
                } else {
                    state.states.unset(ToplevelState::Resizing);
                }
                state.size = Some((width, output.size.h).into());
            });
            send_if_all_acked(toplevel);
        }
    }

    pub fn toggle_full_screen(&mut self) {
        let active = self.active_output();
        let desktop = &self.desktops[self.current_on(&active)];
        let Some(window) = desktop
            .elements()
            .rev()
            .find(|window| {
                window.panel().is_none() && !off_stage(window) && self.on_display(window, &active)
            })
            .map(|main| sheet_root(desktop, main))
            .cloned()
        else {
            return;
        };
        let toplevel = window.toplevel().unwrap();
        if is_full_screen(&window) {
            self.request_leave_full_screen(toplevel);
        } else {
            self.request_full_screen(toplevel);
        }
    }

    pub fn request_leave_full_screen(&mut self, toplevel: &ToplevelSurface) {
        let window = self.window_for_surface(toplevel.wl_surface());
        if window.is_some_and(waiting) {
            self.cancel_splits();
            return;
        }
        if window.is_some_and(|window| {
            seated(window) && !is_full_screen(window) && !entering_full_screen(window)
        }) {
            toplevel.send_configure();
            return;
        }
        let filled = window.is_some_and(filled);
        let saved = match window.filter(|window| is_full_screen(window)) {
            Some(window) => marker(window).client_size.get(),
            None => toplevel.with_pending_state(|state| {
                state.size.filter(|_| !asks_full_screen(&state.states))
            }),
        };
        send_back(toplevel, saved, filled);
    }

    pub fn reconcile_full_screen(&mut self, window: &Window) {
        let Some(own) = self.entry_holding(window) else {
            return;
        };
        let toplevel = window.toplevel().unwrap();
        let full_screen = toplevel.with_committed_state(|state| {
            state.is_some_and(|state| asks_full_screen(&state.states))
        });
        let tiled = acked_split(window);
        match (is_full_screen(window), side(window)) {
            (false, None) if full_screen => self.enter_full_screen(window, own),
            (false, Some(_)) if tiled => self.join_split(window, own),
            (true, _) if full_screen || tiled => {
                self.place_in_space(window, own);
                self.drop_title_bars();
                send_if_all_acked(toplevel);
                if tiled && drop_target(&self.desktops[own]).is_some() {
                    self.join_drop(own);
                }
            }
            (true, _) => {
                self.leave_full_screen(window, own);
                if self
                    .leaving_to_close
                    .take_if(|leaving| leaving == window)
                    .is_some()
                {
                    self.close_window(window);
                }
            }
            _ => {}
        }
    }

    pub fn growth_from(&self, window: &Window) -> Option<Rectangle<f64, Logical>> {
        self.growth
            .iter()
            .find(|growth| growth.window == *window)
            .zip(
                self.desktops
                    .iter()
                    .find_map(|entry| entry.element_geometry(window)),
            )
            .map(|(growth, geometry)| growth.drawn(geometry.to_f64()))
    }

    pub fn grow(&mut self, window: &Window, from: Option<Rectangle<f64, Logical>>, pace: Pace) {
        if let Some(from) = from
            && self.expansion.progress.value <= 0.0
            && self.shows(window)
        {
            self.growth.retain(|growth| growth.window != *window);
            self.growth.push(Growth {
                window: window.clone(),
                from,
                progress: Spring::new(0.0, 0.0, self.start_time.elapsed()),
                pace,
            });
        }
    }

    pub fn advance_growth(&mut self, now: Duration) {
        let longest_side = f64::from(
            self.output
                .current_mode()
                .map_or(0, |mode| mode.size.w.max(mode.size.h)),
        );
        for growth in &mut self.growth {
            let moving = match growth.pace {
                Pace::Zoom { started, length } => {
                    let elapsed = now.saturating_sub(started);
                    let done = elapsed >= length || REDUCED_MOTION.load(Ordering::Relaxed);
                    growth.progress.value = match done {
                        true => 1.0,
                        false => sine(elapsed.as_secs_f64() / length.as_secs_f64()),
                    };
                    if done {
                        growth.progress.motion = None;
                    }
                    !done
                }
                Pace::Tile => {
                    let (omega, damping) = (design::TILE_OMEGA, design::TILE_DAMPING);
                    growth
                        .progress
                        .advance(omega.into(), damping.into(), 1.0, now, longest_side)
                        == Some(true)
                }
                Pace::FullScreen => {
                    growth
                        .progress
                        .advance(OMEGA, DAMPING, 1.0, now, longest_side)
                        == Some(true)
                }
            };
            self.needs_redraw |= moving;
        }
        let sliding = self.sliding();
        self.growth
            .retain(|growth| growth.progress.moving() || sliding);
    }

    fn enter_full_screen(&mut self, window: &Window, own: usize) {
        if self.desktops.len() == MAX_DESKTOPS {
            self.request_leave_full_screen(window.toplevel().unwrap());
            return;
        }
        let from = self.growth_from(window).or_else(|| {
            marker(window)
                .frame
                .get()
                .filter(|_| self.shown(own))
                .map(Rectangle::to_f64)
        });
        let index = self
            .expansion
            .space_index(window)
            .filter(|at| *at <= self.desktops.len())
            .unwrap_or(own + 1);
        self.open_space(std::slice::from_ref(window), own, index);
        self.grow(window, from, Pace::FullScreen);
    }

    fn join_split(&mut self, window: &Window, own: usize) {
        let Some(partner) = waiting_partner(&self.desktops[own], window).cloned() else {
            match self
                .desktops
                .iter()
                .position(|entry| drop_target(entry).is_some())
            {
                Some(target) => self.join_drop(target),
                None => abandon_split(window),
            }
            return;
        };
        if !acked_split(&partner) {
            return;
        }
        if self.desktops.len() == MAX_DESKTOPS {
            abandon_split(window);
            abandon_split(&partner);
            return;
        }
        let entry = &self.desktops[own];
        let depth = |one: &Window| entry.elements().position(|other| other == one);
        let pair = if depth(window) < depth(&partner) {
            [window.clone(), partner]
        } else {
            [partner, window.clone()]
        };
        self.open_space(&pair, own, own + 1);
    }

    fn join_drop(&mut self, target: usize) {
        let Some((own, window)) = self.desktops.iter().enumerate().find_map(|(own, entry)| {
            entry
                .elements()
                .find(|window| waiting(window))
                .map(|window| (own, window.clone()))
        }) else {
            return;
        };
        if !acked_split(&window) || !drop_target(&self.desktops[target]).is_some_and(acked_split) {
            return;
        }
        marker(&window).entered.set(true);
        self.toplevels_changed = true;
        marker(&window).origin.set(self.origin_of(own));
        let [from, to] = self.desktops.get_disjoint_mut([own, target]).unwrap();
        move_window(&window, from, to);
        self.place_in_space(&window, target);
        self.rearrange_expansion();
    }

    fn open_space(&mut self, windows: &[Window], own: usize, index: usize) {
        let mut entry = Space::default();
        let origin = self.origin_of(own);
        for window in windows {
            self.bring_on(window, false);
            marker(window).entered.set(true);
            self.toplevels_changed = true;
            marker(window).origin.set(origin);
            move_window(window, &mut self.desktops[own], &mut entry);
        }
        self.desktops.insert(index, entry);
        self.reindex(|other| after_insertion(index, other));
        self.expansion.dragged = None;
        self.expansion.strip.opening = None;
        for window in windows {
            self.place_in_space(window, index);
        }
        let time = InputTime::now();
        let pointer = self.seat.get_pointer().unwrap();
        pointer.unset_grab(self, SERIAL_COUNTER.next_serial(), time);
        if self.expansion.open {
            self.wake_desktops();
            self.fly_to_space(index);
        } else {
            let display = self.full_screen_display(&windows[0]);
            self.show_desktop(&display, index, time);
        }
        self.rearrange_expansion();
    }

    pub fn keep_out_of_full_screen(&mut self, window: &Window) {
        let Some(own) = self.entry_holding(window) else {
            return;
        };
        if self.is_desktop(own)
            || self.desktops[own]
                .elements()
                .any(|app| is_full_screen(app) && same_app(window, app))
        {
            return;
        }
        let Some(first) = nth_desktop(1, self.desktops.len(), |index| self.is_desktop(index))
        else {
            return;
        };
        let display = self.entry_output(own);
        let launched = !self
            .desktops
            .iter()
            .flat_map(Space::elements)
            .any(|other| other != window && same_app(other, window));
        let [from, to] = self.desktops.get_disjoint_mut([own, first]).unwrap();
        move_window(window, from, to);
        if self.expansion.open {
            return;
        }
        if first != self.current_on(&display) {
            if launched {
                self.show_desktop(&display, first, InputTime::now());
                return;
            }
            window.set_activated(false);
            suspend(window, &self.output);
        }
        self.focus_top_window(SERIAL_COUNTER.next_serial());
    }

    pub fn full_screen_display(&self, window: &Window) -> Output {
        let display = marker(window).display.borrow().clone();
        display
            .filter(|display| side(window).is_none() && self.outputs().any(|live| live == display))
            .unwrap_or_else(|| self.output.clone())
    }

    fn place_in_space(&mut self, window: &Window, index: usize) {
        let output = output_geometry(&self.full_screen_display(window));
        let free = output.size - window.geometry().size;
        let x = match side(window) {
            None => free.w / 2,
            Some(Direction::Left) => 0,
            Some(Direction::Right) => free.w,
        };
        self.desktops[index].relocate_element(window, output.loc + Point::from((x, free.h / 2)));
        center_sheets(&mut self.desktops[index], window);
    }

    fn promote(&self, partner: &Window) {
        marker(partner).side.set(None);
        let Some(output) = self.output_geometry() else {
            return;
        };
        let toplevel = partner.toplevel().unwrap();
        let keep_bar = hides_its_bar_in_full_screen(partner);
        let keep_tabs = is_browser(partner);
        toplevel.with_pending_state(|state| {
            clear_full_screen(&mut state.states, filled(partner));
            fill_screen(&mut state.states, keep_bar, keep_tabs);
            state.states.unset(ToplevelState::Resizing);
            state.size = Some(output.size);
        });
        toplevel.send_configure();
    }

    fn leave_split(&mut self, window: &Window, partner: &Window, own: usize) {
        let origin = marker(window).origin.get();
        let display = self.entry_output(own);
        self.promote(partner);
        marker(window).entered.set(false);
        self.toplevels_changed = true;
        marker(window).side.set(None);
        forget_size(window.toplevel().unwrap());
        let location = marker(window)
            .frame
            .get()
            .map(|frame| frame.loc)
            .or_else(|| self.desktops[own].element_location(window))
            .unwrap_or_default();
        let [from, to] = self.desktops.get_disjoint_mut([own, origin]).unwrap();
        move_window(window, from, to);
        to.relocate_element(window, location);
        center_sheets(to, window);
        if own == self.current_on(&display) {
            self.show_desktop(&display, origin, InputTime::now());
        }
        self.rearrange_expansion();
    }

    fn leave_full_screen(&mut self, window: &Window, own: usize) {
        window.reveal_bar(false, false);
        let partner = self.desktops[own]
            .elements()
            .find(|other| *other != window && is_full_screen(other))
            .cloned();
        if let Some(partner) = partner {
            self.leave_split(window, &partner, own);
            return;
        }
        let display = self.full_screen_display(window);
        let was_current = own == self.current_on(&display);
        let vacated = self.rank(&display, own);
        let from = self
            .growth_from(window)
            .or_else(|| Some(output_geometry(&self.full_screen_display(window)).to_f64()))
            .filter(|_| was_current);
        let now = self.start_time.elapsed();
        let row = self.strip(&display, now);
        marker(window).entered.set(false);
        self.toplevels_changed = true;
        forget_size(window.toplevel().unwrap());
        if let Some(frame) = marker(window).frame.get() {
            self.desktops[own].relocate_element(window, frame.loc);
            center_sheets(&mut self.desktops[own], window);
        }
        if marker(window).side.take().is_some() {
            self.cancel_splits();
        }
        self.remove_entry(own, marker(window).origin.get());
        if was_current && self.rank(&display, self.current_on(&display)) + 1 == vacated {
            self.view_mut(&display).slide = Some(Slide::new(row, now, None, Some(vacated)));
        }
        self.grow(window, from, Pace::FullScreen);
    }

    pub fn forget_full_screen(&mut self, toplevel: &ToplevelSurface) {
        self.growth
            .retain(|growth| growth.window.toplevel() != Some(toplevel));
        let Some((index, window)) = self.desktops.iter().enumerate().find_map(|(index, entry)| {
            entry
                .elements()
                .find(|window| window.toplevel() == Some(toplevel))
                .map(|window| (index, window.clone()))
        }) else {
            return;
        };
        if !is_full_screen(&window) {
            if marker(&window).side.take().is_some() {
                self.cancel_splits();
            }
            return;
        }
        self.desktops[index].unmap_elem(&window);
        self.by_surface
            .remove(window.toplevel().unwrap().wl_surface());
        match full_screen_window(&self.desktops[index]).cloned() {
            Some(partner) => self.promote(&partner),
            None => {
                self.remove_entry(index, marker(&window).origin.get());
                if side(&window).is_some() {
                    self.cancel_splits();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: [bool; 5] = [true, false, true, false, false];

    #[test]
    fn leaving_full_screen_unmaximizes_only_what_full_screen_maximized() {
        for filled in [false, true] {
            let mut states = ToplevelStateSet::default();
            states.set(ToplevelState::Maximized);
            states.set(ToplevelState::TiledTop);
            assert!(asks_full_screen(&states));
            clear_full_screen(&mut states, filled);
            assert!(!asks_full_screen(&states));
            assert_eq!(states.contains(ToplevelState::Maximized), filled);
        }
    }

    #[test]
    fn four_tiled_edges_are_half_of_split_view_only_with_full_screen_or_maximized() {
        let mut states = ToplevelStateSet::default();
        set_tiled(&mut states, true);
        assert!(!asks_split(&states) && !asks_full_screen(&states));
        for fill in [ToplevelState::Fullscreen, ToplevelState::Maximized] {
            states.set(fill);
            assert!(asks_split(&states));
            states.unset(fill);
        }
    }

    #[test]
    fn corners_round_off_with_the_growth_into_full_screen_and_back_and_snap_without_one() {
        assert_eq!(roundness(true, None), 0.0);
        assert_eq!(roundness(false, None), 1.0);
        assert_eq!(roundness(true, Some(0.0)), 1.0);
        assert_eq!(roundness(true, Some(0.25)), 0.75);
        assert_eq!(roundness(true, Some(1.02)), 0.0);
        assert_eq!(roundness(false, Some(0.0)), 0.0);
        assert_eq!(roundness(false, Some(0.75)), 0.75);
    }

    #[test]
    fn a_growing_window_covers_the_rectangle_mixed_between_its_ends_keeping_its_aspect() {
        let frame = Rectangle::new((100.0, 50.0).into(), (800.0, 600.0).into());
        let display = Rectangle::from_size((1280.0, 800.0).into());
        assert_eq!(
            cover(mixed(frame, display, 0.0), (1280, 800).into()),
            (Rectangle::new((100, 50).into(), (1067, 800).into()), 0.75)
        );
        assert_eq!(
            cover(mixed(frame, display, 0.5), (1280, 800).into()),
            (Rectangle::new((50, 25).into(), (1189, 800).into()), 0.875)
        );
        assert_eq!(
            cover(mixed(frame, display, 1.0), (1280, 800).into()),
            (display.to_i32_round(), 1.0)
        );
    }

    #[test]
    fn the_tiles_share_what_the_divider_leaves_and_neither_is_narrower_than_the_minimum_or_its_window_allows_nor_wider_than_its_maximum()
     {
        let divider = design::SPLIT_DIVIDER_WIDTH;
        let minimum = design::SPLIT_MIN_TILE;
        let free = (0, 0);
        assert_eq!(split_widths(2560, 1474, free, free), Some((1474, 1074)));
        assert_eq!(
            split_widths(2560, -50, free, free),
            Some((minimum, 2560 - divider - minimum))
        );
        assert_eq!(
            split_widths(2560, 5000, free, free),
            Some((2560 - divider - minimum, minimum))
        );
        assert_eq!(split_widths(2560, 100, (300, 0), free), Some((300, 2248)));
        assert_eq!(
            split_widths(2560, 1274, free, (0, 1000)),
            Some((1548, 1000))
        );
        assert_eq!(split_widths(2560, 1274, (2000, 0), (600, 0)), None);
        assert_eq!(
            split_widths(2 * minimum + divider, 0, free, free),
            Some((minimum, minimum))
        );
        assert_eq!(split_widths(2 * minimum + divider - 1, 0, free, free), None);
    }

    #[test]
    fn the_nearest_desktop_is_looked_for_left_first_then_right_and_never_is_the_entry_itself() {
        let is_desktop = |index: usize| ROW[index];
        assert_eq!(nearest_desktop(1, 5, is_desktop), Some(0));
        assert_eq!(nearest_desktop(4, 5, is_desktop), Some(2));
        assert_eq!(nearest_desktop(0, 5, is_desktop), Some(2));
        assert_eq!(nearest_desktop(0, 1, |_| true), None);
    }

    #[test]
    fn the_desktop_with_a_number_is_the_entry_that_number_names_and_spaces_have_none() {
        let is_desktop = |index: usize| ROW[index];
        assert_eq!(nth_desktop(1, 5, is_desktop), Some(0));
        assert_eq!(nth_desktop(2, 5, is_desktop), Some(2));
        assert_eq!(nth_desktop(3, 5, is_desktop), None);
        assert_eq!(nth_desktop(0, 5, is_desktop), None);
        for index in [0, 2] {
            assert_eq!(
                nth_desktop(desktop_number(index, is_desktop), 5, is_desktop),
                Some(index)
            );
        }
    }
}
