use std::time::Duration;

use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::calloop::channel::{self, Event};
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use zbus::blocking::Connection;

use crate::backend::drm::rescan;
use crate::state::{Backend, State};

pub const UNDOCKED_GRACE: Duration = Duration::from_secs(8);

#[derive(Default)]
pub struct Lid {
    closed: bool,
    pub on_power: bool,
    pub has_battery: bool,
    judged_at: Option<Duration>,
}

impl State {
    pub fn switch_lid(&mut self, closed: bool) {
        self.lid.closed = closed;
        if let Backend::Drm(drm) = &mut self.backend {
            drm.lid_closed = closed;
        }
        rescan(self);
        self.judge_lid(Duration::ZERO);
    }

    pub fn judge_lid(&mut self, delay: Duration) {
        if self.stays_awake() {
            self.lid.judged_at = None;
            return;
        }
        let now = self.start_time.elapsed();
        self.lid.judged_at = Some(now);
        if let Err(error) =
            self.loop_handle
                .insert_source(Timer::from_duration(delay), move |_, _, state| {
                    if state.lid.judged_at == Some(now) && !state.stays_awake() {
                        state.lid.judged_at = None;
                        state.suspend();
                    }
                    TimeoutAction::Drop
                })
        {
            tracing::error!(%error, "lid timer failed");
        }
    }

    fn stays_awake(&self) -> bool {
        let Backend::Drm(drm) = &self.backend else {
            return true;
        };
        !self.lid.closed || (self.lid.on_power && drm.has_external())
    }

    fn suspend(&self) {
        tracing::info!("lid closed without power and a display: sleeping");
        if let Some(logind) = &self.lock.logind {
            logind.suspend();
        }
    }
}

pub fn watch_power(handle: &LoopHandle<'static, State>, lid: &mut Lid) -> zbus::Result<()> {
    let connection = Connection::system()?;
    lid.has_battery = config::has_battery();
    lid.on_power = !config::on_battery(&connection)?;
    let signals = config::power_changes(&connection)?;
    let (changes, received) = channel::channel();
    handle
        .insert_source(received, |event, _, state| {
            if let Event::Msg(on_power) = event
                && on_power != state.lid.on_power
            {
                state.lid.on_power = on_power;
                state.judge_lid(UNDOCKED_GRACE);
                state.watch_idle();
                state.limit_games();
            }
        })
        .map_err(|error| zbus::Error::Failure(error.to_string()))?;
    std::thread::spawn(move || {
        for _ in signals {
            match config::on_battery(&connection) {
                Ok(on_battery) => _ = changes.send(!on_battery),
                Err(error) => tracing::warn!(%error, "the power source is no longer followed"),
            }
        }
    });
    Ok(())
}
