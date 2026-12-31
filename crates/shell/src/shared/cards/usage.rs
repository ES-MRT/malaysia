use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use config::{Notice, ScreenTime};
use services::bus::system;
use zbus::zvariant::OwnedValue;

use super::listing::{Lead, Listing, Row};
use crate::localize::tr;
use crate::shared::base::apps::App;
use crate::shared::orders::notify;

const LAST_MINUTES: u16 = 5;
const LONGEST_STEP: Duration = Duration::from_secs(90);

pub(crate) fn warn_of_time_limit() {
    static WARNED: AtomicBool = AtomicBool::new(false);
    let ending = config::minutes_left().filter(|left| (1..=LAST_MINUTES).contains(left));
    if WARNED.swap(ending.is_some(), Ordering::Relaxed) {
        return;
    }
    if let Some(minutes) = ending
        && let Err(error) = notify(
            tr!("screen-time"),
            "",
            tr!("time-limit-ending"),
            &tr!("time-limit-ending-body", minutes = minutes),
        )
    {
        eprintln!("the end of the time was not told: {error}");
    }
}

pub async fn locked() -> bool {
    async {
        let bus = system()?;
        let locked: OwnedValue = bus
            .inner()
            .call_method(
                Some("org.freedesktop.login1"),
                "/org/freedesktop/login1/session/auto",
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &("org.freedesktop.login1.Session", "LockedHint"),
            )
            .await?
            .body()
            .deserialize()?;
        zbus::Result::Ok(bool::try_from(locked).unwrap_or(false))
    }
    .await
    .unwrap_or(false)
}

fn add(app: String, seconds: u64) {
    static WRITING: Mutex<()> = Mutex::new(());
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let settings = ScreenTime::load();
    if !settings.app_activity || async_io::block_on(locked()) {
        return;
    }
    let used = match config::record_usage(&app, seconds) {
        Ok(used) => used,
        Err(error) => {
            eprintln!("the screen time was not saved: {error}");
            return;
        }
    };
    let (minute, _) = config::local_minute();
    for notice in settings.notices(&app, used, minute) {
        remind(&app, notice);
    }
}

fn remind(app: &str, notice: Notice) {
    static SHOWN: Mutex<BTreeSet<(String, String, Notice)>> = Mutex::new(BTreeSet::new());
    let day = config::today();
    let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
    shown.retain(|(shown_day, ..)| *shown_day == day);
    if !shown.insert((day, app.to_owned(), notice)) {
        return;
    }
    let name = App::find(app).map_or_else(|| app.to_owned(), |app| app.name);
    let (summary, body) = match notice {
        Notice::Limit(minutes) => (
            tr!("screen-time-limit"),
            tr!(
                "screen-time-limit-body",
                time = duration(u64::from(minutes) * 60),
                app = name
            ),
        ),
        Notice::Downtime => (
            tr!("screen-time-downtime"),
            tr!("screen-time-downtime-body", app = name),
        ),
    };
    if let Err(error) = notify(tr!("screen-time"), "", summary, &body) {
        eprintln!("the screen time notification was not posted: {error}");
    }
}

pub(crate) fn front(app: Option<String>) {
    static FRONT: Mutex<Option<(String, Instant)>> = Mutex::new(None);
    let mut front = FRONT.lock().unwrap_or_else(PoisonError::into_inner);
    let since = front.as_ref().map(|(_, since)| since.elapsed());
    let same = front.as_ref().map(|(app, _)| app) == app.as_ref();
    if same && since.is_none_or(|since| since < Duration::from_secs(30)) {
        return;
    }
    let before = std::mem::replace(&mut *front, app.map(|app| (app, Instant::now())));
    let seconds = since.map_or(0, |since| since.min(LONGEST_STEP).as_secs());
    if let Some((app, _)) = before.filter(|_| seconds > 0) {
        std::thread::spawn(move || add(app, seconds));
    }
}

fn duration(seconds: u64) -> String {
    let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
    tr!("widget-duration", hours = hours, minutes = minutes)
}

pub(super) fn listing() -> Listing {
    let mut week = config::week_of_usage();
    let days = week.iter().map(|day| day.values().sum()).collect();
    let mut apps: Vec<(String, u64)> = week
        .pop()
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, seconds)| *seconds >= 60)
        .collect();
    apps.sort_by_key(|(_, seconds)| std::cmp::Reverse(*seconds));
    Listing {
        heading: tr!("widget-screen-time").to_owned(),
        note: duration(apps.iter().map(|(_, seconds)| seconds).sum()),
        rows: apps
            .into_iter()
            .take(super::listing::MOST_ROWS)
            .map(|(id, seconds)| {
                let app = App::find(&id);
                Row {
                    lead: match app.as_ref().and_then(App::icon) {
                        Some(icon) => Lead::Icon(icon),
                        None => Lead::None,
                    },
                    title: app.map_or(id, |app| app.name),
                    note: duration(seconds),
                    ..Row::default()
                }
            })
            .collect(),
        days,
        empty: tr!("widget-screen-time-empty"),
        ..Listing::default()
    }
}
