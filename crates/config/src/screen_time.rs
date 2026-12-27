use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

const DOMAIN: &str = "screen-time";
const KEPT_DAYS: i32 = 7;
const NOON: i32 = 12;
const LAST_MINUTE: i64 = 1439;

pub type Day = BTreeMap<String, u64>;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct ScreenTime {
    pub app_activity: bool,
    pub downtime: bool,
    pub downtime_from: u16,
    pub downtime_to: u16,
    pub always_allowed: Vec<String>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub limits: BTreeMap<String, u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Notice {
    Limit(u16),
    Downtime,
}

impl Default for ScreenTime {
    fn default() -> ScreenTime {
        ScreenTime {
            app_activity: false,
            downtime: false,
            downtime_from: 22 * 60,
            downtime_to: 7 * 60,
            always_allowed: Vec::new(),
            limits: BTreeMap::new(),
        }
    }
}

impl ScreenTime {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "app-activity",
            ValueKind::Switch,
            "Whether the seconds each app is in front are kept on this computer for seven days. Only the person at the computer changes it.",
        )
        .read_only(),
        Setting::new(
            "downtime",
            ValueKind::Switch,
            "A notification appears when an app is used in the downtime hours, unless it is always allowed.",
        ),
        Setting::new(
            "downtime-from",
            ValueKind::Integer(0, LAST_MINUTE),
            "Minute of the day downtime starts at.",
        ),
        Setting::new(
            "downtime-to",
            ValueKind::Integer(0, LAST_MINUTE),
            "Minute of the day downtime ends at.",
        ),
        Setting::new(
            "always-allowed",
            ValueKind::List,
            "Apps that downtime does not notify about, by app id.",
        ),
        Setting::new(
            "limits",
            ValueKind::Table,
            "Minutes a day per app, by app id; a notification appears when an app reaches them.",
        ),
    ];

    pub fn load() -> ScreenTime {
        crate::load(DOMAIN)
    }

    pub fn store_limit(app_id: &str, minutes: Option<u16>) -> io::Result<()> {
        match minutes {
            Some(minutes) => {
                crate::store_at(DOMAIN, &["limits", app_id], i64::from(minutes).into())
            }
            None => crate::edit(DOMAIN, |table| {
                if let Some(toml::Value::Table(limits)) = table.get_mut("limits") {
                    limits.remove(app_id);
                }
            }),
        }
    }

    pub fn notices(&self, app_id: &str, seconds_today: u64, minute: u16) -> Vec<Notice> {
        let limit = self
            .limits
            .get(app_id)
            .filter(|minutes| seconds_today >= u64::from(**minutes) * 60)
            .map(|minutes| Notice::Limit(*minutes));
        let resting = self.downtime
            && crate::displays::within(self.downtime_from, self.downtime_to, minute)
            && !self.always_allowed.iter().any(|allowed| allowed == app_id);
        limit
            .into_iter()
            .chain(resting.then_some(Notice::Downtime))
            .collect()
    }
}

pub fn usage_path() -> Option<PathBuf> {
    Some(ctappearance::data_dir().join("screen-time.toml"))
}

fn screen_on_path() -> PathBuf {
    ctappearance::data_dir().join("screen-on.toml")
}

fn day(days_ago: i32) -> String {
    let (_, now) = crate::local_minute();
    let mut date = crate::local_time(now);
    date.tm_mday -= days_ago;
    date.tm_hour = NOON;
    date.tm_isdst = -1;
    unsafe { libc::mktime(&mut date) };
    date_name(&date)
}

fn date_name(date: &libc::tm) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.tm_year + 1900,
        date.tm_mon + 1,
        date.tm_mday
    )
}

pub fn day_of(seconds: i64) -> String {
    date_name(&crate::local_time(seconds))
}

pub fn today() -> String {
    day(0)
}

pub fn kept_days() -> Vec<String> {
    (0..KEPT_DAYS).rev().map(day).collect()
}

fn usage() -> io::Result<BTreeMap<String, Day>> {
    let path = usage_path().ok_or(io::ErrorKind::NotFound)?;
    days_in(std::fs::read_to_string(path))
}

