use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use bk::date::CivilDate;
use zbus::zvariant::OwnedValue;

use super::listing::{Lead, Listing, Row};
use crate::apps::App;
use crate::localize::tr;

const KEPT_DAYS: usize = 7;
const LONGEST_STEP: Duration = Duration::from_secs(90);

type Day = BTreeMap<String, u64>;

fn file() -> PathBuf {
    crate::state_home().join("malaysia/screen-time.json")
}

fn saved() -> BTreeMap<String, Day> {
    std::fs::read(file())
        .ok()
        .and_then(|days| serde_json::from_slice(&days).ok())
        .unwrap_or_default()
}

fn today() -> String {
    let CivilDate { year, month, day } = CivilDate::today();
    format!("{year:04}-{month:02}-{day:02}")
}

fn locked() -> bool {
    async_io::block_on(async {
        let bus = zbus::Connection::system().await?;
        let locked: OwnedValue = bus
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
    })
    .unwrap_or(false)
}

fn add(app: String, seconds: u64) {
    static WRITING: Mutex<()> = Mutex::new(());
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    if locked() {
        return;
    }
    let mut days = saved();
    *days.entry(today()).or_default().entry(app).or_default() += seconds;
    while days.len() > KEPT_DAYS {
        days.pop_first();
    }
    let file = file();
    let written = file
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| {
            let days = serde_json::to_vec(&days).map_err(std::io::Error::other)?;
            ctappearance::replace_file(&file, &days, 0o600)
        });
    if let Err(error) = written {
        eprintln!("the screen time was not saved: {error}");
    }
}

pub(super) fn front(app: Option<String>) {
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
    let mut apps: Vec<(String, u64)> = saved()
        .remove(&today())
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
        empty: tr!("widget-screen-time-empty"),
        ..Listing::default()
    }
}
