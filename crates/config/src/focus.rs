use std::collections::BTreeMap;
use std::io;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

use crate::displays::{local_time, next_time};
use crate::local_minute;

const DOMAIN: &str = "focus";

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Focuses {
    pub manual: String,
    pub manual_until: i64,
    #[serde(deserialize_with = "crate::tolerant_entries")]
    pub modes: BTreeMap<String, Focus>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Focus {
    pub silences: bool,
    pub apps: Vec<String>,
    pub urgent: bool,
    pub schedules: Vec<Schedule>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Schedule {
    pub on: bool,
    pub from: u16,
    pub to: u16,
    pub days: [bool; 7],
}

impl Default for Focus {
    fn default() -> Focus {
        Focus {
            silences: false,
            apps: Vec::new(),
            urgent: true,
            schedules: vec![Schedule {
                on: false,
                ..Schedule::default()
            }],
        }
    }
}

impl Default for Schedule {
    fn default() -> Schedule {
        Schedule {
            on: true,
            from: 9 * 60,
            to: 17 * 60,
            days: [true; 7],
        }
    }
}

impl Focus {
    pub fn lets_through(&self, app_id: &str, urgent: bool) -> bool {
        (self.urgent && urgent) || self.apps.iter().any(|app| app == app_id) != self.silences
    }
}

impl Schedule {
    fn covers(&self, weekday: usize, minute: u16) -> bool {
        let yesterday = (weekday + self.days.len() - 1) % self.days.len();
        self.on
            && match self.from < self.to {
                true => self.days[weekday] && (self.from..self.to).contains(&minute),
                false => {
                    (self.days[weekday] && minute >= self.from)
                        || (self.days[yesterday] && minute < self.to)
                }
            }
    }
}

impl Focuses {
    pub const DO_NOT_DISTURB: &str = "do-not-disturb";
    pub const KINDS: [&str; 4] = [Focuses::DO_NOT_DISTURB, "sleep", "work", "personal"];

    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "manual",
            ValueKind::Text,
            "The Focus turned on by hand (do-not-disturb, sleep, work or personal), or empty for none; it wins over the schedules until manual-until.",
        ),
        Setting::new(
            "manual-until",
            ValueKind::Integer(0, i64::MAX),
            "Unix time in seconds until which manual wins over the schedules; a past time lets the schedules decide.",
        ),
        Setting::new(
            "modes",
            ValueKind::Table,
            "The settings of each Focus, by its name: apps (app ids), silences (apps are the silenced ones instead of the allowed ones), urgent (urgent notifications of any app come through) and schedules (on, from and to as minutes of the day, and days from Sunday to Saturday).",
        ),
    ];

    pub fn load() -> Focuses {
        crate::load(DOMAIN)
    }

    pub fn added(&self) -> impl Iterator<Item = &'static str> {
        Focuses::KINDS
            .into_iter()
            .filter(|kind| *kind == Focuses::DO_NOT_DISTURB || self.modes.contains_key(*kind))
    }

    pub fn mode(&self, kind: &str) -> Focus {
        self.modes.get(kind).cloned().unwrap_or_default()
    }

    pub fn current(&self) -> Option<&'static str> {
        let (weekday, minute, now) = moment();
        if now >= self.manual_until {
            return self.scheduled(weekday, minute, now).map(|(kind, _)| kind);
        }
        self.added().find(|kind| *kind == self.manual)
    }

    fn scheduled(&self, weekday: usize, minute: u16, now: i64) -> Option<(&'static str, i64)> {
        self.added().find_map(|kind| {
            self.mode(kind)
                .schedules
                .iter()
                .find(|schedule| schedule.covers(weekday, minute))
                .map(|schedule| (kind, next_time(schedule.to, minute, now)))
        })
    }

    pub fn turn_on(kind: &str, until: i64) -> io::Result<()> {
        store_manual(kind, until)
    }

    pub fn turn_off() -> io::Result<()> {
        let (weekday, minute, now) = moment();
        let ends = Focuses::load().scheduled(weekday, minute, now);
        store_manual("", ends.map_or(0, |(_, ends)| ends))
    }

    pub fn follow_schedules() -> io::Result<()> {
        store_manual("", 0)
    }

    pub fn store_mode(kind: &str, focus: &Focus) -> io::Result<()> {
        let table = toml::Value::try_from(focus).map_err(io::Error::other)?;
        crate::store_at(DOMAIN, &["modes", kind], table)
    }

    pub fn remove_mode(kind: &str) -> io::Result<()> {
        crate::edit(DOMAIN, |table| {
            if let Some(modes) = table.get_mut("modes").and_then(toml::Value::as_table_mut) {
                modes.remove(kind);
            }
        })
    }
}