pub(crate) fn days_in(read: io::Result<String>) -> io::Result<BTreeMap<String, Day>> {
    match read {
        Ok(days) => toml::from_str(&days).map_err(io::Error::other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(error) => Err(error),
    }
}

fn week_of(mut days: BTreeMap<String, Day>) -> Vec<Day> {
    kept_days()
        .iter()
        .map(|day| days.remove(day).unwrap_or_default())
        .collect()
}

pub fn week_of_usage() -> Vec<Day> {
    week_of(usage().unwrap_or_default())
}

pub fn week_of_screen_on() -> Vec<Day> {
    week_of(days_in(std::fs::read_to_string(screen_on_path())).unwrap_or_default())
}

pub fn record_usage(app_id: &str, seconds: u64) -> io::Result<u64> {
    record(
        &usage_path().ok_or(io::ErrorKind::NotFound)?,
        app_id,
        seconds,
    )
}

pub fn record_screen_on(seconds: u64) -> io::Result<u64> {
    let (minute, _) = crate::local_minute();
    record(&screen_on_path(), &format!("{:02}", minute / 60), seconds)
}

pub(crate) fn record(path: &Path, key: &str, seconds: u64) -> io::Result<u64> {
    let mut days = days_in(std::fs::read_to_string(path))?;
    let total = add(&mut days, &today(), &day(KEPT_DAYS - 1), key, seconds);
    let text = toml::to_string(&days).map_err(io::Error::other)?;
    ctappearance::replace_file(path, text.as_bytes(), 0o600)?;
    Ok(total)
}

pub fn delete_usage() -> io::Result<()> {
    let path = usage_path().ok_or(io::ErrorKind::NotFound)?;
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn add(
    days: &mut BTreeMap<String, Day>,
    today: &str,
    oldest: &str,
    app_id: &str,
    seconds: u64,
) -> u64 {
    days.retain(|day, _| day.as_str() >= oldest && day.as_str() <= today);
    let used = days
        .entry(today.to_owned())
        .or_default()
        .entry(app_id.to_owned())
        .or_default();
    *used += seconds;
    *used
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_add_up_per_app_and_days_out_of_the_week_are_dropped() {
        let mut days: BTreeMap<String, Day> =
            toml::from_str("[2026-12-16]\n\"org.lab.Mail\" = 5\n[2026-12-17]\n\"org.lab.Mail\" = 7\n[2027-01-05]\n\"org.lab.Mail\" = 9\n")
                .unwrap();
        for expected in [30, 60] {
            let total = add(&mut days, "2026-12-23", "2026-12-17", "org.lab.Mail", 30);
            assert_eq!(total, expected);
        }
        let kept: Vec<&str> = days.keys().map(String::as_str).collect();
        assert_eq!(kept, ["2026-12-17", "2026-12-23"]);
        let text = toml::to_string(&days).unwrap();
        assert_eq!(
            toml::from_str::<BTreeMap<String, Day>>(&text).unwrap(),
            days
        );
    }

    #[test]
    fn a_usage_file_that_cannot_be_read_is_an_error_and_a_missing_one_is_empty() {
        assert!(days_in(Ok("[2026-12-24]\nfoot = -5\n".to_owned())).is_err());
        assert!(days_in(Err(io::ErrorKind::PermissionDenied.into())).is_err());
        assert!(days_in(Err(io::ErrorKind::NotFound.into())).is_ok_and(|days| days.is_empty()));
    }

    #[test]
    fn a_limit_is_noticed_when_reached_and_downtime_across_midnight_spares_allowed_apps() {
        let settings = ScreenTime {
            downtime: true,
            always_allowed: vec!["org.lab.Phone".to_owned()],
            limits: [("org.lab.Phone".to_owned(), 30)].into(),
            ..ScreenTime::default()
        };
        assert_eq!(settings.notices("org.lab.Phone", 1799, 23 * 60), []);
        assert_eq!(
            settings.notices("org.lab.Phone", 1800, 23 * 60),
            [Notice::Limit(30)]
        );
        for (minute, notices) in [
            (23 * 60, vec![Notice::Downtime]),
            (6 * 60, vec![Notice::Downtime]),
            (7 * 60, vec![]),
            (12 * 60, vec![]),
        ] {
            assert_eq!(settings.notices("org.lab.Mail", 9000, minute), notices);
        }
    }
}
