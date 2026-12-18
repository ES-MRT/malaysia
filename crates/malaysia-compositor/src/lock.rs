use std::ffi::OsString;
use std::process::{Child, Command};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;

use smithay::backend::input::InputTime;
use smithay::desktop::{PopupKeyboardGrab, PopupPointerGrab};
use smithay::output::Output;
use smithay::reexports::calloop::{
    RegistrationToken,
    timer::{TimeoutAction, Timer},
};
use smithay::reexports::wayland_protocols::ext::session_lock::v1::server::ext_session_lock_v1::ExtSessionLockV1;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{DisplayHandle, Resource};
use smithay::utils::{Logical, Point, SERIAL_COUNTER};
use smithay::wayland::compositor::with_states;
use smithay::wayland::fractional_scale::with_fractional_scale;
use smithay::wayland::session_lock::{
    LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker,
};

use crate::clamshell::UNDOCKED_GRACE;
use crate::displays::output_geometry;
use crate::logind::{Logind, Request};
use crate::protocols::sibling::{INSTALL_DIR, runs_sibling};
use crate::spring::REDUCED_MOTION;
use crate::state::State;

const LOCK_CLIENT_CHECK: Duration = Duration::from_secs(1);
const FADE: Duration = Duration::from_millis(malaysia_design::LOCK_FADE_MS);
const SETTLE: Duration = Duration::from_millis(malaysia_design::LOCK_SETTLE_MS);
const BASE_FADE: Duration = Duration::from_millis(ctdesign::DURATION_BASE);

#[derive(Clone, Copy, Default)]
struct Fade {
    since: Duration,
    length: Duration,
}

impl Fade {
    fn done(self, now: Duration) -> bool {
        now.saturating_sub(self.since) >= self.length
    }

    fn eased(self, now: Duration) -> f32 {
        match self.done(now) {
            true => 1.0,
            false => ctdesign::ease_in_out(
                now.saturating_sub(self.since).as_secs_f32() / self.length.as_secs_f32(),
            ),
        }
    }
}

enum Phase {
    Unlocked,
    Starting,
    Locking(SessionLocker),
    Locked,
}

pub struct Lock {
    manager: SessionLockManagerState,
    socket: OsString,
    phase: Phase,
    owner: Option<ExtSessionLockV1>,
    surfaces: Vec<(Output, LockSurface)>,
    client: Option<Child>,
    watch: Option<RegistrationToken>,
    pub logind: Option<Logind>,
    before_sleep: Vec<mpsc::Sender<()>>,
    cover: Fade,
    settle: Duration,
    uncover: Option<Fade>,
}

impl Lock {
    pub fn new(display: &DisplayHandle, socket: OsString) -> Lock {
        Lock {
            manager: SessionLockManagerState::new::<State, _>(display, |_| true),
            socket,
            phase: Phase::Unlocked,
            owner: None,
            surfaces: Vec::new(),
            client: None,
            watch: None,
            logind: None,
            before_sleep: Vec::new(),
            cover: Fade::default(),
            settle: Duration::ZERO,
            uncover: None,
        }
    }

    pub fn cover(&self, now: Duration) -> Option<f32> {
        match self.locked() {
            true => Some(self.cover.eased(now)),
            false => self.uncover.map(|fade| 1.0 - fade.eased(now)),
        }
    }

    pub fn covering(&self, now: Duration, output: &Output) -> Option<Option<&WlSurface>> {
        (self.locked() && self.cover.done(now))
            .then(|| self.surface_on(output).filter(|_| self.settled(now)))
    }

    fn settled(&self, now: Duration) -> bool {
        now.saturating_sub(self.cover.since) >= self.cover.length + self.settle
    }

    pub fn locked(&self) -> bool {
        !matches!(self.phase, Phase::Unlocked)
    }

    pub fn surface_on(&self, output: &Output) -> Option<&WlSurface> {
        self.surfaces
            .iter()
            .find(|(shown_on, surface)| shown_on == output && surface.alive())
            .map(|(_, surface)| surface.wl_surface())
    }

    fn owned(&self) -> bool {
        self.owner.as_ref().is_some_and(Resource::is_alive)
    }

