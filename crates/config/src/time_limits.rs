use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::displays::{local_minute, within};
use crate::screen_time::{days_in, record, today};

const FOLDER: &str = "/var/lib/malaysia/time-limits";
const USED: &str = "session";
const MINUTES_A_DAY: u16 = 24 * 60;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct TimeLimits {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily_minutes: Option<u16>,
    pub bedtime: bool,
    pub bedtime_from: u16,
    pub bedtime_to: u16,
}

impl Default for TimeLimits {
    fn default() -> TimeLimits {
        TimeLimits {
            daily_minutes: None,
            bedtime: false,
            bedtime_from: 21 * 60,
            bedtime_to: 7 * 60,
        }
    }
}

impl TimeLimits {
    pub fn of(user: u32) -> TimeLimits {
        limits_in(std::fs::read_to_string(format!("{FOLDER}/{user}.toml")))
    }

    pub fn written(&self) -> String {
        match self.daily_minutes.is_some() || self.bedtime {
            true => toml::to_string(self).unwrap_or_default(),
            false => String::new(),
        }
    }

    fn left(&self, used_seconds: u64, minute: u16) -> Option<u16> {
        let used = u16::try_from(used_seconds / 60).unwrap_or(u16::MAX);
        let today = self
            .daily_minutes
            .map(|minutes| minutes.saturating_sub(used));
        let awake =
            self.bedtime.then(
                || match within(self.bedtime_from, self.bedtime_to, minute) {
                    true => 0,
                    false => (self.bedtime_from + MINUTES_A_DAY - minute) % MINUTES_A_DAY,
                },
            );
        today.into_iter().chain(awake).min()
    }
}

fn limits_in(file: io::Result<String>) -> TimeLimits {
    let limits = match file.as_deref().map_err(io::Error::kind) {
        Ok(limits) => toml::from_str(limits).ok(),
        Err(io::ErrorKind::PermissionDenied | io::ErrorKind::InvalidData) => None,
        Err(_) => Some(TimeLimits::default()),
    };
    limits.unwrap_or(TimeLimits {
        daily_minutes: Some(0),
        ..TimeLimits::default()
    })
}

fn own() -> TimeLimits {
    TimeLimits::of(unsafe { libc::getuid() })
}

fn used_path() -> PathBuf {
    ctappearance::data_dir().join("time-used.toml")
}

fn used_on(day: &str, count: io::Result<String>) -> u64 {
    days_in(count).map_or(u64::MAX, |days| {
        let used = days.get(day).and_then(|day| day.get(USED));
        used.copied().unwrap_or_default()
    })
}

pub fn minutes_left() -> Option<u16> {
    let used = used_on(&today(), std::fs::read_to_string(used_path()));
    own().left(used, local_minute().0)
}

pub fn spend(seconds: u64) -> io::Result<Option<u16>> {
    let limits = own();
    let used = match limits.daily_minutes {
        Some(_) => record(&used_path(), USED, seconds)?,
        None => 0,
    };
    Ok(limits.left(used, local_minute().0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shorter_of_the_daily_time_and_the_time_to_bedtime_is_left() {
        let limits = TimeLimits {
            daily_minutes: Some(120),
            bedtime: true,
            ..TimeLimits::default()
        };
        assert_eq!(limits.left(30 * 60, 15 * 60), Some(90));
        assert_eq!(limits.left(0, 20 * 60 + 50), Some(10));
        assert_eq!(limits.left(0, 23 * 60), Some(0));
        assert_eq!(limits.left(3 * 3600, 15 * 60), Some(0));
        assert_eq!(TimeLimits::default().left(u64::MAX, 0), None);
    }

    #[test]
    fn a_count_that_cannot_be_read_leaves_no_time_and_a_missing_one_leaves_it_all() {
        let limits = TimeLimits {
            daily_minutes: Some(120),
            ..TimeLimits::default()
        };
        let left = |limits: TimeLimits, count| limits.left(used_on("2026-12-28", count), 12 * 60);
        let counted = "[2026-12-28]\nsession = 1800\n".to_owned();
        assert_eq!(left(limits, Ok(counted)), Some(90));
        assert_eq!(left(limits, Err(io::ErrorKind::NotFound.into())), Some(120));
        for unreadable in [
            Err(io::ErrorKind::PermissionDenied.into()),
            Err(io::ErrorKind::IsADirectory.into()),
            Ok("[2026-12-28]\nsession = -5\n".to_owned()),
        ] {
            assert_eq!(left(limits, unreadable), Some(0));
        }
        let unlimited = TimeLimits::default();
        assert_eq!(
            left(unlimited, Err(io::ErrorKind::PermissionDenied.into())),
            None
        );
    }

    #[test]
    fn limits_that_cannot_be_read_leave_no_time_and_missing_ones_leave_it_all() {
        let left = |file| limits_in(file).left(0, 12 * 60);
        for not_the_files_fault in [libc::ENOENT, libc::EMFILE, libc::ENOMEM] {
            assert_eq!(
                left(Err(io::Error::from_raw_os_error(not_the_files_fault))),
                None
            );
        }
        assert_eq!(left(Ok("daily-minutes = 90\n".to_owned())), Some(90));
        for unreadable in [
            Err(io::ErrorKind::PermissionDenied.into()),
            Err(io::ErrorKind::InvalidData.into()),
            Ok("daily-minutes = -5\n".to_owned()),
        ] {
            assert_eq!(left(unreadable), Some(0));
        }
    }

    #[test]
    fn limits_come_back_as_written_and_none_are_written_as_nothing() {
        let limits = TimeLimits {
            daily_minutes: Some(90),
            ..TimeLimits::default()
        };
        assert_eq!(toml::from_str::<TimeLimits>(&limits.written()), Ok(limits));
        assert_eq!(TimeLimits::default().written(), "");
    }
}
