use std::sync::atomic::{AtomicBool, Ordering};

use smithay::backend::input::InputTime;
use smithay::reexports::wayland_server::{Client, DataInit, DisplayHandle, New};
use smithay::wayland::{Dispatch2, GlobalDispatch2};

use limitless::server::expansion::limitless_expansion_v1::limitless_expansion_v1::{
    self, LimitlessExpansionV1,
};

use crate::protocols::sibling;
use crate::state::State;

pub const VERSION: u32 = 3;

pub struct ExpansionToggle;

struct Granted {
    expansion: bool,
    shell: bool,
    editing: AtomicBool,
}

impl GlobalDispatch2<LimitlessExpansionV1, State> for ExpansionToggle {
    fn bind(
        &self,
        _state: &mut State,
        handle: &DisplayHandle,
        client: &Client,
        resource: New<LimitlessExpansionV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        let granted = Granted {
            expansion: sibling::runs_sibling(client, handle, "malaysia-expansion"),
            shell: sibling::runs_sibling(client, handle, "malaysia-shell"),
            editing: AtomicBool::new(false),
        };
        data_init.init(resource, granted);
    }
}

impl Dispatch2<LimitlessExpansionV1, State> for Granted {
    fn request(
        &self,
        state: &mut State,
        client: &Client,
        _resource: &LimitlessExpansionV1,
        request: limitless_expansion_v1::Request,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        match request {
            limitless_expansion_v1::Request::Toggle
                if self.expansion && !state.edit_space.editing =>
            {
                let time = InputTime::now();
                state.end_swipe(true, time);
                if state.expansion.open {
                    state.close_expansion(None, time);
                } else {
                    state.open_expansion(None, time);
                }
            }
            limitless_expansion_v1::Request::ShowAppWindows { app_id }
                if self.shell && !state.edit_space.editing =>
            {
                state.show_app_windows(&app_id)
            }
            limitless_expansion_v1::Request::HideApp { app_id } if self.shell => {
                state.hide_app(&app_id)
            }
            limitless_expansion_v1::Request::EditControls { editing } if self.shell => {
                self.editing.store(editing != 0, Ordering::Relaxed);
                state.edit_controls(editing != 0, state.shows_widgets(client))
            }
            _ => {}
        }
    }

    fn destroyed(
        &self,
        state: &mut State,
        _client: smithay::reexports::wayland_server::backend::ClientId,
        _resource: &LimitlessExpansionV1,
    ) {
        if self.editing.load(Ordering::Relaxed) {
            state.edit_controls(false, false);
        }
    }
}
