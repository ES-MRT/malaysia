use std::time::Duration;

use smithay::backend::input::InputTime;
use smithay::desktop::space::SpaceElement;
use smithay::desktop::{PopupManager, Space, layer_map_for_output};
use smithay::output::Output;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State as ToplevelState;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{IsAlive, Logical, Point, Rectangle, SERIAL_COUNTER, Serial};

use crate::capture::transformed_size;
use crate::displays::{display_at, map_outputs, output_geometry, unmap_outputs};
use crate::effects::screen_frame::framed;
use crate::frames::{Frames, monotonic_now};
use crate::protocols::window_style::Panel;
use crate::spring::{Motion, Spring};
use crate::state::State;
use crate::windows::frame::Window;
use crate::windows::mosaic::{self, concealed, front_to_back, pinned, tucked};
use crate::windows::sheet::modal_child;
use crate::windows::stage::off_stage;
use crate::windows::tiling::keep_own_size;
use crate::windows::window_grab::{Drag, WindowGrab};
use crate::workspaces::full_screen::{
    full_screen_window, in_view, is_full_screen, reindex_origins,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Direction {
    Left,
    Right,
}

impl Direction {
    pub fn left_right<T>(self, this: T, other: T) -> (T, T) {
        match self {
            Direction::Left => (this, other),
            Direction::Right => (other, this),
        }
    }
}

pub struct Slide {
    pub position: Spring,
    pub carried: Option<Window>,
    pub vacated: Option<usize>,
}

impl Slide {
    pub fn new(
        (from, velocity): (f64, f64),
        now: Duration,
        carried: Option<Window>,
        vacated: Option<usize>,
    ) -> Slide {
        Slide {
            position: Spring::new(from, velocity, now),
            carried,
            vacated,
        }
    }
}

#[derive(Default)]
pub struct View {
    pub current: usize,
    pub slide: Option<Slide>,
}

const OMEGA: f64 = design::DESKTOP_SWITCH_OMEGA as f64;
const DAMPING: f64 = design::DESKTOP_SWITCH_DAMPING as f64;

pub fn gap(scale: f64) -> i32 {
    (f64::from(design::DESKTOP_GAP) * scale).round() as i32
}

pub fn stride(length: i32, scale: f64) -> i32 {
    length + gap(scale)
}

pub fn gap_start(position: f64, length: i32, scale: f64) -> Option<i32> {
    let gap = gap(scale);
    let next = position.floor() as usize + 1;
    let start = desktop_start(next, position, stride(length, scale)) - gap;
    (start + gap > 0 && start < length).then_some(start)
}

pub fn desktop_start(index: usize, position: f64, stride: i32) -> i32 {
    ((index as f64 - position) * f64::from(stride)).round() as i32
}

#[derive(Clone, Copy)]
pub struct Sight<'a> {
    pub desktops: &'a [Space<Window>],
    pub frames: &'a [Frames],
    pub mirrors: &'a [(Output, Output)],
    pub main: &'a Output,
    pub separate: bool,
}

