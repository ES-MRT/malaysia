use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bk::interaction::use_interaction;
use bk::platform::Timers;
use freya_core::prelude::*;
use futures_channel::mpsc::UnboundedReceiver;
use zbus::zvariant::Value;

use super::super::Requests;
use super::super::status::Glyph;
use super::tiles::{Look, Tile, look, module};
use crate::localize::tr;
use crate::notifications::{FDO_NAME, FDO_PATH};

const TIMER: Duration = Duration::from_secs(60);
const TICK: Duration = Duration::from_secs(1);

struct Clocks {
    timer_ends: Option<Instant>,
    stopwatch_started: Option<Instant>,
    stopwatch_kept: Duration,
}

static CLOCKS: Mutex<Clocks> = Mutex::new(Clocks {
    timer_ends: None,
    stopwatch_started: None,
    stopwatch_kept: Duration::ZERO,
});

fn clocks() -> MutexGuard<'static, Clocks> {
    CLOCKS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(in crate::menubar) fn clock_text(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub(in crate::menubar) fn timer_left() -> Option<u64> {
    clocks()
        .timer_ends
        .map(|ends| ends.saturating_duration_since(Instant::now()))
        .map(|left| left.as_secs() + u64::from(left.subsec_nanos() > 0))
}

pub(super) fn timer(glyph: Glyph) -> Look {
    let running = timer_left().filter(|left| *left > 0);
    Look::toggle(
        glyph,
        running.is_some(),
        running.map(clock_text),
        toggle_timer,
    )
}

static TIMER_CHANGES: Requests<()> = Requests::new();

pub(in crate::menubar) fn timer_changes() -> UnboundedReceiver<()> {
    TIMER_CHANGES.receiver()
}

fn toggle_timer() {
    match timer_left() {
        Some(1..) => stop_timer(),
        _ => start_timer(),
    }
}

pub(in crate::menubar) fn stop_timer() {
    clocks().timer_ends = None;
    TIMER_CHANGES.send_all(());
}

pub(in crate::menubar) fn start_timer() {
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

pub(crate) fn notify(app: &str, icon: &str, summary: &str, body: &str) -> zbus::Result<()> {
    super::super::bus::session()?
        .call_method(
            Some(FDO_NAME),
            FDO_PATH,
            Some(FDO_NAME),
            "Notify",
            &(
                app,
                0u32,
                icon,
                summary,
                body,
                Vec::<&str>::new(),
                HashMap::<&str, Value>::new(),
                -1i32,
            ),
        )
        .map(drop)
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
