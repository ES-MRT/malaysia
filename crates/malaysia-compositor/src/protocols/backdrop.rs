use std::hash::{DefaultHasher, Hash, Hasher};

use smithay::desktop::{LayerMap, layer_map_for_output};
use smithay::output::Output;
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, DataInit, DisplayHandle, New, Resource};
use smithay::utils::{Logical, Point, Rectangle};
use smithay::wayland::compositor::with_states;
use smithay::wayland::{Dispatch2, GlobalDispatch2};

use limitless::server::backdrop::limitless_backdrop_v1::limitless_backdrop_manager_v1::{
    self, LimitlessBackdropManagerV1,
};
use limitless::server::backdrop::limitless_backdrop_v1::limitless_backdrop_v1::{
    self, LimitlessBackdropV1,
};

use crate::layers::is_dock;
use crate::protocols::effects;
use crate::protocols::sibling;
use crate::protocols::window_style::wallpaper_desktop;
use crate::state::State;
use crate::workspaces::full_screen::desktop_of;

pub const VERSION: u32 = 1;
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
        handle: &DisplayHandle,
        client: &Client,
        resource: New<LimitlessBackdropManagerV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        let granted = sibling::runs_sibling(client, handle, "malaysia-wallpaper");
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
        _state: &mut State,
        _client: &Client,
        _resource: &LimitlessBackdropV1,
        _request: limitless_backdrop_v1::Request,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
    }

    fn destroyed(&self, state: &mut State, _client: ClientId, resource: &LimitlessBackdropV1) {
        state
            .backdrop_followers
            .retain(|follower| follower.resource != *resource);
    }
}

impl State {
    pub fn send_backdrop(&mut self, output: &Output) {
        if self.backdrop_followers.is_empty() {
            return;
        }
        let Some(area) = self.desktops[self.current_desktop].output_geometry(output) else {
            return;
        };
        let location = self.seat.get_pointer().unwrap().current_location();
        let pointer = location.to_i32_round() - area.loc;
        let shown = self.resting_desktop();
        let mut followers = std::mem::take(&mut self.backdrop_followers);
        let layers = layer_map_for_output(output);
        for follower in &mut followers {
            if !layers
                .layers()
                .any(|layer| *layer.wl_surface() == follower.surface)
            {
                continue;
            }
            let own = wallpaper_desktop(&follower.surface);
            let frames = self.frames_over(
                shown.filter(|shown| own == 0 || own == *shown),
                &layers,
                output,
            );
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

    fn resting_desktop(&self) -> Option<u32> {
        let at_rest = self.slide.is_none()
            && self.growth.is_empty()
            && !self.expansion.open
            && self.expansion.progress.value <= 0.0
            && self.edit_space.windows_shown() >= 1.0;
        desktop_of(&self.desktops, self.current_desktop).filter(|_| at_rest)
    }

    fn frames_over(&self, shown: Option<u32>, layers: &LayerMap, output: &Output) -> Frames {
        let mut frames = Frames {
            space: shown.unwrap_or(0),
            ..Frames::default()
        };
        for dock in layers.layers().filter(|layer| is_dock(layer)) {
            let plate = with_states(dock.wl_surface(), |states| {
                effects::committed(states).rects[0]
            });
            if let Some(area) = layers.layer_geometry(dock)
                && plate.size.w > 0
            {
                frames.push(DOCK, Rectangle::new(area.loc + plate.loc, plate.size));
            }
        }
        let desktop = &self.desktops[self.current_desktop];
        let Some(screen) = desktop.output_geometry(output).filter(|_| shown.is_some()) else {
            return frames;
        };
        for window in desktop.elements().rev() {
            if let Some(area) = desktop.element_geometry(window)
                && let Some(toplevel) = window.toplevel()
                && area.overlaps(screen)
            {
                let id = window_id(toplevel.wl_surface());
                frames.push(id, Rectangle::new(area.loc - screen.loc, area.size));
            }
        }
        frames
    }
}