    fn start_client(&mut self) {
        if self
            .client
            .as_mut()
            .is_some_and(|client| client.try_wait().is_ok_and(|ended| ended.is_none()))
        {
            return;
        }
        let Some(dir) = INSTALL_DIR.as_deref() else {
            return;
        };
        self.client = Command::new(dir.join("malaysia-shell"))
            .arg("lock")
            .env("WAYLAND_DISPLAY", &self.socket)
            .env_remove("DISPLAY")
            .spawn()
            .inspect_err(|error| tracing::error!(%error, "the lock screen did not start"))
            .ok();
    }
}

impl State {
    pub fn lock_session(&mut self) {
        if !self.lock.owned() {
            self.lock.start_client();
        }
        if matches!(self.lock.phase, Phase::Unlocked) {
            self.start_cover();
            self.lock.phase = Phase::Starting;
            self.hold_seat_for_lock();
            self.watch_lock_client();
        }
    }

    pub fn unlock_session(&mut self) {
        match &self.lock.phase {
            Phase::Unlocked => {}
            Phase::Starting | Phase::Locking(_) => self.unlock(),
            Phase::Locked => match self.lock.owner.clone().filter(Resource::is_alive) {
                Some(owner) => owner.finished(),
                None => self.unlock(),
            },
        }
    }

    pub fn take_logind_request(&mut self, request: Request) {
        match request {
            Request::Lock => self.lock_session(),
            Request::Unlock => self.unlock_session(),
            Request::Sleep(locked) if matches!(self.lock.phase, Phase::Locked) => {
                _ = locked.send(())
            }
            Request::Sleep(locked) => {
                self.lock.before_sleep.push(locked);
                self.lock_session();
            }
            Request::Woke => self.judge_lid(UNDOCKED_GRACE),
        }
    }

    pub fn confirm_lock(&mut self) {
        if let Phase::Locking(_) = self.lock.phase
            && let Phase::Locking(locker) = std::mem::replace(&mut self.lock.phase, Phase::Locked)
        {
            locker.lock();
            tracing::info!("session locked");
            for locked in self.lock.before_sleep.drain(..) {
                _ = locked.send(());
            }
            if let Some(logind) = &self.lock.logind {
                logind.set_locked_hint(true);
            }
        }
    }

    pub fn advance_lock_cover(&mut self, now: Duration) {
        if self.lock.uncover.is_some_and(|fade| fade.done(now)) {
            self.lock.uncover = None;
        }
        self.needs_redraw |=
            self.lock.uncover.is_some() || (self.lock.locked() && !self.lock.settled(now));
    }

    fn start_cover(&mut self) {
        let at_once = !self.lock.before_sleep.is_empty() || self.display_asleep();
        let (fade, settle) = match (at_once, REDUCED_MOTION.load(Ordering::Relaxed)) {
            (true, _) => (Duration::ZERO, Duration::ZERO),
            (false, true) => (BASE_FADE, Duration::ZERO),
            (false, false) => (FADE, SETTLE),
        };
        self.lock.cover = Fade {
            since: self.start_time.elapsed(),
            length: fade,
        };
        self.lock.settle = settle;
    }

    pub fn lock_surface_under(
        &self,
        location: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        let output = self.output_at(location).unwrap_or(&self.output);
        self.lock
            .surface_on(output)
            .map(|surface| (surface.clone(), output_geometry(output).loc.to_f64()))
    }

    fn pointed_lock_surface(&self) -> Option<WlSurface> {
        let pointer = self.seat.get_pointer().unwrap().current_location();
        self.lock_surface_under(pointer).map(|(surface, _)| surface)
    }

    pub fn keep_lock_focus(&mut self) {
        if !self.lock.locked() {
            return;
        }
        let keyboard = self.seat.get_keyboard().unwrap();
        if keyboard.with_grab(|_, grab| grab.is::<PopupKeyboardGrab<State>>()) == Some(true) {
            keyboard.unset_grab(self);
        }
        let surface = self.pointed_lock_surface();
        if keyboard.current_focus() != surface {
            keyboard.set_focus(self, surface, SERIAL_COUNTER.next_serial());
        }
    }

    fn hold_seat_for_lock(&mut self) {
        self.end_swipe(true, InputTime::now());
        self.finish_pick(false);
        self.finish_selection(None);
        let pointer = self.seat.get_pointer().unwrap();
        if pointer.with_grab(|_, grab| grab.is::<PopupPointerGrab<State>>()) == Some(true) {
            pointer.unset_grab(self, SERIAL_COUNTER.next_serial(), InputTime::now());
        }
        self.keep_lock_focus();
        self.move_pointer(pointer.current_location(), InputTime::now());
        self.needs_redraw = true;
    }

