use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bk::animation::Spring;
use bk::theme::color;
use config::Dock as Settings;
use ctdesign::ease_in_out;
use design::{
    DOCK_ATTENTION_CYCLE_MS, DOCK_ATTENTION_HOPS, DOCK_BOUNCE_HEIGHT, DOCK_BOUNCE_MS,
    DOCK_LAUNCH_TIMEOUT_MS, EXPANSION_DOCK_ENTRY_DAMPING, EXPANSION_DOCK_ENTRY_OMEGA,
    EXPANSION_DOCK_EXIT_DAMPING, EXPANSION_DOCK_EXIT_OMEGA,
};
use freya_core::prelude::*;
use torin::prelude::{Position, Size};

use crate::shared::base::apps::App as DesktopApp;
use crate::shared::base::toplevels::{Toplevel, app_windows};

pub const MAGNIFY: Duration = Duration::from_millis(120);
pub const RECENTS: usize = 3;
pub const REVEAL_STRIP: f32 = 2.0;
const HIDE: Duration = Duration::from_millis(280);
const SLIDE_TIME_CONSTANT: f32 = 0.06;
const SLIDE_LONGEST_STEP: f32 = 0.032;
const SLIDE_SETTLED: f32 = 0.5;
const POOF_PUFFS: usize = 6;
const BOUNCE: Duration = Duration::from_millis(DOCK_BOUNCE_MS);
const LAUNCH_TIMEOUT: Duration = Duration::from_millis(DOCK_LAUNCH_TIMEOUT_MS);

pub fn poof(center: (f32, f32), icon: f32, progress: f32, ink: ctdesign::Rgba) -> Element {
    let spread = ease_in_out(progress);
    let puffs = (0..POOF_PUFFS).map(|puff| {
        let angle = puff as f32 * std::f32::consts::TAU / POOF_PUFFS as f32;
        let radius = icon * (0.18 + 0.14 * spread);
        let reach = icon * 0.35 * spread;
        let (x, y) = (
            center.0 + angle.cos() * reach,
            center.1 + angle.sin() * reach,
        );
        rect()
            .position(Position::new_absolute().left(x - radius).top(y - radius))
            .width(Size::px(2.0 * radius))
            .height(Size::px(2.0 * radius))
            .corner_radius(radius)
            .background(color(ctdesign::Rgba {
                a: ink.a * 0.85 * (1.0 - progress),
                ..ink
            }))
            .into()
    });
    rect()
        .position(Position::new_absolute().left(0.0).top(0.0))
        .width(Size::fill())
        .height(Size::fill())
        .children(puffs.collect::<Vec<Element>>())
        .into()
}

pub fn hide_time(time_modifier: f32) -> Duration {
    HIDE.mul_f32(time_modifier / 0.5)
}

#[derive(Clone, Copy, PartialEq)]
pub struct Tween {
    from: f32,
    to: f32,
    since: Instant,
}

impl Tween {
    pub fn at(value: f32) -> Tween {
        Tween {
            from: value,
            to: value,
            since: Instant::now(),
        }
    }

    pub fn value(&self, now: Instant, duration: Duration) -> f32 {
        let share = match duration.is_zero() {
            true => 1.0,
            false => (now.saturating_duration_since(self.since).as_secs_f32()
                / duration.as_secs_f32())
            .min(1.0),
        };
        self.from + (self.to - self.from) * ease_in_out(share)
    }

    pub fn moving(&self, now: Instant, duration: Duration) -> bool {
        now.saturating_duration_since(self.since) < duration && self.from != self.to
    }
}

pub fn aim(tween: &mut State<Tween>, on: bool, now: Instant, duration: Duration) {
    let current = *tween.peek();
    let to = f32::from(u8::from(on));
    if current.to != to {
        tween.set(Tween {
            from: current.value(now, duration),
            to,
            since: now,
        });
    }
}

pub fn hold(tween: &mut State<Tween>, now: Instant, duration: Duration) {
    let current = *tween.peek();
    if current.moving(now, duration) {
        tween.set(Tween::at(current.value(now, duration)));
    }
}

const RISE_SETTLED: f64 = 0.001;

#[derive(Default)]
pub struct Rise {
    value: f64,
    velocity: f64,
    up: bool,
    stepped: Option<Instant>,
}

impl Rise {
    pub fn step(&mut self, up: bool, now: Instant) -> f32 {
        let (omega, damping) = match self.up {
            true => (EXPANSION_DOCK_ENTRY_OMEGA, EXPANSION_DOCK_ENTRY_DAMPING),
            false => (EXPANSION_DOCK_EXIT_OMEGA, EXPANSION_DOCK_EXIT_DAMPING),
        };
        let (omega, damping) = (f64::from(omega), f64::from(damping));
        let spring = Spring {
            mass: 1.0,
            stiffness: omega * omega,
            damping: 2.0 * damping * omega,
        };
        let elapsed = self.stepped.replace(now).map_or(0.0, |stepped| {
            now.saturating_duration_since(stepped).as_secs_f64()
        });
        let target = f64::from(u8::from(self.up));
        spring.update(&mut self.value, &mut self.velocity, target, elapsed);
        if !self.moving() {
            (self.value, self.velocity) = (target, 0.0);
        }
        self.up = up;
        self.value as f32
    }

