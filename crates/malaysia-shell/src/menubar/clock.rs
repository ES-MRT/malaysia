use std::time::{Duration, SystemTime};

use bk::platform::Timers;
use freya_core::prelude::*;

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
    clock
        .map(|(hour, minute)| format!("{hour:02}:{minute:02}"))
        .unwrap_or_default()
}