impl<'a> Sight<'a> {
    pub fn home(&self, window: &Window, frame: Rectangle<i32, Logical>) -> &'a Output {
        let centre = (frame.loc + frame.size.downscale(2)).to_f64();
        mosaic::display_of(window, self.frames, self.mirrors)
            .or_else(|| display_at(self.frames, self.mirrors, centre))
            .unwrap_or(self.main)
    }

    fn current_on(&self, output: &Output) -> Option<usize> {
        let mut frames = self.frames.iter();
        let shown = frames.find(|frames| frames.output == *output)?;
        Some(shown.view.current)
    }

    pub fn seen(
        self,
        output: &'a Output,
        current: usize,
    ) -> impl Iterator<Item = (&'a Window, Rectangle<i32, Logical>)> {
        let desktop = &self.desktops[current];
        let own = front_to_back(desktop).filter_map(move |window| {
            let geometry = desktop.element_geometry(window)?;
            let shown = self.shows_on(output, window, geometry)
                || self.crosses_onto(output, current, window, geometry);
            (shown && !tucked(window) && !off_stage(window)).then_some((window, geometry))
        });
        let crossing = self.crossing(output);
        crossing
            .map(|(_, window, geometry)| (window, geometry))
            .chain(own)
    }

    pub fn shows_on(
        &self,
        output: &Output,
        window: &Window,
        frame: Rectangle<i32, Logical>,
    ) -> bool {
        !self.separate && !pinned(window) || self.home(window, frame) == output
    }

    pub fn crosses_onto(
        &self,
        output: &Output,
        entry: usize,
        window: &Window,
        frame: Rectangle<i32, Logical>,
    ) -> bool {
        let home = self.home(window, frame);
        self.separate
            && !pinned(window)
            && home != output
            && frame.overlaps(output_geometry(output))
            && self.current_on(home) == Some(entry)
            && self
                .current_on(output)
                .is_some_and(|current| full_screen_window(&self.desktops[current]).is_none())
    }

    pub fn crossing(
        self,
        output: &'a Output,
    ) -> impl Iterator<Item = (usize, &'a Window, Rectangle<i32, Logical>)> {
        let current = self.current_on(output);
        let others = self.desktops.iter().enumerate();
        others
            .filter(move |(entry, _)| self.separate && Some(*entry) != current)
            .flat_map(move |(entry, desktop)| {
                desktop.elements().rev().filter_map(move |window| {
                    let geometry = desktop.element_geometry(window)?;
                    self.crosses_onto(output, entry, window, geometry)
                        .then_some((entry, window, geometry))
                })
            })
    }
}

pub fn suspend(window: &Window, output: &Output) {
    let toplevel = window.toplevel().unwrap();
    toplevel.with_pending_state(|state| {
        state.states.set(ToplevelState::Suspended);
    });
    send_changed_state(window);
    window.send_frame(output, monotonic_now(), Some(Duration::ZERO), |_, _| None);
}

pub fn send_changed_state(window: &Window) {
    let toplevel = window.toplevel().unwrap();
    if toplevel.is_initial_configure_sent() {
        keep_own_size(window);
        toplevel.send_pending_configure();
    }
}

pub fn move_window(window: &Window, from: &mut Space<Window>, to: &mut Space<Window>) {
    let location = from.element_location(window).unwrap();
    from.unmap_elem(window);
    to.map_element(window.clone(), location, false);
    while let Some(sheet) = modal_child(from, window) {
        move_window(&sheet, from, to);
    }
}

pub fn dismiss_popups_of(root: &WlSurface) {
    for (popup, _) in PopupManager::popups_for_surface(root) {
        let _ = PopupManager::dismiss_popup(root, &popup);
    }
}

fn switch_target(
    direction: Direction,
    current: usize,
    count: usize,
    in_view: impl Fn(&usize) -> bool,
) -> Option<usize> {
    match direction {
        Direction::Left => (0..current).rev().find(in_view),
        Direction::Right => (current + 1..count).find(in_view),
    }
}

fn after_removal(removed: usize, index: usize) -> usize {
    index - usize::from(index > removed)
}

pub fn after_insertion(at: usize, index: usize) -> usize {
    index + usize::from(index >= at)
}

fn beside(current: usize, entry: usize) -> usize {
    match entry > current {
        true => current + 1,
        false => current - 1,
    }
}

pub fn moved_index(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        to
    } else {
        after_insertion(to, after_removal(from, index))
    }
}

pub(crate) fn wake(desktop: &mut Space<Window>, frames: &[Frames]) {
    map_outputs(desktop, frames);
    for window in desktop.elements().filter(|window| !tucked(window)) {
        window.toplevel().unwrap().with_pending_state(|state| {
            state.states.unset(ToplevelState::Suspended);
        });
        send_changed_state(window);
    }
}

