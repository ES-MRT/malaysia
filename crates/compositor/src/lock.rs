use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;

use smithay::backend::input::InputTime;
use smithay::desktop::{PopupKeyboardGrab, PopupPointerGrab};
use smithay::input::pointer::PointerGrab;
use smithay::output::Output;
use smithay::reexports::calloop::{
    RegistrationToken,
    timer::{TimeoutAction, Timer},
};
use smithay::reexports::wayland_protocols::ext::session_lock::v1::server::ext_session_lock_v1::ExtSessionLockV1;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{DisplayHandle, Resource};
use smithay::utils::{Logical, Point, SERIAL_COUNTER, Serial};
use smithay::wayland::compositor::with_states;
use smithay::wayland::fractional_scale::with_fractional_scale;
use smithay::wayland::session_lock::{
    LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker,
};

use crate::clamshell::UNDOCKED_GRACE;
use crate::displays::output_geometry;
use crate::logind::{Logind, Request};
use crate::protocols::sibling::{INSTALL_DIR, runs_sibling};
use crate::security::unsandboxed;
use crate::spring::REDUCED_MOTION;
use crate::state::State;
use crate::windows::frame::shown;
use crate::workspaces::desktops::dismiss_popups_of;

const LOCK_CLIENT_CHECK: Duration = Duration::from_secs(1);
const FADE: Duration = Duration::from_millis(design::LOCK_FADE_MS);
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
    pub socket: OsString,
    phase: Phase,
    owner: Option<ExtSessionLockV1>,
    surfaces: Vec<(Output, LockSurface)>,
    client: Option<Child>,
    watch: Option<RegistrationToken>,
    pub logind: Option<Logind>,
    before_sleep: Vec<mpsc::Sender<()>>,
    cover: Fade,
    reveal: Option<Fade>,
    uncover: Option<Fade>,
}

impl Lock {
    pub fn new(display: &DisplayHandle, socket: OsString) -> Lock {
        Lock {
            manager: SessionLockManagerState::new::<State, _>(display, unsandboxed),
            socket,
            phase: Phase::Unlocked,
            owner: None,
            surfaces: Vec::new(),
            client: None,
            watch: None,
            logind: None,
            before_sleep: Vec::new(),
            cover: Fade::default(),
            reveal: None,
            uncover: None,
        }
    }

    pub fn cover(&self, now: Duration) -> Option<f32> {
        match self.locked() {
            true => Some(self.cover.eased(now)),
            false => self.uncover.map(|fade| 1.0 - fade.eased(now)),
        }
    }

    pub fn covers(&self, now: Duration) -> bool {
        self.locked() && self.cover.done(now)
    }

    pub fn revealed_on(&self, output: &Output, now: Duration) -> Option<(&WlSurface, f32)> {
        Some((self.surface_on(output)?, self.reveal?.eased(now)))
    }

    pub fn locked_since(&self) -> Option<Duration> {
        self.locked().then_some(self.cover.since)
    }

    fn reveal_once_drawn(&mut self, now: Duration) {
        let drawn = |surface: &LockSurface| surface.alive() && shown(surface.wl_surface());
        if self.reveal.is_none() && self.surfaces.iter().any(|(_, surface)| drawn(surface)) {
            let covered = self.cover.since + self.cover.length;
            let shortest = BASE_FADE.min(self.cover.length);
            self.reveal = Some(Fade {
                since: now,
                length: covered.saturating_sub(now).max(shortest),
            });
        }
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

    fn client_runs(&mut self) -> bool {
        self.client
            .as_mut()
            .is_some_and(|client| client.try_wait().is_ok_and(|ended| ended.is_none()))
    }

    fn start_client(&mut self) {
        if self.client_runs() {
            return;
        }
        let Some(dir) = INSTALL_DIR.as_deref() else {
            return;
        };
        let mut lock_screen = Command::new(dir.join("malaysia-shell"));
        lock_screen
            .arg("lock")
            .env("WAYLAND_DISPLAY", &self.socket)
            .env_remove("DISPLAY");
        unsafe { lock_screen.pre_exec(crate::xwayland::hear_every_signal) };
        self.client = lock_screen
            .spawn()
            .inspect_err(|error| tracing::error!(%error, "the lock screen did not start"))
            .ok();
    }
}

impl State {
    pub fn lock_session(&mut self) {
        if config::sets_up_the_first_account() {
            for locked in self.lock.before_sleep.drain(..) {
                _ = locked.send(());
            }
            return;
        }
        if !self.lock.owned() {
            self.lock.start_client();
        }
        if matches!(self.lock.phase, Phase::Unlocked) {
            self.start_cover();
            self.lock.phase = Phase::Starting;
            self.watch_idle_once_locked();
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
            Request::Woke => {
                self.note_activity();
                self.judge_lid(UNDOCKED_GRACE)
            }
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
        self.lock.reveal_once_drawn(now);
        let fading = |fade: Fade| !fade.done(now);
        self.needs_redraw |= self.lock.uncover.is_some()
            || (self.lock.locked() && fading(self.lock.cover))
            || self.lock.reveal.is_some_and(fading);
    }

    fn start_cover(&mut self) {
        let at_once = !self.lock.before_sleep.is_empty() || self.display_asleep();
        let length = match (at_once, REDUCED_MOTION.load(Ordering::Relaxed)) {
            (true, _) => Duration::ZERO,
            (false, true) => BASE_FADE,
            (false, false) => FADE,
        };
        self.lock.cover = Fade {
            since: self.start_time.elapsed(),
            length,
        };
        self.lock.reveal = None;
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
        if keyboard.current_focus() != self.pointed_lock_surface() {
            self.focus_keys(None, SERIAL_COUNTER.next_serial());
        }
    }

    pub fn focus_keys(&mut self, surface: Option<WlSurface>, serial: Serial) {
        let surface = match self.lock.locked() {
            true => self.pointed_lock_surface(),
            false => surface,
        };
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.set_focus(self, surface, serial);
    }

    fn hold_seat_for_lock(&mut self) {
        self.end_swipe(true, InputTime::now());
        self.finish_pick(false);
        self.finish_selection(None);
        self.portal_shot = None;
        self.stop_captures();
        self.cancel_switch();
        let pointer = self.seat.get_pointer().unwrap();
        let menu_open_on = pointer
            .with_grab(|_, grab| {
                let grab = grab.downcast_ref::<PopupPointerGrab<State>>()?;
                grab.start_data().focus.clone()
            })
            .flatten();
        if let Some((root, _)) = menu_open_on {
            dismiss_popups_of(&root);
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
                if !state.lock.locked() && !state.lock.client_runs() {
                    return TimeoutAction::Drop;
                }
                if state.lock.locked() && !state.lock.owned() {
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
            .is_some_and(|client| runs_sibling(&client, "malaysia-shell"));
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
            self.watch_idle_once_locked();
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
