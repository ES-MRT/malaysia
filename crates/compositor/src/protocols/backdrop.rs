use std::cmp::Ordering;
use std::hash::{DefaultHasher, Hash, Hasher};

use smithay::desktop::{LayerMap, layer_map_for_output};
use smithay::output::Output;
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, DataInit, DisplayHandle, New, Resource};
use smithay::utils::{Logical, Point, Rectangle};
use smithay::wayland::{Dispatch2, GlobalDispatch2};

use limitless::server::backdrop::limitless_backdrop_v1::limitless_backdrop_manager_v1::{
    self, LimitlessBackdropManagerV1,
};
use limitless::server::backdrop::limitless_backdrop_v1::limitless_backdrop_v1::{
    self, LimitlessBackdropV1,
};

use crate::displays::output_geometry;
use crate::effects::{drop_drops, drop_pile, keep_drops, keep_pile};
use crate::layers::{dock_plate, is_dock};
use crate::protocols::sibling;
use crate::protocols::window_style::wallpaper_desktop;
use crate::state::{State, push_wallpapers};
use crate::wallpaper::wallpapers;
use crate::workspaces::full_screen::desktop_of;

pub const VERSION: u32 = 3;
const MOST_FRAMES: usize = 32;

const DOCK: i32 = 0;

type Frame = [i32; 5];

pub struct Backdrop;

struct Granted(bool);

struct Followed;

#[derive(Clone, Copy, Default, PartialEq)]
struct Frames {
    space: u32,
    count: usize,
    list: [Frame; MOST_FRAMES],
}

impl Frames {
    fn push(&mut self, id: i32, area: Rectangle<i32, Logical>) {
        if let Some(slot) = self.list.get_mut(self.count) {
            *slot = [id, area.loc.x, area.loc.y, area.size.w, area.size.h];
            self.count += 1;
        }
    }
}

fn beside(current: usize, position: f64, count: usize) -> usize {
    let next = match position.partial_cmp(&(current as f64)) {
        Some(Ordering::Greater) => current + 1,
        Some(Ordering::Less) => current.saturating_sub(1),
        _ => current,
    };
    next.min(count - 1)
}

fn window_id(surface: &WlSurface) -> i32 {
    let mut hasher = DefaultHasher::new();
    surface.id().hash(&mut hasher);
    hasher.finish() as i32 | 1
}

pub struct Follower {
    surface: WlSurface,
    resource: LimitlessBackdropV1,
    frames: Option<Frames>,
    pointer: Option<Point<i32, Logical>>,
}

impl GlobalDispatch2<LimitlessBackdropManagerV1, State> for Backdrop {
    fn bind(
        &self,
        _state: &mut State,
        _handle: &DisplayHandle,
        client: &Client,
        resource: New<LimitlessBackdropManagerV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        let granted = sibling::runs_sibling(client, "malaysia-wallpaper");
        data_init.init(resource, Granted(granted));
    }
}

impl Dispatch2<LimitlessBackdropManagerV1, State> for Granted {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        _resource: &LimitlessBackdropManagerV1,
        request: limitless_backdrop_manager_v1::Request,
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        if let limitless_backdrop_manager_v1::Request::GetBackdrop { id, surface } = request {
            let resource = data_init.init(id, Followed);
            if self.0 {
                state.backdrop_followers.push(Follower {
                    surface,
                    resource,
                    frames: None,
                    pointer: None,
                });
            }
        }
    }
}

