use std::time::{Duration, Instant};

use malaysia_config::LockScreen;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{LoopHandle, RegistrationToken};
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::wayland::compositor::add_destruction_hook;
use smithay::wayland::idle_inhibit::{IdleInhibitHandler, IdleInhibitManagerState};
use smithay::wayland::idle_notify::{IdleNotifierHandler, IdleNotifierState};

use crate::state::{Backend, State};

const RETRY: Duration = Duration::from_millis(100);

pub struct Idle {
    notifier: IdleNotifierState<State>,
    inhibitors: Vec<WlSurface>,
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
            last_activity: Instant::now(),
            locked_by_idle: false,
            lock_once_asleep: None,
            settings: LockScreen::load(),
            timer: None,
        }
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
        if !self.idle.inhibitors.is_empty() && !self.display_asleep() {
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
        self.idle.notifier.set_is_inhibited(true);
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        self.idle
            .inhibitors
            .retain(|inhibitor| inhibitor != &surface);
        let inhibited = !self.idle.inhibitors.is_empty();
        self.idle.notifier.set_is_inhibited(inhibited);
    }
}
