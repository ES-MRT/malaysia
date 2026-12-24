use std::time::{Duration, SystemTime};

use bk::date::CivilDate;
use bk::platform::Timers;
use freya_core::prelude::*;

use malaysia_config::MenuBar;

use crate::localize::tr;

const SECOND: u128 = 1_000;
pub(super) const MINUTE: u128 = 60 * SECOND;

pub(crate) fn use_clock() -> State<Option<(u32, u32)>> {
    let clock = use_state(ctappearance::local_clock);
    use_hook(|| tick(Timers::get(), clock));
    clock
}

fn tick(timers: Timers, mut clock: State<Option<(u32, u32)>>) {
    let Some(mut shown) = clock.try_write() else {
        return;
    };
    *shown = ctappearance::local_clock();
    drop(shown);
    let next = timers.clone();
    next.after(until_next(MINUTE), move || tick(timers.clone(), clock));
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
    next.after(until_next(SECOND), move || {
        tick_second(timers.clone(), second)
    });
}

fn since_epoch() -> Duration {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
}

pub(super) fn until_next(period: u128) -> Duration {
    Duration::from_millis((period - since_epoch().as_millis() % period) as u64)
}

pub(super) fn label(clock: Option<(u32, u32)>, shows: &MenuBar) -> String {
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

pub(crate) fn time(hour: u32, minute: u32, full_day: bool) -> String {
    let hour = if full_day { hour } else { (hour + 11) % 12 + 1 };
    format!("{hour}:{minute:02}")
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