    pub fn moving(&self) -> bool {
        let left = self.value - f64::from(u8::from(self.up));
        left.abs().max(self.velocity.abs()) > RISE_SETTLED
    }
}

struct Bounce {
    id: String,
    since: Instant,
    until: Option<Instant>,
}

#[derive(Clone, Default)]
pub struct Bounces(
    Rc<RefCell<Vec<Bounce>>>,
    Arc<Mutex<Vec<String>>>,
    Rc<RefCell<Vec<(String, Instant)>>>,
);

impl PartialEq for Bounces {
    fn eq(&self, other: &Bounces) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Bounces {
    pub fn start(&self, id: &str, now: Instant) {
        let mut bounces = self.0.borrow_mut();
        if bounces.iter().all(|bounce| bounce.id != id) {
            bounces.push(Bounce {
                id: id.to_owned(),
                since: now,
                until: None,
            });
        }
    }

    pub fn ask_attention(&self, id: String, now: Instant) {
        let mut asking = self.2.borrow_mut();
        if asking.iter().all(|(known, _)| *known != id) {
            asking.push((id, now));
        }
    }

    pub fn launching(&self, id: &str) -> bool {
        self.0
            .borrow()
            .iter()
            .any(|bounce| bounce.id == id && bounce.until.is_none())
    }

    pub fn ended(&self) -> Arc<Mutex<Vec<String>>> {
        self.1.clone()
    }

    pub fn settle(&self, toplevels: &[Toplevel], now: Instant) {
        let ended = std::mem::take(&mut *self.1.lock().unwrap());
        self.0.borrow_mut().retain_mut(|bounce| {
            let elapsed = now.saturating_duration_since(bounce.since);
            let opened = toplevels
                .iter()
                .any(|toplevel| toplevel.app_id == bounce.id)
                || ended.contains(&bounce.id);
            if bounce.until.is_none() && (opened || elapsed >= LAUNCH_TIMEOUT) {
                let cycles = elapsed.as_secs_f32() / BOUNCE.as_secs_f32();
                bounce.until = Some(bounce.since + BOUNCE.mul_f32(cycles.ceil().max(1.0)));
            }
            bounce.until.is_none_or(|until| now < until)
        });
        self.2.borrow_mut().retain(|(id, since)| {
            let waiting = app_windows(toplevels, id).next().is_some()
                && !app_windows(toplevels, id).any(|window| window.active);
            waiting || attention_lift(now.saturating_duration_since(*since)) > 0.0
        });
    }

    pub fn lift(&self, id: &str, now: Instant) -> f32 {
        let launch = self
            .0
            .borrow()
            .iter()
            .find(|bounce| bounce.id == id)
            .map_or(0.0, |bounce| {
                bounce_lift(now.saturating_duration_since(bounce.since)) * DOCK_BOUNCE_HEIGHT
            });
        let attention = self
            .2
            .borrow()
            .iter()
            .find(|(known, _)| known == id)
            .map_or(0.0, |(_, since)| {
                attention_lift(now.saturating_duration_since(*since))
            });
        launch.max(attention)
    }

    pub fn active(&self, now: Instant) -> bool {
        let [.., [start, length, _]] = DOCK_ATTENTION_HOPS;
        !self.0.borrow().is_empty()
            || self.2.borrow().iter().any(|(_, since)| {
                attention_cycle(now.saturating_duration_since(*since)) < start + length
            })
    }

    pub fn next_hop(&self, now: Instant) -> Option<Duration> {
        self.2
            .borrow()
            .iter()
            .map(|(_, since)| attention_cycle(now.saturating_duration_since(*since)))
            .reduce(f32::max)
            .map(|at| Duration::from_secs_f32((DOCK_ATTENTION_CYCLE_MS as f32 - at) / 1000.0))
    }
}

pub fn bounce_lift(elapsed: Duration) -> f32 {
    let phase = (elapsed.as_secs_f32() / BOUNCE.as_secs_f32()).fract();
    let rise = 1.0 - (2.0 * phase - 1.0).abs();
    1.0 - (1.0 - rise) * (1.0 - rise)
}

fn attention_cycle(elapsed: Duration) -> f32 {
    (elapsed.as_millis() % u128::from(DOCK_ATTENTION_CYCLE_MS)) as f32
}

fn attention_lift(elapsed: Duration) -> f32 {
    let at = attention_cycle(elapsed);
    DOCK_ATTENTION_HOPS
        .iter()
        .find(|[start, length, _]| (*start..start + length).contains(&at))
        .map_or(0.0, |[start, length, height]| {
            height * (std::f32::consts::PI * (at - start) / length).sin()
        })
}

pub fn remembered<'a>(
    recent: &[String],
    kept: &[String],
    opened: impl Iterator<Item = &'a str>,
) -> Vec<String> {
    let mut recent = recent.to_vec();
    for id in opened.filter(|id| !kept.iter().any(|kept| kept == id)) {
        recent.retain(|known| known != id);
        recent.insert(0, id.to_owned());
    }
    recent.truncate(RECENTS);
    recent
}

