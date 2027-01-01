use std::path::PathBuf;
use std::sync::Once;
use std::time::{Duration, SystemTime};

use bk::date::CivilDate;
use bk::platform::Timers;
use freya_core::prelude::*;
use futures_channel::mpsc::UnboundedReceiver;
use futures_util::StreamExt;
use nix::sys::time::TimeSpec;
use nix::sys::timerfd::{ClockId, Expiration, TimerFd, TimerFlags, TimerSetTimeFlags};

use config::MenuBar;
pub(crate) use services::lock_clock::time;
use services::poll::changes_in;

use crate::localize::tr;
use crate::shared::base::bus::Requests;

const MINUTE: u64 = 60;
const LONGEST_KERNEL_TICK: i64 = 10_000_000;
static TURNS: Requests<()> = Requests::new();

unsafe extern "C" {
    fn tzset();
}

pub(crate) fn use_clock() -> State<Option<(u32, u32)>> {
    let mut clock = use_state(ctappearance::local_clock);
    use_hook(|| {
        let mut turns = turns();
        spawn(async move {
            while turns.next().await.is_some() {
                clock.set(ctappearance::local_clock());
            }
        });
    });
    clock
}

pub(crate) fn turns() -> UnboundedReceiver<()> {
    static FOLLOWED: Once = Once::new();
    FOLLOWED.call_once(|| {
        announce_after(wait_for_the_next_minute);
        announce_after(changes_in(vec![PathBuf::from("/etc")]));
    });
    TURNS.receiver()
}

fn announce_after(mut wait: impl FnMut() + Send + 'static) {
    std::thread::spawn(move || {
        loop {
            wait();
            unsafe { tzset() };
            TURNS.send_all(());
        }
    });
}

fn wait_for_the_next_minute() {
    let now = since_epoch().as_secs();
    let next = TimeSpec::new((now - now % MINUTE + MINUTE) as i64, LONGEST_KERNEL_TICK);
    let waited = TimerFd::new(ClockId::CLOCK_REALTIME, TimerFlags::TFD_CLOEXEC).and_then(|timer| {
        timer.set(
            Expiration::OneShot(next),
            TimerSetTimeFlags::TFD_TIMER_ABSTIME | TimerSetTimeFlags::TFD_TIMER_CANCEL_ON_SET,
        )?;
        timer.wait()
    });
    if waited.is_err() {
        std::thread::sleep(Duration::from_secs(MINUTE - now % MINUTE));
    }
}

pub(crate) fn use_second() -> State<u64> {
    let second = use_state(|| since_epoch().as_secs() % 60);
    use_hook(|| tick_second(Timers::get(), second));
    second
}

fn tick_second(timers: Timers, mut second: State<u64>) {
    let Some(mut shown) = second.try_write() else {
        return;
    };
    *shown = since_epoch().as_secs() % 60;
    drop(shown);
    let next = timers.clone();
    let rest = 1_000 - u64::from(since_epoch().subsec_millis());
    next.after(Duration::from_millis(rest), move || {
        tick_second(timers.clone(), second)
    });
}

fn since_epoch() -> Duration {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
}

pub(crate) fn label(clock: Option<(u32, u32)>, shows: &MenuBar) -> String {
    let Some((hour, minute)) = clock else {
        return String::new();
    };
    let today = CivilDate::today();
    let weekday: u32 = today.weekday_from_monday() + 1;
    let day_of_week = shows
        .clock_day_of_week
        .then(|| tr!("clock-weekday", weekday = weekday));
    let date = shows
        .clock_date
        .then(|| tr!("clock-date", month = today.month, day = today.day));
    let evening = (shows.clock_am_pm && !shows.clock_24_hour).then(|| {
        tr!(
            "clock-evening",
            evening = if hour >= 12 { "yes" } else { "no" }
        )
    });
    compose(
        day_of_week,
        date,
        time(hour, minute, shows.clock_24_hour),
        evening,
    )
}

fn compose(
    day_of_week: Option<String>,
    date: Option<String>,
    time: String,
    evening: Option<String>,
) -> String {
    let day: Vec<String> = day_of_week.into_iter().chain(date).collect();
    let time = match evening {
        Some(evening) => format!("{time}\u{200a}{evening}"),
        None => time,
    };
    match day.is_empty() {
        true => time,
        false => format!("{}  {time}", day.join(" ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_joins_the_shown_parts_with_two_spaces_before_the_time_like_macos() {
        let some = |text: &str| Some(text.to_owned());
        assert_eq!(
            compose(
                some("Lun"),
                some("14 de dic"),
                time(16, 20, false),
                some("pm")
            ),
            "Lun 14 de dic  4:20\u{200a}pm"
        );
        assert_eq!(compose(None, None, time(16, 5, true), None), "16:05");
        assert_eq!(
            compose(some("Mon"), None, time(0, 7, false), some("AM")),
            "Mon  12:07\u{200a}AM"
        );
    }
}
