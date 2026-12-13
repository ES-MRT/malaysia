use std::time::Duration;

use bk::platform::Timers;
use freya_core::prelude::*;

const CLOCK_TICK: Duration = Duration::from_secs(1);

pub(super) fn use_clock() -> State<Option<(u32, u32)>> {
    let clock = use_state(ctappearance::local_clock);
    use_hook(|| {
        Timers::get().every(CLOCK_TICK, move || {
            let mut clock = clock;
            clock.set_if_modified(ctappearance::local_clock());
        })
    });
    clock
}

pub(super) fn label(clock: Option<(u32, u32)>) -> String {
    clock
        .map(|(hour, minute)| format!("{hour:02}:{minute:02}"))
        .unwrap_or_default()
}
