use std::time::Duration;

use smithay::desktop::utils::surface_primary_scanout_output;
use smithay::output::Output;
use smithay::reexports::calloop::RegistrationToken;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Clock, Monotonic, Time};
use smithay::wayland::commit_timing::CommitTimerStateUserData;
use smithay::wayland::compositor::{
    Barrier, CompositorHandler, SurfaceData, add_blocker, is_sync_subsurface, with_states,
};
use smithay::wayland::fifo::{FifoBarrierCachedState, FifoCachedState};

use crate::frames::monotonic_now;
use crate::state::State;
use crate::wallpaper::HIDDEN_FRAME_INTERVAL;

struct Hold {
    surface: WlSurface,
    barrier: Barrier,
    until: Duration,
}

#[derive(Default)]
pub struct Pacing {
    holds: Vec<Hold>,
    timer: Option<(Duration, RegistrationToken)>,
}

fn fifo_barrier(data: &SurfaceData) -> Option<Barrier> {
    data.cached_state
        .has::<FifoBarrierCachedState>()
        .then(|| {
            data.cached_state
                .get::<FifoBarrierCachedState>()
                .current()
                .barrier
                .clone()
        })
        .flatten()
}

impl Pacing {
    pub fn let_next_through(
        &self,
        (output, drawn_at): (&Output, Duration),
        shown_on: Option<Output>,
        data: &SurfaceData,
    ) -> Option<Output> {
        if shown_on.as_ref() == Some(output)
            && let Some(barrier) = fifo_barrier(data)
            && self.holds.iter().any(|hold| {
                hold.barrier == barrier && hold.until <= drawn_at + HIDDEN_FRAME_INTERVAL
            })
        {
            barrier.signal();
        }
        shown_on
    }
}

impl State {
    pub fn hold_until_its_time(&mut self, surface: &WlSurface) {
        let synchronized = is_sync_subsurface(surface);
        let (timestamp, shown_on) = with_states(surface, |states| {
            if synchronized && states.cached_state.has::<FifoCachedState>() {
                *states.cached_state.get::<FifoCachedState>().pending() = Default::default();
            }
            let timer = states.data_map.get::<CommitTimerStateUserData>();
            (
                timer.and_then(|timer| timer.borrow_mut().timestamp.take()),
                surface_primary_scanout_output(surface, states),
            )
        });
        let slot = match synchronized {
            true => None,
            false => self.game.slot(surface),
        };
        let latch = timestamp.map(|timestamp| {
            let wait = Time::elapsed(&Clock::<Monotonic>::new().now(), timestamp.into());
            let target = monotonic_now().saturating_add(wait);
            shown_on
                .and_then(|output| self.frames_index(&output))
                .map_or(target, |index| self.frames[index].clock.latch_opens(target))
        });
        let Some(until) = latch.max(slot) else {
            return;
        };
        if until > monotonic_now() {
            let barrier = Barrier::new(false);
            add_blocker(surface, barrier.clone());
            self.hold(surface, barrier, until);
        }
    }

    pub fn hold_until_shown(&mut self, surface: &WlSurface) {
        let Some(barrier) = with_states(surface, fifo_barrier).filter(|barrier| {
            !barrier.is_signaled()
                && self
                    .pacing
                    .holds
                    .iter()
                    .all(|hold| hold.barrier != *barrier)
        }) else {
            return;
        };
        self.hold(surface, barrier, monotonic_now() + HIDDEN_FRAME_INTERVAL);
    }

    fn hold(&mut self, surface: &WlSurface, barrier: Barrier, until: Duration) {
        self.pacing.holds.push(Hold {
            surface: surface.clone(),
            barrier,
            until,
        });
        self.wake_for_holds();
    }

    pub fn release_holds(&mut self) {
        let now = monotonic_now();
        while let Some(over) = self.pacing.holds.iter().position(|hold| {
            hold.barrier.is_signaled() || hold.until <= now || !hold.surface.is_alive()
        }) {
            let hold = self.pacing.holds.swap_remove(over);
            hold.barrier.signal();
            if let Some(client) = hold.surface.client() {
                let display = self.display_handle.clone();
                self.client_compositor_state(&client)
                    .blocker_cleared(self, &display);
            }
        }
        self.wake_for_holds();
    }

    fn wake_for_holds(&mut self) {
        let Some(next) = self.pacing.holds.iter().map(|hold| hold.until).min() else {
            return;
        };
        if let Some((at, timer)) = self.pacing.timer.take() {
            if at <= next {
                self.pacing.timer = Some((at, timer));
                return;
            }
            self.loop_handle.remove(timer);
        }
        let timer = Timer::from_duration(next.saturating_sub(monotonic_now()));
        self.pacing.timer = self
            .loop_handle
            .insert_source(timer, |_, _, state| {
                state.pacing.timer = None;
                state.release_holds();
                TimeoutAction::Drop
            })
            .inspect_err(|error| tracing::error!(%error, "commit timer failed"))
            .ok()
            .map(|timer| (next, timer));
    }
}