impl State {
    pub fn view_index(&self, output: &Output) -> usize {
        let shown = match self.dock.separate_spaces {
            true => self.mirror_source(output).unwrap_or(output),
            false => &self.output,
        };
        self.frames_index(shown)
            .or_else(|| self.frames_index(&self.output))
            .unwrap_or(0)
    }

    pub fn view(&self, output: &Output) -> &View {
        &self.frames[self.view_index(output)].view
    }

    pub fn view_mut(&mut self, output: &Output) -> &mut View {
        let index = self.view_index(output);
        &mut self.frames[index].view
    }

    pub fn sight(&self) -> Sight<'_> {
        Sight {
            desktops: &self.desktops,
            frames: &self.frames,
            mirrors: &self.mirrors,
            main: &self.output,
            separate: self.dock.separate_spaces,
        }
    }

    pub fn view_is(&self, output: &Output, other: &Output) -> bool {
        self.view_index(output) == self.view_index(other)
    }

    pub fn views(&self) -> impl Iterator<Item = &View> {
        self.outputs().map(|output| self.view(output))
    }

    pub fn current_on(&self, output: &Output) -> usize {
        self.view(output).current
    }

    pub fn pointed_current(&self) -> usize {
        self.current_on(self.pointed_output())
    }

    pub fn shown(&self, entry: usize) -> bool {
        self.views().any(|view| view.current == entry)
    }

    pub fn sliding(&self) -> bool {
        self.views().any(|view| view.slide.is_some())
    }

    pub fn in_view(&self, output: &Output, entry: usize) -> bool {
        let scene = self.mirror_source(output).unwrap_or(output);
        let separate = self.dock.separate_spaces;
        in_view(&self.desktops[entry], scene, &self.output, separate)
    }

    pub fn rank(&self, output: &Output, entry: usize) -> usize {
        (0..entry)
            .filter(|other| self.in_view(output, *other))
            .count()
    }

    pub fn at_rank(&self, output: &Output, rank: usize) -> Option<usize> {
        (0..self.desktops.len())
            .filter(|entry| self.in_view(output, *entry))
            .nth(rank)
    }

    pub fn entry_output(&self, entry: usize) -> Output {
        match full_screen_window(&self.desktops[entry]) {
            Some(window) if self.dock.separate_spaces => self.full_screen_display(window),
            _ => self.pointed_output().clone(),
        }
    }

    pub fn current_at(&self, location: Point<f64, Logical>) -> usize {
        self.current_on(self.output_at(location).unwrap_or(&self.output))
    }

    pub fn shown_entry_of(&self, window: &Window) -> Option<usize> {
        self.entry_holding(window)
            .filter(|entry| *entry == self.current_on(&self.window_output(window)))
    }

    pub fn shown_desktop_of(&self, window: &Window) -> Option<&Space<Window>> {
        self.shown_entry_of(window)
            .map(|entry| &self.desktops[entry])
    }

    pub fn shows(&self, window: &Window) -> bool {
        self.shown_entry_of(window).is_some()
    }

    pub fn window_under(
        &self,
        location: Point<f64, Logical>,
    ) -> Option<(&Window, Point<i32, Logical>)> {
        let output = self.output_at(location).unwrap_or(&self.output);
        self.sight()
            .seen(output, self.current_on(output))
            .find_map(|(window, geometry)| {
                let drawn_at = geometry.loc - window.geometry().loc;
                window
                    .is_in_input_region(&(location - drawn_at.to_f64()))
                    .then_some((window, drawn_at))
            })
    }

    pub fn follow_display(&mut self, window: &Window) {
        let Some(from) = self.entry_holding(window) else {
            return;
        };
        let to = self.current_on(&self.window_output(window));
        if from == to || is_full_screen(window) {
            return;
        }
        let [source, target] = self.desktops.get_disjoint_mut([from, to]).unwrap();
        move_window(window, source, target);
        self.toplevels_changed = true;
        self.focus_window(window, SERIAL_COUNTER.next_serial());
    }

    pub fn on_display(&self, window: &Window, output: &Output) -> bool {
        !self.dock.separate_spaces || self.window_output(window) == *output
    }

    pub fn shown_windows(&self) -> impl Iterator<Item = &Window> {
        let entries = self
            .desktops
            .iter()
            .enumerate()
            .filter(|(entry, _)| self.shown(*entry));
        entries.flat_map(move |(entry, desktop)| {
            desktop.elements().filter(move |window| {
                !self.dock.separate_spaces || self.current_on(&self.window_output(window)) == entry
            })
        })
    }

    pub fn separate_spaces_changed(&mut self) {
        let current = self.current_on(&self.output);
        for frames in &mut self.frames {
            frames.view = View {
                current,
                slide: None,
            };
        }
        self.settle_views();
        self.rearrange_expansion();
        self.needs_redraw = true;
    }

    pub fn settle_views(&mut self) {
        for index in 0..self.frames.len() {
            let output = self.frames[index].output.clone();
            let current = self.frames[index].view.current;
            let own = (0..=current)
                .rev()
                .find(|entry| self.in_view(&output, *entry));
            if own != Some(current) {
                self.frames[index].view = View {
                    current: own.unwrap_or(0),
                    slide: None,
                };
            }
        }
        for index in 0..self.desktops.len() {
            if self.shown(index) {
                wake(&mut self.desktops[index], &self.frames);
            }
        }
        self.suspend_hidden_desktops();
    }

    pub fn strip(&self, output: &Output, now: Duration) -> (f64, f64) {
        let view = self.view(output);
        let target = self.rank(output, view.current) as f64;
        view.slide.as_ref().map_or((target, 0.0), |slide| {
            slide.position.at(OMEGA, DAMPING, target, now)
        })
    }

    pub fn slide_held(&self) -> bool {
        self.view(self.pointed_output())
            .slide
            .as_ref()
            .is_some_and(|slide| !slide.position.moving())
    }

    pub fn hold_slide(&mut self, position: f64) {
        let output = self.pointed_output().clone();
        let slide = self.view_mut(&output).slide.get_or_insert(Slide {
            position: Spring::default(),
            carried: None,
            vacated: None,
        });
        slide.position = Spring::resting(position);
        self.needs_redraw = true;
    }

    pub fn release_slide(&mut self, rank: usize, velocity: f64, time: InputTime) {
        let output = self.pointed_output().clone();
        let now = self.start_time.elapsed();
        let from = self.strip(&output, now).0;
        if let Some(target) = self.at_rank(&output, rank) {
            self.go_to_desktop_on(&output, target, time);
        }
        if let Some(slide) = &mut self.view_mut(&output).slide {
            slide.position.motion = Some(Motion::new(from, velocity, now));
        }
    }

    pub fn advance_slide(&mut self, now: Duration) {
        let mut settled = false;
        for index in 0..self.frames.len() {
            let output = self.frames[index].output.clone();
            let axis = self.expansion.strip.axis;
            let length = transformed_size(&output).map_or(0, |size| axis.length(size));
            let scale = output.current_scale().fractional_scale();
            let target = self.rank(&output, self.frames[index].view.current) as f64;
            let Some(moving) = self.frames[index].view.slide.as_mut().and_then(|slide| {
                let stride = f64::from(stride(length, scale));
                slide.position.advance(OMEGA, DAMPING, target, now, stride)
            }) else {
                continue;
            };
            if moving {
                self.needs_redraw = true;
            } else {
                self.frames[index].view.slide = None;
                settled = true;
            }
        }
        if settled && !self.expansion.strip.grown {
            self.suspend_hidden_desktops();
        }
    }

    pub fn suspend_hidden_desktops(&mut self) {
        if self.sliding() {
            return;
        }
        for index in 0..self.desktops.len() {
            let desktop = &self.desktops[index];
            if !self.shown(index) && desktop.outputs().next().is_some() {
                let recorded = |window: &&Window| self.recorded_windows().any(|one| one == *window);
                for window in desktop.elements().filter(|window| !recorded(window)) {
                    suspend(window, &self.output);
                }
                unmap_outputs(&mut self.desktops[index], &self.frames);
            }
        }
    }

    pub fn wake_desktops(&mut self) {
        for desktop in &mut self.desktops {
            wake(desktop, &self.frames);
        }
    }

    pub fn dismiss_popups(&self) {
        for window in self.shown_windows() {
            dismiss_popups_of(window.toplevel().unwrap().wl_surface());
        }
    }

    pub fn top_window_on(&self, output: &Output) -> Option<Window> {
        self.desktops[self.current_on(output)]
            .elements()
            .rev()
            .filter(|window| {
                window.alive()
                    && !off_stage(window)
                    && self.on_display(window, output)
                    && !window
                        .panel()
                        .is_some_and(|flags| flags.contains(Panel::KeyOnlyIfNeeded))
            })
            .min_by_key(|window| window.panel().is_some())
            .cloned()
    }

    pub fn top_window(&self) -> Option<Window> {
        self.top_window_on(&self.active_output())
    }

    pub fn output_geometry(&self) -> Option<Rectangle<i32, Logical>> {
        Some(output_geometry(&self.output))
    }

    pub fn work_area(&self) -> Option<Rectangle<i32, Logical>> {
        self.work_area_of(&self.output)
    }

    pub fn work_area_of(&self, output: &Output) -> Option<Rectangle<i32, Logical>> {
        let screen = output_geometry(output);
        let zone = layer_map_for_output(output).non_exclusive_zone();
        let free = Rectangle::new(screen.loc + zone.loc, zone.size);
        Some(framed(self.screen_frame.width(), screen, free))
    }

    pub fn active_output(&self) -> Output {
        let focus = self.seat.get_keyboard().unwrap().current_focus();
        let focused = focus.and_then(|surface| match self.window_for_surface(&surface) {
            Some(window) => Some(self.window_output(window)),
            None => self.layer_output(&surface),
        });
        focused.unwrap_or_else(|| self.pointed_output().clone())
    }

    pub fn pointed_output(&self) -> &Output {
        let pointer = self.seat.get_pointer().unwrap().current_location();
        self.output_at(pointer).unwrap_or(&self.output)
    }

    pub fn window_output(&self, window: &Window) -> Output {
        if let Some(display) = mosaic::display_of(window, &self.frames, &self.mirrors) {
            return display.clone();
        }
        let frame = self
            .desktops
            .iter()
            .find_map(|entry| entry.element_geometry(window));
        frame
            .and_then(|frame| {
                self.output_at(frame.loc.to_f64() + frame.size.to_f64().downscale(2.0))
            })
            .unwrap_or(&self.output)
            .clone()
    }

    pub fn switch_desktop(&mut self, direction: Direction, time: InputTime) {
        let output = self.pointed_output().clone();
        let current = self.current_on(&output);
        let in_view = |entry: &usize| self.in_view(&output, *entry);
        if let Some(target) = switch_target(direction, current, self.desktops.len(), in_view) {
            self.go_to_desktop_on(&output, target, time);
        }
    }

    pub fn go_to_desktop(&mut self, target: usize, time: InputTime) {
        self.go_to_desktop_on(&self.entry_output(target), target, time);
    }

    pub fn go_to_desktop_on(&mut self, output: &Output, target: usize, time: InputTime) {
        if target != self.current_on(output)
            && self.in_view(output, target)
            && self.expansion.dragged.is_none()
        {
            self.show_desktop(output, target, time);
            self.rearrange_expansion();
        }
    }

    pub fn add_desktop(&mut self) -> Option<usize> {
        let index = self.new_desktop_index()?;
        let mut desktop = Space::default();
        if self.expansion.strip.grown {
            map_outputs(&mut desktop, &self.frames);
        }
        self.desktops.insert(index, desktop);
        self.reindex(|other| after_insertion(index, other));
        self.expansion.strip.dock(index, self.start_time.elapsed());
        Some(index)
    }

    pub fn entry_holding(&self, window: &Window) -> Option<usize> {
        self.desktops
            .iter()
            .position(|entry| entry.element_location(window).is_some())
    }

    pub fn reindex(&mut self, index_after: impl Fn(usize) -> usize) {
        for frames in &mut self.frames {
            frames.view = View {
                current: index_after(frames.view.current),
                slide: None,
            };
        }
        self.expansion.desktop = index_after(self.expansion.desktop);
        self.expansion.strip.hovered = None;
        self.expansion.strip.moving = None;
        for (_, desktop, _) in &mut self.hidden_panels {
            *desktop = index_after(*desktop);
        }
        for minimized in &mut self.minimized {
            minimized.entry = index_after(minimized.entry);
        }
        for hidden in &mut self.hidden {
            hidden.entry = index_after(hidden.entry);
        }
        reindex_origins(&self.desktops, index_after);
    }

    pub fn bring_beside_current(&mut self, output: &Output, entry: usize) -> usize {
        let beside = beside(self.current_on(output), entry);
        if beside != entry {
            self.move_entry(entry, beside);
        }
        beside
    }

    pub fn move_entry(&mut self, from: usize, to: usize) {
        if from < to {
            self.desktops[from..=to].rotate_left(1);
        } else {
            self.desktops[to..=from].rotate_right(1);
        }
        self.reindex(|index| moved_index(index, from, to));
        self.rearrange_expansion();
    }

    pub fn remove_entry(&mut self, index: usize, heir: usize) {
        let mut removed = self.desktops.remove(index);
        let heir = after_removal(index, heir);
        loop {
            let Some(window) = removed.elements().next().cloned() else {
                break;
            };
            move_window(&window, &mut removed, &mut self.desktops[heir]);
        }
        self.reindex(|other| {
            if other == index {
                heir
            } else {
                after_removal(index, other)
            }
        });
        self.expansion
            .strip
            .remove(index, self.start_time.elapsed());
        for index in 0..self.desktops.len() {
            if self.shown(index) {
                wake(&mut self.desktops[index], &self.frames);
            }
        }
        if self.shown(heir) && !self.expansion.open {
            self.focus_top_window(SERIAL_COUNTER.next_serial());
        }
        if !self.expansion.strip.grown {
            self.suspend_hidden_desktops();
        }
        self.rearrange_expansion();
        self.needs_redraw = true;
    }

    pub fn focus_top_window(&mut self, serial: Serial) {
        self.focus_top_window_on(&self.active_output(), serial);
    }

    pub fn focus_top_window_on(&mut self, output: &Output, serial: Serial) {
        match self.top_window_on(output) {
            Some(window) => self.focus_window(&window, serial),
            None => self.clear_focus(serial),
        }
    }

    pub fn show_desktop(&mut self, output: &Output, target: usize, time: InputTime) {
        let current = self.current_on(output);
        let pointer = self.seat.get_pointer().unwrap();
        let carried = pointer
            .with_grab(|_, grab| {
                grab.downcast_ref::<WindowGrab>()
                    .filter(|grab| matches!(grab.drag, Drag::Move { .. }))
                    .map(|grab| grab.window.clone())
            })
            .flatten()
            .filter(|_| self.is_desktop(target))
            .and_then(|window| {
                let location = self.desktops[current].element_location(&window)?;
                Some((window, location))
            });
        let now = self.start_time.elapsed();
        self.view_mut(output).slide = Some(Slide::new(
            self.strip(output, now),
            now,
            carried.as_ref().map(|(window, _)| window.clone()),
            None,
        ));
        self.growth.clear();
        match &carried {
            Some((window, _)) => {
                self.desktops[current].unmap_elem(window);
                self.by_surface
                    .remove(window.toplevel().unwrap().wl_surface());
            }
            None => pointer.unset_grab(self, SERIAL_COUNTER.next_serial(), time),
        }
        let serial = SERIAL_COUNTER.next_serial();
        self.dismiss_popups();
        for window in self.desktops[current].elements() {
            if self.on_display(window, output) {
                window.set_activated(false);
                send_changed_state(window);
            }
        }
        map_outputs(&mut self.desktops[target], &self.frames);
        if let Some((window, location)) = carried {
            self.desktops[target].map_element(window.clone(), location, true);
            self.by_surface
                .insert(window.toplevel().unwrap().wl_surface().clone(), window);
        }
        let revealed = self.desktops[target].elements();
        for window in revealed.filter(|window| !concealed(window)) {
            window.toplevel().unwrap().with_pending_state(|state| {
                state.states.unset(ToplevelState::Suspended);
            });
        }
        self.view_mut(output).current = target;
        if !self.expansion.open {
            self.focus_top_window_on(output, serial);
        }
        for window in self.desktops[target].elements() {
            send_changed_state(window);
        }
        self.move_pointer(pointer.current_location(), time);
        self.needs_redraw = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_moves_one_desktop_and_stops_at_the_first_and_the_last() {
        let all = |_: &usize| true;
        assert_eq!(switch_target(Direction::Left, 0, 3, all), None);
        assert_eq!(switch_target(Direction::Left, 2, 3, all), Some(1));
        assert_eq!(switch_target(Direction::Right, 0, 2, all), Some(1));
        assert_eq!(switch_target(Direction::Right, 1, 2, all), None);
        assert_eq!(switch_target(Direction::Right, 0, 1, all), None);
    }

    #[test]
    fn a_switch_skips_the_spaces_of_other_displays() {
        let own = |entry: &usize| *entry != 1;
        assert_eq!(switch_target(Direction::Right, 0, 3, own), Some(2));
        assert_eq!(switch_target(Direction::Left, 2, 3, own), Some(0));
        assert_eq!(switch_target(Direction::Right, 0, 2, own), None);
    }

    #[test]
    fn a_recently_used_desktop_lands_beside_the_current_one_on_the_side_it_came_from() {
        assert_eq!(beside(1, 4), 2);
        assert_eq!(beside(3, 0), 2);
        assert_eq!(moved_index(1, 4, beside(1, 4)), 1);
        assert_eq!(moved_index(3, 0, beside(3, 0)), 3);
    }

    #[test]
    fn moving_an_entry_shifts_only_the_indexes_between_its_ends() {
        assert_eq!(moved_index(1, 1, 3), 3);
        assert_eq!(moved_index(2, 1, 3), 1);
        assert_eq!(moved_index(3, 1, 3), 2);
        assert_eq!(moved_index(0, 1, 3), 0);
        assert_eq!(moved_index(4, 1, 3), 4);
        assert_eq!(moved_index(3, 3, 1), 1);
        assert_eq!(moved_index(1, 3, 1), 2);
        assert_eq!(moved_index(2, 3, 1), 3);
        assert_eq!(moved_index(4, 3, 1), 4);
        assert_eq!(moved_index(2, 2, 2), 2);
    }

    #[test]
    fn the_next_desktop_starts_one_gap_past_the_output_edge() {
        assert_eq!(desktop_start(1, 0.0, stride(1280, 1.0)), 1280 + 64);
        assert_eq!(desktop_start(0, 1.0, stride(2560, 2.0)), -(2560 + 128));
        assert_eq!(desktop_start(1, 1.0, stride(2560, 2.0)), 0);
    }

    #[test]
    fn the_gap_sits_right_of_the_desktop_the_strip_is_on_and_is_absent_at_rest_and_left_of_the_first()
     {
        assert_eq!(gap_start(0.5, 1280, 1.0), Some(1280 + 64 - 672 - 64));
        assert_eq!(gap_start(0.0, 1280, 1.0), None);
        assert_eq!(gap_start(1.0, 1280, 1.0), None);
        assert_eq!(gap_start(-0.03, 1280, 1.0), None);
    }
}
