use std::iter::successors;
use std::time::{Duration, Instant};

use malaysia_config::LockScreen;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{LoopHandle, RegistrationToken};
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::wayland::compositor::{add_destruction_hook, get_parent};
use smithay::wayland::idle_inhibit::{IdleInhibitHandler, IdleInhibitManagerState};
use smithay::wayland::idle_notify::{IdleNotifierHandler, IdleNotifierState};

use crate::frames::mapped_windows;
use crate::screensaver::{Hold, Request};
use crate::state::{Backend, State};

const RETRY: Duration = Duration::from_millis(100);

pub struct Idle {
    notifier: IdleNotifierState<State>,
    inhibitors: Vec<WlSurface>,
    holds: Vec<Hold>,
    last_activity: Instant,
    locked_by_idle: bool,
    lock_once_asleep: Option<Duration>,
    pub settings: LockScreen,
    timer: Option<RegistrationToken>,
}

impl Idle {
    pub fn new(display: &DisplayHandle, loop_handle: LoopHandle<'static, State>) -> Idle {
        IdleInhibitManagerState::new::<State>(display);
        Idle {
            notifier: IdleNotifierState::new(display, loop_handle),
            inhibitors: Vec::new(),
            holds: Vec::new(),
            last_activity: Instant::now(),
            locked_by_idle: false,
            lock_once_asleep: None,
            settings: LockScreen::load(),
            timer: None,
        }
    }
}

fn settle(holds: &mut Vec<Hold>, request: Request) {
    match request {
        Request::Inhibit(hold) => holds.push(hold),
        Request::UnInhibit(hold) => {
            if let Some(given_back) = holds.iter().position(|held| held == &hold) {
                holds.swap_remove(given_back);
            }
        }
        Request::Left(client) => holds.retain(|(_, holder)| holder != &client),
    }
}

impl State {
    pub fn note_activity(&mut self) {
        self.idle.notifier.notify_activity(&self.seat);
        self.idle.last_activity = Instant::now();
        self.idle.locked_by_idle = false;
        if let Backend::Drm(drm) = &mut self.backend
            && drm.asleep()
        {
            drm.wake();
            tracing::info!("display awake");
            self.forget_frames_in_flight();
            self.needs_redraw = true;
        }
        if self.idle.timer.is_none() {
            self.watch_idle();
        }
    }

    pub fn watch_idle(&mut self) {
        if let Some(timer) = self.idle.timer.take() {
            self.loop_handle.remove(timer);
        }
        let Some(wait) = self.idle_wait() else {
            return;
        };
        self.idle.timer = self
            .loop_handle
            .insert_source(Timer::from_duration(wait), |_, _, state| {
                state.idle_elapsed();
                match state.idle_wait() {
                    Some(wait) => TimeoutAction::ToDuration(wait),
                    None => {
                        state.idle.timer = None;
                        TimeoutAction::Drop
                    }
                }
            })
            .inspect_err(|error| tracing::error!(%error, "idle timer failed"))
            .ok();
    }

    pub fn serve_screensaver(&mut self, request: Request) {
        settle(&mut self.idle.holds, request);
        self.refresh_inhibited();
    }

    pub fn refresh_inhibited(&mut self) {
        let inhibited = self.inhibited();
        self.idle.notifier.set_is_inhibited(inhibited);
    }

    fn inhibited(&self) -> bool {
        !self.idle.holds.is_empty()
            || !self.lock.locked()
                && (self.idle.inhibitors.iter()).any(|surface| self.in_sight(surface))
    }

    fn in_sight(&self, surface: &WlSurface) -> bool {
        let root = successors(Some(surface.clone()), get_parent)
            .last()
            .map(|tree| self.root_surface(&tree));
        root.is_some_and(|root| {
            self.window_for_surface(&root).map_or_else(
                || self.shell_layer(&root).is_some(),
                |window| mapped_windows(&self.desktops).any(|shown| shown == window),
            )
        })
    }