impl Dispatch2<LimitlessBackdropV1, State> for Followed {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        resource: &LimitlessBackdropV1,
        request: limitless_backdrop_v1::Request,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        let (limitless_backdrop_v1::Request::Pile { frame, .. }
        | limitless_backdrop_v1::Request::Drops { frame, .. }) = request
        else {
            return;
        };
        let Some((surface, output)) = state.covered_surface(resource, frame) else {
            return;
        };
        match request {
            limitless_backdrop_v1::Request::Pile {
                cell, depth, cells, ..
            } => {
                let renderer = state.backend.renderer();
                _ = keep_pile(
                    renderer,
                    &surface,
                    (resource.id(), output),
                    (cell, depth),
                    &cells,
                )
                .inspect_err(|error| tracing::warn!(%error, "a pile is not drawn"));
            }
            limitless_backdrop_v1::Request::Drops {
                rained_on, drops, ..
            } => {
                keep_drops(&surface, (resource.id(), output), rained_on != 0, &drops);
            }
            _ => {}
        }
        state.needs_redraw = true;
    }

    fn destroyed(&self, state: &mut State, _client: ClientId, resource: &LimitlessBackdropV1) {
        state
            .backdrop_followers
            .retain(|follower| follower.resource != *resource);
        for surface in state.by_surface.keys() {
            drop_pile(surface, &resource.id());
            drop_drops(surface, &resource.id());
        }
        for output in state.outputs() {
            for dock in layer_map_for_output(output).layers().filter(|l| is_dock(l)) {
                drop_pile(dock.wl_surface(), &resource.id());
            }
        }
        state.needs_redraw = true;
    }
}

impl State {
    fn covered_surface(
        &self,
        teller: &LimitlessBackdropV1,
        frame: i32,
    ) -> Option<(WlSurface, Output)> {
        let follower = self
            .backdrop_followers
            .iter()
            .find(|follower| follower.resource == *teller)?;
        let output = self.layer_output(&follower.surface)?;
        if frame == DOCK {
            let layers = layer_map_for_output(&output);
            let dock = layers.layers().find(|layer| is_dock(layer))?;
            let dock = dock.wl_surface().clone();
            drop(layers);
            return Some((dock, output));
        }
        self.by_surface
            .keys()
            .find(|surface| window_id(surface) == frame)
            .map(|surface| (surface.clone(), output))
    }

    pub fn send_backdrop(&mut self, output: &Output) {
        if !self.sliding() {
            self.backdrop_pictures.clear();
        }
        if self.backdrop_followers.is_empty() {
            return;
        }
        let index = self.facing_desktop(output);
        let area = output_geometry(output);
        let covered = self.lock.locked() || self.edits_lock();
        let in_place = !covered && self.windows_in_place();
        let number = desktop_of(&self.desktops, index);
        if in_place && (number.is_none() || !self.growth.is_empty()) {
            return;
        }
        self.keep_backdrop(number, output);
        let location = self.seat.get_pointer().unwrap().current_location();
        let pointer = location.to_i32_round() - area.loc;
        let shown = number.filter(|_| in_place);
        let mut followers = std::mem::take(&mut self.backdrop_followers);
        let docked = self.dock_output() == *output;
        let layers = layer_map_for_output(output);
        for follower in &mut followers {
            if !layers
                .layers()
                .any(|layer| *layer.wl_surface() == follower.surface)
            {
                continue;
            }
            let own = wallpaper_desktop(&follower.surface);
            if !covered && own != 0 && Some(own) != number {
                continue;
            }
            let frames = self.frames_over(index, shown, (covered, docked), &layers, output);
            if follower.frames != Some(frames) {
                follower.frames = Some(frames);
                let words = frames.list[..frames.count].as_flattened();
                let bytes = words.iter().flat_map(|word| word.to_ne_bytes()).collect();
                follower.resource.frames(frames.space, bytes);
            }
            if follower.pointer != Some(pointer) {
                follower.pointer = Some(pointer);
                follower.resource.pointer(pointer.x, pointer.y);
            }
        }
        drop(layers);
        self.backdrop_followers = followers;
    }

    fn facing_desktop(&self, output: &Output) -> usize {
        let view = self.view(output);
        let held = view.slide.as_ref().filter(|slide| !slide.position.moving());
        held.map_or(view.current, |slide| {
            let rank = beside(
                self.rank(output, view.current),
                slide.position.value,
                self.rank(output, self.desktops.len()),
            );
            self.at_rank(output, rank).unwrap_or(view.current)
        })
    }

