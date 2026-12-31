use std::time::{Duration, Instant};

use bk::interaction::use_interaction;
use bk::platform::Timers;
use freya_core::prelude::*;

use super::tiles::{Look, Tile, look, module};
use crate::shared::feeds::timer::{clock_text, clocks, start_timer, stop_timer, timer_left};
use crate::shared::look::glyph::Glyph;

const TICK: Duration = Duration::from_secs(1);

pub(super) fn timer(glyph: Glyph) -> Look {
    let running = timer_left().filter(|left| *left > 0);
    Look::toggle(
        glyph,
        running.is_some(),
        running.map(clock_text),
        toggle_timer,
    )
}

fn toggle_timer() {
    match timer_left() {
        Some(1..) => stop_timer(),
        _ => start_timer(),
    }
}

pub(super) fn stopwatch(glyph: Glyph) -> Look {
    let watch = clocks();
    let elapsed = watch.stopwatch_kept
        + watch
            .stopwatch_started
            .map_or(Duration::ZERO, |started| started.elapsed());
    Look::toggle(
        glyph,
        watch.stopwatch_started.is_some(),
        (!elapsed.is_zero()).then(|| clock_text(elapsed.as_secs())),
        toggle_stopwatch,
    )
}

fn toggle_stopwatch() {
    let mut watch = clocks();
    match watch.stopwatch_started.take() {
        Some(started) => watch.stopwatch_kept += started.elapsed(),
        None => watch.stopwatch_started = Some(Instant::now()),
    }
}

#[derive(PartialEq)]
pub(super) struct Ticking(pub(super) Tile);

impl Component for Ticking {
    fn render(&self) -> impl IntoElement {
        let now = use_state(Instant::now);
        let ticks = use_hook(move || {
            Timers::get().every(TICK, move || {
                let mut now = now;
                now.set(Instant::now());
            })
        });
        use_drop(move || ticks.invalidate());
        now.read();
        let tile = &self.0;
        let interaction = use_interaction();
        module(
            tile.control,
            tile.size,
            look(tile.control, tile.feeds, &tile.backlight),
            tile.live.then_some(interaction),
        )
    }
}