pub fn use_recent_apps(toplevels: State<Vec<Toplevel>>, settings: State<Settings>) {
    let running = use_hook(|| Rc::new(RefCell::new(HashSet::<String>::new())));
    use_side_effect(move || {
        let toplevels = toplevels.read();
        let mut running = running.borrow_mut();
        let settings = settings.peek();
        let opened = toplevels
            .iter()
            .map(|toplevel| toplevel.app_id.as_str())
            .filter(|id| !id.is_empty() && !running.contains(*id))
            .filter(|id| DesktopApp::find(id).is_some_and(|app| !app.entry.no_display));
        let recent = remembered(&settings.recent_apps, &settings.persistent_apps, opened);
        if recent != settings.recent_apps
            && let Err(error) = Settings::store("recent-apps", recent)
        {
            eprintln!("the Dock's recent apps are not saved: {error}");
        }
        *running = toplevels
            .iter()
            .map(|toplevel| toplevel.app_id.clone())
            .collect();
    });
}

const GROWN: f32 = 0.98;

#[derive(Default)]
pub struct Slides {
    shown: HashMap<String, f32>,
    grown: HashMap<String, (f32, u64)>,
    frame: u64,
    stepped: Option<Instant>,
    sliding: bool,
}

impl Slides {
    pub fn step(&mut self, now: Instant) -> f32 {
        let elapsed = self
            .stepped
            .map_or(0.0, |stepped| (now - stepped).as_secs_f32());
        self.frame += u64::from(self.stepped.is_some());
        self.stepped = Some(now);
        self.sliding = false;
        1.0 - (-elapsed.min(SLIDE_LONGEST_STEP) / SLIDE_TIME_CONSTANT).exp()
    }

    pub fn offset(&mut self, key: &str, target: f32, share: f32) -> f32 {
        let shown = self.shown.entry(key.to_owned()).or_insert(target);
        *shown += (target - *shown) * share;
        let offset = *shown - target;
        self.sliding |= offset.abs() > SLIDE_SETTLED;
        offset
    }

    pub fn growth(&mut self, key: &str, share: f32) -> f32 {
        let (frame, first) = (self.frame, self.frame == 0);
        let (grown, seen) = self
            .grown
            .entry(key.to_owned())
            .or_insert((f32::from(u8::from(first)), frame));
        if *seen + 1 < frame {
            *grown = 0.0;
        }
        *seen = frame;
        *grown += (1.0 - *grown) * share;
        self.sliding |= *grown < GROWN;
        grown.min(1.0)
    }

    pub fn hold(&mut self, key: &str, at: f32) {
        self.shown.insert(key.to_owned(), at);
    }

    pub fn sliding(&self) -> bool {
        self.sliding
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bounce_starts_and_ends_on_the_dock_and_peaks_halfway() {
        assert_eq!(bounce_lift(Duration::ZERO), 0.0);
        assert_eq!(bounce_lift(BOUNCE / 2), 1.0);
        assert!(bounce_lift(BOUNCE.mul_f32(0.99)) < 0.05);
    }

    #[test]
    fn an_app_that_asks_for_attention_hops_high_then_low_then_rests_until_the_next_cycle() {
        let at = |ms| attention_lift(Duration::from_millis(ms));
        let icon = design::DOCK_ICON;
        assert!((at(220) * icon - 48.0).abs() < 0.1);
        assert!((at(645) * icon - 16.0).abs() < 0.1);
        assert_eq!([at(0), at(480), at(800), at(2000)], [0.0; 4]);
        assert_eq!(at(2010 + 220), at(220));
    }

    #[test]
    fn the_dock_rises_with_expansion_however_long_it_waited_and_goes_back_down() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut rise = Rise::default();
        assert_eq!(rise.step(false, at(0)), 0.0);
        assert_eq!(rise.step(true, at(60_000)), 0.0);
        assert!((0.4..0.6).contains(&rise.step(true, at(60_085))));
        assert_eq!(rise.step(true, at(61_500)), 1.0);
        assert!(!rise.moving());
        assert_eq!(rise.step(false, at(90_000)), 1.0);
        assert!(rise.moving());
        assert_eq!(rise.step(false, at(91_500)), 0.0);
    }

    #[test]
    fn the_latest_app_opened_leads_the_three_recent_apps_unless_the_dock_keeps_it() {
        let recent = ["a", "b", "c"].map(str::to_owned);
        let kept = ["k".to_owned()];
        assert_eq!(
            remembered(&recent, &kept, ["c"].into_iter()),
            ["c", "a", "b"]
        );
        assert_eq!(
            remembered(&recent, &kept, ["k", "d"].into_iter()),
            ["d", "a", "b"]
        );
        assert_eq!(remembered(&recent, &kept, ["k"].into_iter()), recent);
    }
}
