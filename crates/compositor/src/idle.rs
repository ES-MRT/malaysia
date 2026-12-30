use std::io;
use std::iter::successors;
use std::time::{Duration, Instant};

use config::{Energy, LockScreen};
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
const LOCKED_DISPLAY_SLEEP: Duration = Duration::from_secs(30);
const AWAKE_AFTER_DISPLAY: Duration = Duration::from_secs(60);
const SCREEN_ON_STEP: Duration = Duration::from_secs(60);

pub struct Idle {
    notifier: IdleNotifierState<State>,
    inhibitors: Vec<WlSurface>,
    holds: Vec<Hold>,
    last_activity: Instant,
    locked_by_idle: bool,
    lock_once_asleep: Option<Duration>,
    pub settings: LockScreen,
    pub energy: Energy,
    awake_since: Instant,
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
            energy: Energy::load(),
            awake_since: Instant::now(),
            timer: None,
        }
    }
}

fn sleeps_when_idle(energy: &Energy, has_battery: bool, on_power: bool) -> bool {
    let on_battery = has_battery && !on_power;
    on_battery || !energy.prevent_sleep_on_adapter
}

fn display_sleep_locked(chosen: Duration, idle: Duration, locked: Duration) -> Duration {
    chosen.min(idle.saturating_sub(locked) + LOCKED_DISPLAY_SLEEP)
}

fn time_is_up(spent: &io::Result<Option<u16>>) -> bool {
    !matches!(spent, Ok(left) if *left != Some(0))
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
        let lit = std::mem::take(&mut self.keyboard_light.idle_off);
        if lit {
            self.settle_keyboard_light();
        }
        let woke = self.display_asleep();
        if let Backend::Drm(drm) = &mut self.backend
            && woke
        {
            drm.wake();
            tracing::info!("display awake");
            self.forget_frames_in_flight();
            self.refresh_mouse_hardware();
            self.needs_redraw = true;
        }
        if woke || lit || self.idle.timer.is_none() {
            self.watch_idle();
        }
    }

    pub fn watch_idle(&mut self) {
        self.idle.awake_since = Instant::now();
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

    pub fn watch_idle_once_locked(&mut self) {
        if !self.idle.locked_by_idle {
            self.watch_idle();
        }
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
            .map(|timeout| timeout.saturating_sub(idle))
            .chain(self.sleep_wait())
            .map(|wait| wait.max(RETRY))
            .min()
    }

    fn sleep_wait(&self) -> Option<Duration> {
        let sleeps = sleeps_when_idle(&self.idle.energy, self.lid.has_battery, self.lid.on_power);
        let chosen = self.idle.settings.display_sleep(!self.lid.on_power);
        (sleeps && self.display_asleep()).then(|| {
            let awake = AWAKE_AFTER_DISPLAY.saturating_sub(self.idle.awake_since.elapsed());
            let chosen = chosen.unwrap_or_default();
            awake.max(
                (chosen + AWAKE_AFTER_DISPLAY).saturating_sub(self.idle.last_activity.elapsed()),
            )
        })
    }

    fn display_sleep(&self) -> Option<Duration> {
        let chosen = self.idle.settings.display_sleep(!self.lid.on_power)?;
        Some(match self.lock.locked_since() {
            Some(since) => display_sleep_locked(
                chosen,
                self.idle.last_activity.elapsed(),
                self.start_time.elapsed().saturating_sub(since),
            ),
            None => chosen,
        })
    }

    fn sleep_computer(&mut self) {
        self.idle.awake_since = Instant::now();
        if self.inhibited() {
            return;
        }
        if let Some(logind) = &self.lock.logind {
            logind.suspend_unless_busy();
        }
    }

    pub fn watch_screen_on(&self) {
        let step = Timer::from_duration(SCREEN_ON_STEP);
        let recorded = self.loop_handle.insert_source(step, |_, _, state| {
            if state.lid.has_battery && !state.display_asleep() {
                std::thread::spawn(|| {
                    if let Err(error) = config::record_screen_on(SCREEN_ON_STEP.as_secs()) {
                        tracing::warn!(%error, "the time the screen is on was not saved");
                    }
                });
            }
            state.follow_time_limits();
            TimeoutAction::ToDuration(SCREEN_ON_STEP)
        });
        if let Err(error) = recorded {
            tracing::error!(%error, "the screen's timer failed");
        }
    }

    fn follow_time_limits(&mut self) {
        if self.lock.locked() || self.display_asleep() {
            return;
        }
        let spent = config::spend(SCREEN_ON_STEP.as_secs());
        if let Err(error) = &spent {
            tracing::warn!(%error, "the time used was not saved");
        }
        if time_is_up(&spent) {
            self.lock_session();
        }
    }

    fn pending_timeouts(&self) -> impl Iterator<Item = Duration> {
        let lock = self.lock_timeout().filter(|_| !self.idle.locked_by_idle);
        let sleep = self
            .display_sleep()
            .filter(|_| matches!(&self.backend, Backend::Drm(drm) if !drm.asleep()));
        lock.into_iter()
            .chain(sleep)
            .chain(self.keyboard_light_off_after())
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
        if self.sleep_wait().is_some_and(|wait| wait.is_zero()) {
            self.sleep_computer();
        }
        let idle = self.idle.last_activity.elapsed();
        let reached = |timeout: Option<Duration>| timeout.is_some_and(|timeout| idle >= timeout);
        if !self.idle.locked_by_idle && reached(self.lock_timeout()) {
            self.idle.locked_by_idle = true;
            self.lock_session();
        }
        if reached(self.keyboard_light_off_after()) {
            self.turn_keyboard_light_off();
        }
        if reached(self.display_sleep()) {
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
            self.idle.awake_since = Instant::now();
            drm.sleep();
            tracing::info!("display asleep");
            self.turn_keyboard_light_off();
            self.refresh_mouse_hardware();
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
    fn a_computer_on_the_adapter_or_without_a_battery_sleeps_only_when_allowed() {
        let mut energy = Energy::default();
        let sleeps = |energy: &Energy| {
            [(true, false), (true, true), (false, false), (false, true)]
                .map(|(has_battery, on_power)| sleeps_when_idle(energy, has_battery, on_power))
        };
        assert_eq!(sleeps(&energy), [true, false, false, false]);
        energy.prevent_sleep_on_adapter = false;
        assert_eq!(sleeps(&energy), [true; 4]);
    }

    #[test]
    fn a_locked_display_turns_off_thirty_seconds_after_the_lock_or_the_last_key_unless_sooner() {
        let sleep = |chosen, idle, locked| {
            let [chosen, idle, locked] = [chosen, idle, locked].map(Duration::from_secs);
            display_sleep_locked(chosen, idle, locked).as_secs()
        };
        assert_eq!(sleep(600, 10, 10), 30);
        assert_eq!(sleep(600, 300, 0), 330);
        assert_eq!(sleep(600, 5, 90), 30);
        assert_eq!(sleep(600, 595, 0), 600);
    }

    #[test]
    fn the_session_locks_when_the_time_is_up_or_its_count_cannot_be_saved() {
        assert!(time_is_up(&Ok(Some(0))));
        assert!(time_is_up(&Err(io::ErrorKind::PermissionDenied.into())));
        assert!(!time_is_up(&Ok(Some(1))));
        assert!(!time_is_up(&Ok(None)));
    }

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