    fn idle_wait(&self) -> Option<Duration> {
        let idle = self.idle.last_activity.elapsed();
        self.pending_timeouts()
            .map(|timeout| timeout.saturating_sub(idle).max(RETRY))
            .min()
    }

    fn pending_timeouts(&self) -> impl Iterator<Item = Duration> {
        let (settings, on_battery) = (&self.idle.settings, !self.lid.on_power);
        let lock = self.lock_timeout().filter(|_| !self.idle.locked_by_idle);
        let sleep = settings
            .display_sleep(on_battery)
            .filter(|_| matches!(&self.backend, Backend::Drm(drm) if !drm.asleep()));
        lock.into_iter().chain(sleep)
    }

    fn lock_timeout(&self) -> Option<Duration> {
        match self.display_asleep() {
            true => self.idle.lock_once_asleep,
            false => self.idle.settings.lock_after(!self.lid.on_power),
        }
    }

    fn idle_elapsed(&mut self) {
        if self.inhibited() && !self.display_asleep() {
            self.idle.last_activity = Instant::now();
            return;
        }
        let idle = self.idle.last_activity.elapsed();
        let on_battery = !self.lid.on_power;
        let reached = |timeout: Option<Duration>| timeout.is_some_and(|timeout| idle >= timeout);
        if !self.idle.locked_by_idle && reached(self.lock_timeout()) {
            self.idle.locked_by_idle = true;
            self.lock_session();
        }
        if reached(self.idle.settings.display_sleep(on_battery)) {
            self.sleep_display();
        }
    }

    fn sleep_display(&mut self) {
        if self.frames.iter().any(|frames| frames.in_flight > 0) {
            return;
        }
        let lock_timeout = self.lock_timeout();
        if let Backend::Drm(drm) = &mut self.backend
            && !drm.asleep()
        {
            self.idle.lock_once_asleep = lock_timeout;
            drm.sleep();
            tracing::info!("display asleep");
            self.confirm_lock();
        }
    }

    pub fn display_asleep(&self) -> bool {
        matches!(&self.backend, Backend::Drm(drm) if drm.asleep())
    }
}

impl IdleNotifierHandler for State {
    fn idle_notifier_state(&mut self) -> &mut IdleNotifierState<Self> {
        &mut self.idle.notifier
    }
}

impl IdleInhibitHandler for State {
    fn inhibit(&mut self, surface: WlSurface) {
        add_destruction_hook(&surface, |state: &mut State, surface| {
            state.uninhibit(surface.clone())
        });
        self.idle.inhibitors.push(surface);
        self.refresh_inhibited();
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        if let Some(ended) = self
            .idle
            .inhibitors
            .iter()
            .position(|inhibitor| inhibitor == &surface)
        {
            self.idle.inhibitors.swap_remove(ended);
        }
        self.refresh_inhibited();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cookie_is_given_back_once_by_its_own_client_and_a_client_that_leaves_gives_back_all_its_own()
     {
        let client =
            |name: &'static str| zbus::names::UniqueName::from_static_str_unchecked(name).into();
        let hold = |cookie, name| -> Hold { (cookie, client(name)) };
        let mut holds = Vec::new();
        for taken in [
            hold(1, ":1.5"),
            hold(1, ":1.5"),
            hold(2, ":1.5"),
            hold(3, ":1.9"),
        ] {
            settle(&mut holds, Request::Inhibit(taken));
        }
        settle(&mut holds, Request::UnInhibit(hold(3, ":1.5")));
        assert_eq!(holds.len(), 4);
        settle(&mut holds, Request::UnInhibit(hold(1, ":1.5")));
        assert_eq!(holds.len(), 3);
        settle(&mut holds, Request::Left(client(":1.5")));
        assert_eq!(holds, [hold(3, ":1.9")]);
        settle(&mut holds, Request::UnInhibit(hold(3, ":1.9")));
        assert!(holds.is_empty());
    }
}