fn store_manual(kind: &str, until: i64) -> io::Result<()> {
    crate::edit(DOMAIN, |table| {
        table.insert("manual".to_owned(), kind.into());
        table.insert("manual-until".to_owned(), until.into());
    })
}

fn moment() -> (usize, u16, i64) {
    let (minute, now) = local_minute();
    let weekday = usize::try_from(local_time(now).tm_wday).unwrap_or_default();
    (weekday, minute, now)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONDAY: usize = 1;
    const TUESDAY: usize = 2;
    const NOW: i64 = 1_000_020;

    fn with(schedule: Schedule) -> Focuses {
        let focus = Focus {
            schedules: vec![schedule],
            ..Focus::default()
        };
        Focuses {
            modes: [("work".to_owned(), focus)].into(),
            ..Focuses::default()
        }
    }

    fn only(day: usize, from: u16, to: u16) -> Schedule {
        Schedule {
            on: true,
            from,
            to,
            days: std::array::from_fn(|index| index == day),
        }
    }

    #[test]
    fn a_focus_with_a_bad_value_keeps_its_other_ones() {
        let stored = "[modes.work]\nurgent = 3\napps = [\"org.lab.Mail\"]";
        let focuses: Focuses = toml::from_str(stored).unwrap();
        assert_eq!(focuses.mode("work").apps, ["org.lab.Mail"]);
    }

    #[test]
    fn a_schedule_turns_its_focus_on_only_on_its_days_and_ends_at_its_hour() {
        let focuses = with(only(MONDAY, 540, 1020));
        assert_eq!(
            focuses.scheduled(MONDAY, 1000, NOW),
            Some(("work", NOW + 20 * 60))
        );
        assert_eq!(focuses.scheduled(MONDAY, 1020, NOW), None);
        assert_eq!(focuses.scheduled(TUESDAY, 600, NOW), None);
    }

    #[test]
    fn a_schedule_past_midnight_belongs_to_the_day_it_starts() {
        let focuses = with(only(MONDAY, 1380, 420));
        assert!(focuses.scheduled(MONDAY, 1400, NOW).is_some());
        assert!(focuses.scheduled(TUESDAY, 60, NOW).is_some());
        assert_eq!(focuses.scheduled(MONDAY, 60, NOW), None);
        assert_eq!(focuses.scheduled(TUESDAY, 1400, NOW), None);
    }

    #[test]
    fn the_hand_wins_over_the_schedule_until_its_time() {
        let mut focuses = with(Schedule {
            from: 0,
            to: 0,
            ..Schedule::default()
        });
        assert_eq!(focuses.current(), Some("work"));
        focuses.manual_until = i64::MAX;
        assert_eq!(focuses.current(), None);
        focuses.manual = Focuses::DO_NOT_DISTURB.to_owned();
        assert_eq!(focuses.current(), Some(Focuses::DO_NOT_DISTURB));
        focuses.manual_until = 1;
        assert_eq!(focuses.current(), Some("work"));
    }

    #[test]
    fn a_focus_lets_through_its_apps_or_every_app_but_the_silenced_ones() {
        let mut focus = Focus {
            apps: vec!["mail".to_owned()],
            ..Focus::default()
        };
        assert!(focus.lets_through("mail", false) && !focus.lets_through("chat", false));
        assert!(focus.lets_through("chat", true));
        focus.silences = true;
        focus.urgent = false;
        assert!(!focus.lets_through("mail", true) && focus.lets_through("chat", false));
    }

    #[test]
    fn a_stored_focus_reads_back() {
        let focuses = with(only(MONDAY, 540, 1020));
        let table = toml::Table::try_from(&focuses).unwrap();
        assert_eq!(table.try_into::<Focuses>().unwrap(), focuses);
    }
}