    fn watch_lock_client(&mut self) {
        if let Some(watch) = self.lock.watch.take() {
            self.loop_handle.remove(watch);
        }
        let watched = self.loop_handle.insert_source(
            Timer::from_duration(LOCK_CLIENT_CHECK),
            |_, _, state| {
                if !state.lock.locked() {
                    return TimeoutAction::Drop;
                }
                if !state.lock.owned() {
                    state.lock.start_client();
                }
                TimeoutAction::ToDuration(LOCK_CLIENT_CHECK)
            },
        );
        self.lock.watch = match watched {
            Ok(watch) => Some(watch),
            Err(error) => {
                tracing::warn!(%error, "a lock screen that dies is not restarted");
                None
            }
        };
    }

    fn fit_lock_surface(&self, surface: &LockSurface, output: &Output) {
        let size = output_geometry(output).size;
        surface
            .with_pending_state(|state| state.size = Some((size.w as u32, size.h as u32).into()));
        surface.send_configure();
        output.enter(surface.wl_surface());
        let scale = output.current_scale().fractional_scale();
        with_states(surface.wl_surface(), |states| {
            with_fractional_scale(states, |fractional| fractional.set_preferred_scale(scale))
        });
    }
}

impl SessionLockHandler for State {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.lock.manager
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        let granted = confirmation
            .ext_session_lock()
            .client()
            .is_some_and(|client| runs_sibling(&client, &self.display_handle, "malaysia-shell"));
        if !granted {
            return;
        }
        if self.lock.owned() {
            tracing::warn!("a second lock is refused while the session is locked");
            return;
        }
        self.lock.owner = Some(confirmation.ext_session_lock().clone());
        self.lock.surfaces.clear();
        if matches!(self.lock.phase, Phase::Locked) {
            confirmation.lock();
            tracing::info!("session locked again by a new lock screen");
            return;
        }
        let watched = matches!(self.lock.phase, Phase::Starting);
        if matches!(self.lock.phase, Phase::Unlocked) {
            self.start_cover();
        }
        self.lock.phase = Phase::Locking(confirmation);
        self.hold_seat_for_lock();
        if !watched {
            self.watch_lock_client();
        }
        if self.display_asleep() {
            self.confirm_lock();
        }
    }

    fn unlock(&mut self) {
        tracing::info!("session unlocked");
        self.lock.phase = Phase::Unlocked;
        self.lock.uncover = Some(Fade {
            since: self.start_time.elapsed(),
            length: BASE_FADE,
        });
        if let Some(logind) = &self.lock.logind {
            logind.set_locked_hint(false);
        }
        self.lock.owner = None;
        self.lock.surfaces.clear();
        match self.top_window() {
            Some(window) => self.focus_window(&window, SERIAL_COUNTER.next_serial()),
            None => self.clear_focus(SERIAL_COUNTER.next_serial()),
        }
        let pointer = self.seat.get_pointer().unwrap();
        self.move_pointer(pointer.current_location(), InputTime::now());
        self.needs_redraw = true;
    }

    fn new_surface(&mut self, surface: LockSurface, output: WlOutput) {
        if self.lock.owner.as_ref() != Some(surface.ext_session_lock()) {
            return;
        }
        let Some(output) = Output::from_resource(&output) else {
            return;
        };
        self.fit_lock_surface(&surface, &output);
        self.lock
            .surfaces
            .retain(|(shown_on, _)| *shown_on != output);
        self.lock.surfaces.push((output, surface));
        self.keep_lock_focus();
        let pointer = self.seat.get_pointer().unwrap();
        self.move_pointer(pointer.current_location(), InputTime::now());
        self.needs_redraw = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fade_without_length_covers_at_once_and_one_with_length_eases_to_full() {
        let at_once = Fade {
            since: Duration::from_secs(1),
            length: Duration::ZERO,
        };
        assert_eq!(at_once.eased(Duration::from_secs(1)), 1.0);
        let fade = Fade {
            since: Duration::ZERO,
            length: Duration::from_secs(1),
        };
        assert_eq!(fade.eased(Duration::ZERO), 0.0);
        assert_eq!(fade.eased(Duration::from_millis(500)), 0.5);
        assert_eq!(fade.eased(Duration::from_secs(1)), 1.0);
    }
}
