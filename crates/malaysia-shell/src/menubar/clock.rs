use std::time::{Duration, SystemTime};

use bk::date::CivilDate;
use bk::platform::Timers;
use freya_core::prelude::*;

use crate::localize::tr;

pub(super) fn use_clock() -> State<Option<(u32, u32)>> {
    let clock = use_state(ctappearance::local_clock);
    use_hook(|| tick(Timers::get(), clock));
    clock
}

fn tick(timers: Timers, mut clock: State<Option<(u32, u32)>>) {
    clock.set_if_modified(ctappearance::local_clock());
    let next = timers.clone();
    next.after(until_next_minute(), move || tick(timers.clone(), clock));
}

fn until_next_minute() -> Duration {
    let into_minute = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        % 60_000;
    Duration::from_millis(60_000 - into_minute as u64)
}

pub(super) fn label(clock: Option<(u32, u32)>) -> String {
    let Some((hour, minute)) = clock else {
        return String::new();
    };
    let today = CivilDate::today();
    let hour_of_twelve: u32 = (hour + 11) % 12 + 1;
    let weekday: u32 = today.weekday_from_monday() + 1;
    tr!(
        "clock",
        weekday = weekday,
        month = today.month,
        day = today.day,
        hour = hour_of_twelve,
        minute = format!("{minute:02}"),
        evening = if hour >= 12 { "yes" } else { "no" }
    )
}