    fn windows_in_place(&self) -> bool {
        !self.expansion.open
            && self.expansion.progress.value <= 0.0
            && self.edit_space.windows_shown() >= 1.0
    }

    fn keep_backdrop(&mut self, next: Option<u32>, output: &Output) {
        if self.view(output).slide.is_none() {
            return;
        }
        let layers = layer_map_for_output(output);
        let shared = self.backdrop_followers.iter().find(|follower| {
            wallpaper_desktop(&follower.surface) == 0
                && layers
                    .layers()
                    .any(|layer| *layer.wl_surface() == follower.surface)
        });
        let Some(drawn) = shared
            .and_then(|follower| Some(follower.frames?.space))
            .filter(|drawn| *drawn != 0 && Some(*drawn) != next)
        else {
            return;
        };
        let kept = self
            .backdrop_pictures
            .iter()
            .any(|(kept, (shown, ..))| *kept == drawn && shown == output);
        let has_own = wallpapers(&layers, Some(drawn))
            .any(|(surface, _)| wallpaper_desktop(surface) == drawn);
        if kept || has_own {
            return;
        }
        let scale = output.current_scale().fractional_scale();
        let renderer = self.backend.renderer();
        push_wallpapers(
            renderer,
            &layers,
            None,
            Point::default(),
            1.0,
            scale,
            &mut self.frame_elements,
        );
        drop(layers);
        let picture = self.picture_of(output);
        self.frame_elements.clear();
        self.backdrop_pictures
            .extend(picture.map(|picture| (drawn, picture)));
    }

    fn frames_over(
        &self,
        index: usize,
        shown: Option<u32>,
        (covered, docked): (bool, bool),
        layers: &LayerMap,
        output: &Output,
    ) -> Frames {
        let revealing = self.expansion.desktop_revealed() > 0.0;
        let now = self.start_time.elapsed();
        let flying = self.minimized.iter().filter(|window| window.moving(now));
        let out_of_place = revealing || (docked && flying.clone().next().is_some());
        let mut frames = Frames {
            space: shown.filter(|_| !out_of_place).unwrap_or(0),
            ..Frames::default()
        };
        let docks = layers.layers().filter(|layer| is_dock(layer) && !covered);
        for dock in docks {
            let plate = dock_plate(dock);
            if let Some(area) = layers.layer_geometry(dock)
                && plate.size.w > 0
            {
                frames.push(DOCK, Rectangle::new(area.loc + plate.loc, plate.size));
            }
        }
        let desktop = &self.desktops[index];
        let Some(screen) = desktop.output_geometry(output).filter(|_| shown.is_some()) else {
            return frames;
        };
        if docked {
            let shell = self.shell_shown(output);
            for minimized in flying {
                let id = window_id(minimized.window.toplevel().unwrap().wl_surface());
                let area = minimized.frame(layers, shell, screen, now);
                frames.push(id, Rectangle::new(area.loc - screen.loc, area.size));
            }
        }
        let sight = self.sight();
        let pushed = revealing && (*output == self.output || index == self.expansion.desktop);
        for (window, mut area) in sight.seen(output, index) {
            if revealing && sight.separate && sight.home(window, area) != output {
                continue;
            }
            if pushed {
                area.loc = self.expansion.drawn(window, area).0.to_i32_round();
            }
            if let Some(toplevel) = window.toplevel()
                && area.overlaps(screen)
            {
                let id = window_id(toplevel.wl_surface());
                frames.push(id, Rectangle::new(area.loc - screen.loc, area.size));
            }
        }
        frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_swipe_faces_the_desktop_it_uncovers_and_never_one_past_the_ends() {
        assert_eq!(beside(1, 1.0, 3), 1);
        assert_eq!(beside(1, 1.2, 3), 2);
        assert_eq!(beside(1, 0.8, 3), 0);
        assert_eq!(beside(0, -0.03, 3), 0);
        assert_eq!(beside(2, 2.03, 3), 2);
    }
}
