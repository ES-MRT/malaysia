use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use futures_channel::mpsc::UnboundedReceiver;

use crate::localize::tr;
use crate::shared::base::bus::Requests;
use crate::shared::orders::notify;

const TIMER: Duration = Duration::from_secs(60);
static CLOCKS: Mutex<Clocks> = Mutex::new(Clocks {
    timer_ends: None,
    stopwatch_started: None,
    stopwatch_kept: Duration::ZERO,
});
static TIMER_CHANGES: Requests<()> = Requests::new();

pub(crate) struct Clocks {
    pub(crate) timer_ends: Option<Instant>,
    pub(crate) stopwatch_started: Option<Instant>,
    pub(crate) stopwatch_kept: Duration,
}

pub(crate) fn clocks() -> MutexGuard<'static, Clocks> {
    CLOCKS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn clock_text(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub(crate) fn timer_left() -> Option<u64> {
    clocks()
        .timer_ends
        .map(|ends| ends.saturating_duration_since(Instant::now()))
        .map(|left| left.as_secs() + u64::from(left.subsec_nanos() > 0))
}

pub(crate) fn timer_changes() -> UnboundedReceiver<()> {
    TIMER_CHANGES.receiver()
}

pub(crate) fn stop_timer() {
    clocks().timer_ends = None;
    TIMER_CHANGES.send_all(());
}

pub(crate) fn start_timer() {
    let ends = Instant::now() + TIMER;
    clocks().timer_ends = Some(ends);
    TIMER_CHANGES.send_all(());
    let (app, summary, body) = (
        tr!("cc-category-clock").to_owned(),
        tr!("cc-timer").to_owned(),
        tr!("cc-timer-ended").to_owned(),
    );
    std::thread::spawn(move || {
        std::thread::sleep(TIMER);
        if clocks().timer_ends != Some(ends) {
            return;
        }
        if let Err(error) = notify(&app, "", &summary, &body) {
            eprintln!("the timer notification was not posted: {error}");
        }
    });
}
