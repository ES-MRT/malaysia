use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use bk::date::days_in_month;
use config::WidgetKind;
use tz::UtcDateTime;

use super::clock::{now, offset};
use super::files::{entries, folder, has_extension, text_within};

pub(super) const DAY: i64 = 86_400;
const WEEKDAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
const LONGEST_CALENDAR: u64 = 1 << 24;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Event {
    pub(super) title: String,
    pub(super) place: String,
    pub(super) start: i64,
    pub(super) end: i64,
    pub(super) whole_day: bool,
    pub(super) calendar: usize,
}

impl Event {
    pub(super) fn day(&self, today: i64) -> i64 {
        self.start.div_euclid(DAY).max(today)
    }
}

struct Rule {
    frequency: String,
    interval: i64,
    count: Option<usize>,
    until: Option<i64>,
    weekdays: Vec<(i64, i64)>,
    month_days: Vec<i64>,
}

pub(super) fn civil(day: i64) -> (i64, i64, i64) {
    UtcDateTime::from_timespec(day * DAY, 0).map_or((1970, 1, 1), |date| {
        (
            i64::from(date.year()),
            i64::from(date.month()),
            i64::from(date.month_day()),
        )
    })
}

pub(super) fn weekday_of(day: i64) -> i64 {
    (day + 3).rem_euclid(7)
}

fn moment(value: &str) -> Option<(i64, bool)> {
    let number = |from: usize, to: usize| value.get(from..to)?.parse::<u8>().ok();
    let year = value.get(0..4)?.parse().ok()?;
    let whole_day = !value.contains('T');
    let (hour, minute, second) = match whole_day {
        true => (0, 0, 0),
        false => (number(9, 11)?, number(11, 13)?, number(13, 15)?),
    };
    let written = UtcDateTime::new(
        year,
        number(4, 6)?,
        number(6, 8)?,
        hour,
        minute,
        second.min(59),
        0,
    )
    .ok()?
    .unix_time();
    Some((written, whole_day))
}

fn local(written: i64, zone: Option<&str>) -> i64 {
    let Some(zone) = zone else {
        return written;
    };
    let guess = written - offset(zone, written);
    let instant = written - offset(zone, guess);
    instant + offset("", instant)
}

fn length(value: &str) -> i64 {
    let mut total = 0;
    let mut number = 0;
    for sign in value.chars() {
        match sign {
            '0'..='9' => number = number * 10 + i64::from(sign as u8 - b'0'),
            _ => {
                let unit = match sign {
                    'W' => 7 * DAY,
                    'D' => DAY,
                    'H' => 3600,
                    'M' => 60,
                    'S' => 1,
                    _ => 0,
                };
                total += number * unit;
                number = 0;
            }
        }
    }
    total
}

impl Rule {
    fn parse(value: &str, zone: Option<&str>) -> Rule {
        let parts: HashMap<&str, &str> = value
            .split(';')
            .filter_map(|part| part.split_once('='))
            .collect();
        let list = |name: &str| parts.get(name).into_iter().flat_map(|list| list.split(','));
        Rule {
            frequency: parts.get("FREQ").copied().unwrap_or_default().to_owned(),
            interval: parts
                .get("INTERVAL")
                .and_then(|interval| interval.parse().ok())
                .unwrap_or(1)
                .max(1),
            count: parts.get("COUNT").and_then(|count| count.parse().ok()),
            until: parts.get("UNTIL").and_then(|until| {
                let written = moment(until)?.0;
                let ahead = match until.ends_with('Z') {
                    true => offset(zone.unwrap_or_default(), written),
                    false => 0,
                };
                Some((written + ahead).div_euclid(DAY))
            }),
            weekdays: list("BYDAY")
                .filter_map(|day| {
                    let (nth, name) = day.split_at_checked(day.len().checked_sub(2)?)?;
                    let weekday = WEEKDAYS.iter().position(|weekday| *weekday == name)?;
                    Some((nth.parse().unwrap_or(0), weekday as i64))
                })
                .collect(),
            month_days: list("BYMONTHDAY")
                .filter_map(|day| day.parse().ok())
                .collect(),
        }
    }

    fn falls_on(&self, first: i64, day: i64) -> bool {
        let (first_year, first_month, first_day) = civil(first);
        let (year, month, month_day) = civil(day);
        let month_length = i64::from(days_in_month(year as i32, month as u32));
        let on_weekday = || {
            let named = self.weekdays.iter().any(|&(nth, weekday)| {
                weekday == weekday_of(day)
                    && (nth == 0
                        || nth == (month_day - 1) / 7 + 1
                        || nth == -((month_length - month_day) / 7 + 1))
            });
            self.weekdays.is_empty() && weekday_of(day) == weekday_of(first) || named
        };
        let on_month_day = || match (self.month_days.is_empty(), self.weekdays.is_empty()) {
            (true, true) => month_day == first_day,
            (true, false) => on_weekday(),
            _ => self
                .month_days
                .iter()
                .any(|&wanted| wanted == month_day || wanted == month_day - month_length - 1),
        };
        match &*self.frequency {
            "DAILY" => {
                (day - first) % self.interval == 0 && (self.weekdays.is_empty() || on_weekday())
            }
            "WEEKLY" => {
                let monday = |day: i64| day - weekday_of(day);
                (monday(day) - monday(first)) / 7 % self.interval == 0 && on_weekday()
            }
            "MONTHLY" => {
                (12 * (year - first_year) + month - first_month) % self.interval == 0
                    && on_month_day()
            }
            "YEARLY" => {
                (year - first_year) % self.interval == 0 && month == first_month && on_month_day()
            }
            _ => false,
        }
    }

    fn days(&self, first: i64, from: i64, to: i64) -> Vec<i64> {
        let to = self.until.map_or(to, |until| until.min(to));
        let start = match self.count {
            Some(_) => first,
            None => from.max(first),
        };
        (start..=to)
            .filter(|&day| day == first || self.falls_on(first, day))
            .take(self.count.unwrap_or(usize::MAX))
            .filter(|&day| day >= from)
            .collect()
    }
}

fn plain(value: &str) -> String {
    value
        .replace("\\n", " ")
        .replace("\\N", " ")
        .replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\\\", "\\")
}

fn events_in(calendar: &str, number: usize, from: i64, to: i64) -> Vec<Event> {
    let calendar_text = calendar.replace("\r\n", "\n").replace("\n ", "");
    let calendar_text = calendar_text.replace("\n\t", "");
    let mut found: Vec<(String, bool, Vec<Event>)> = Vec::new();
    let mut moved: HashSet<(String, i64)> = HashSet::new();
    for event in calendar_text.split("BEGIN:VEVENT").skip(1) {
        let event = event.split("END:VEVENT").next().unwrap_or_default();
        let event = event.split("BEGIN:VALARM").next().unwrap_or_default();
        let fields: Vec<(&str, Option<&str>, &str)> = event
            .lines()
            .filter_map(|line| {
                let (name, value) = line.split_once(':')?;
                let mut parts = name.split(';');
                let name = parts.next()?;
                let value = value.trim();
                let zone = match value.ends_with('Z') {
                    true => Some("UTC"),
                    false => parts
                        .find_map(|part| part.strip_prefix("TZID="))
                        .filter(|_| value.contains('T')),
                };
                Some((name, zone.map(|zone| zone.trim_matches('"')), value))
            })
            .collect();
        let field = |wanted: &str| fields.iter().find(|(name, ..)| *name == wanted);
        let time = |wanted: &str| {
            let (_, zone, value) = field(wanted)?;
            let (written, whole_day) = moment(value)?;
            Some((local(written, *zone), whole_day))
        };
        let Some((_, zone, starts)) = field("DTSTART") else {
            continue;
        };
        let Some((written, whole_day)) = moment(starts) else {
            continue;
        };
        let start = local(written, *zone);
        let lasts = match (time("DTEND"), field("DURATION")) {
            (Some((end, _)), _) => end - start,
            (None, Some((.., duration))) => length(duration),
            (None, None) if whole_day => DAY,
            (None, None) => 0,
        };
        let uid = field("UID").map_or(String::new(), |(.., uid)| (*uid).to_owned());
        let instead = time("RECURRENCE-ID");
        if let Some((day, _)) = instead {
            moved.insert((uid.clone(), day.div_euclid(DAY)));
        }
        if field("STATUS").is_some_and(|(.., status)| *status == "CANCELLED") {
            continue;
        }
        let (first, clock) = (written.div_euclid(DAY), written.rem_euclid(DAY));
        let skipped: HashSet<i64> = fields
            .iter()
            .filter(|(name, ..)| *name == "EXDATE")
            .flat_map(|(_, zone, days)| {
                let days = days.split(',').filter_map(moment);
                days.map(|(day, _)| local(day, *zone).div_euclid(DAY))
            })
            .collect();
        let earliest = from - (lasts + DAY - 1).div_euclid(DAY) - 1;
        let days = match field("RRULE") {
            Some((.., rule)) => Rule::parse(rule, *zone).days(first, earliest, to + 1),
            None => vec![first],
        };
        let [title, place] = ["SUMMARY", "LOCATION"]
            .map(|name| field(name).map_or(String::new(), |(.., words)| plain(words)));
        let events = days
            .into_iter()
            .map(|day| local(day * DAY + clock, *zone))
            .filter(|start| !skipped.contains(&start.div_euclid(DAY)))
            .map(|start| Event {
                title: title.clone(),
                place: place.clone(),
                start,
                end: start + lasts,
                whole_day,
                calendar: number,
            })
            .collect();
        found.push((uid, instead.is_some(), events));
    }
    found
        .into_iter()
        .flat_map(|(uid, stays, events)| {
            let moved = &moved;
            events
                .into_iter()
                .filter(move |event| {
                    stays || !moved.contains(&(uid.clone(), event.start.div_euclid(DAY)))
                })
                .collect::<Vec<_>>()
        })
        .filter(|event| event.start < (to + 1) * DAY)
        .collect()
}

pub(super) fn local_now() -> i64 {
    let now = now();
    now + offset("", now)
}

pub(super) fn next_event(events: &[Event], today: i64) -> Option<&Event> {
    let first = events.first()?;
    let at_an_hour = events
        .iter()
        .take_while(|event| event.day(today) == first.day(today))
        .find(|event| !event.whole_day);
    Some(at_an_hour.unwrap_or(first))
}

type Read = (SystemTime, usize, i64, i64);
type Calendars = HashMap<(PathBuf, i64), (Read, Vec<Event>)>;

static CALENDARS: LazyLock<Mutex<Calendars>> = LazyLock::new(Mutex::default);

fn events_of(path: &Path, number: usize, today: i64, days: i64) -> Option<Vec<Event>> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let read = (modified, number, today, offset("", today * DAY));
    let kept = (path.to_owned(), days);
    let calendars = || CALENDARS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((before, events)) = calendars().get(&kept)
        && *before == read
    {
        return Some(events.clone());
    }
    let text = text_within(path, LONGEST_CALENDAR)?;
    let events = events_in(&text, number, today, today + days);
    calendars().insert(kept, (read, events.clone()));
    Some(events)
}

pub(super) fn upcoming(days: i64) -> Option<Vec<Event>> {
    let now = local_now();
    let today = now.div_euclid(DAY);
    let mut calendars: Vec<_> = folder(WidgetKind::Events)
        .iter()
        .flat_map(|folder| entries(folder))
        .filter(|path| has_extension(path, &["ics"]))
        .collect();
    calendars.sort();
    CALENDARS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|(path, _), _| calendars.contains(path));
    let mut events: Vec<Event> = calendars
        .iter()
        .enumerate()
        .filter_map(|(number, path)| events_of(path, number, today, days))
        .flatten()
        .filter(|event| event.end > now || event.start >= now)
        .collect();
    events.sort_by_key(|event| (event.day(today), !event.whole_day, event.start));
    (!calendars.is_empty()).then_some(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i32, month: u8, day: u8) -> i64 {
        UtcDateTime::new(year, month, day, 0, 0, 0, 0)
            .unwrap()
            .unix_time()
            / DAY
    }

    fn days(rule: &str, first: i64, from: i64, to: i64) -> Vec<(i64, i64)> {
        let days = Rule::parse(rule, Some("UTC")).days(first, from, to);
        days.into_iter()
            .map(|day| (civil(day).1, civil(day).2))
            .collect()
    }

    #[test]
    fn a_calendar_is_read_again_only_when_its_file_or_the_day_changes() {
        let path = std::env::temp_dir().join(format!("calendar-{}.ics", std::process::id()));
        let today = day(2026, 5, 4);
        let write = |title: &str, second: u64| {
            let event = format!("BEGIN:VEVENT\nDTSTART:20260504T090000\nSUMMARY:{title}\n");
            std::fs::write(&path, event).unwrap();
            let file = std::fs::File::options().write(true).open(&path).unwrap();
            let written = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(second);
            file.set_modified(written).unwrap();
        };
        let titles = |today: i64| -> Vec<String> {
            let events = events_of(&path, 0, today, 7).unwrap();
            events.into_iter().map(|event| event.title).collect()
        };
        write("first", 1);
        assert_eq!(titles(today), ["first"]);
        write("same time", 1);
        assert_eq!(titles(today), ["first"]);
        write("second", 2);
        assert_eq!(titles(today), ["second"]);
        write("next day", 2);
        assert_eq!(titles(today + 1), ["next day"]);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_repeated_event_falls_on_the_days_its_rule_names() {
        let (first, from, to) = (day(2026, 11, 2), day(2026, 12, 1), day(2026, 12, 31));
        assert_eq!(
            days("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,FR", first, from, to),
            [(12, 4), (12, 14), (12, 18), (12, 28)]
        );
        assert_eq!(days("FREQ=MONTHLY;BYDAY=2TU", first, from, to), [(12, 8)]);
        assert_eq!(days("FREQ=MONTHLY;BYDAY=-1FR", first, from, to), [(12, 25)]);
        assert_eq!(
            days("FREQ=MONTHLY;BYMONTHDAY=-1", first, from, to),
            [(12, 31)]
        );
        assert_eq!(
            days("FREQ=DAILY;COUNT=31", first, from, to),
            [(12, 1), (12, 2)]
        );
        assert_eq!(
            days("FREQ=DAILY;UNTIL=20261203T000000Z", first, from, to).len(),
            3
        );
        assert_eq!(days("FREQ=YEARLY", day(2020, 12, 24), from, to), [(12, 24)]);
        let (first, from, to) = (day(2026, 5, 10), day(2027, 5, 1), day(2027, 5, 31));
        assert_eq!(
            days("FREQ=YEARLY;BYMONTH=5;BYDAY=2SU", first, from, to),
            [(5, 9)]
        );
    }

    #[test]
    fn a_moved_or_skipped_day_of_a_repeated_event_is_not_shown_twice() {
        let calendar = "BEGIN:VEVENT\r\nUID:1\r\nSUMMARY:Class\\, long\r\n  name\r\n\
            DTSTART:20261201T100000\r\nDTEND:20261201T110000\r\nRRULE:FREQ=DAILY;COUNT=4\r\n\
            EXDATE:20261202T100000\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:1\r\nSUMMARY:Moved\r\n\
            RECURRENCE-ID:20261203T100000\r\nDTSTART:20261203T150000\r\nDURATION:PT1H30M\r\n\
            END:VEVENT\r\n";
        let from = day(2026, 12, 1);
        let events = events_in(calendar, 0, from, from + 7);
        let shown: Vec<(&str, i64, i64)> = events
            .iter()
            .map(|event| {
                let from_day = event.start - from * DAY;
                (&*event.title, from_day / 3600, event.end - event.start)
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("Class, long name", 10, 3600),
                ("Class, long name", 82, 3600),
                ("Moved", 63, 5400)
            ]
        );
    }

    #[test]
    fn a_cancelled_day_of_a_repeated_event_is_not_shown() {
        let calendar = "BEGIN:VEVENT\r\nUID:1\r\nSUMMARY:Class\r\nDTSTART:20261201T100000\r\n\
            RRULE:FREQ=DAILY;COUNT=3\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:1\r\nSUMMARY:Class\r\n\
            RECURRENCE-ID:20261202T100000\r\nDTSTART:20261202T100000\r\nSTATUS:CANCELLED\r\n\
            END:VEVENT\r\n";
        let from = day(2026, 12, 1);
        let days: Vec<i64> = events_in(calendar, 0, from, from + 7)
            .iter()
            .map(|event| event.start.div_euclid(DAY) - from)
            .collect();
        assert_eq!(days, [0, 2]);
    }

    #[test]
    fn a_repeated_event_keeps_the_clock_of_its_own_zone_across_a_change_of_hour() {
        let calendar = "BEGIN:VEVENT\r\nSUMMARY:Madrid\r\nRRULE:FREQ=WEEKLY\r\n\
            DTSTART;TZID=Europe/Madrid:20260105T160000\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nSUMMARY:Universal\r\nRRULE:FREQ=WEEKLY\r\n\
            DTSTART:20260105T150000Z\r\nEND:VEVENT\r\n";
        let universal_after_madrid = |from: i64| {
            let events = events_in(calendar, 0, from, from + 1);
            let start = |title: &str| {
                events
                    .iter()
                    .find(|event| event.title == title)
                    .unwrap()
                    .start
            };
            start("Universal") - start("Madrid")
        };
        assert_eq!(universal_after_madrid(day(2026, 1, 5)), 0);
        assert_eq!(universal_after_madrid(day(2026, 7, 6)), 3600);
    }

    #[test]
    fn an_event_on_the_morning_of_a_change_of_hour_keeps_its_written_clock() {
        let morning = day(2026, 3, 8) * DAY;
        assert_eq!(
            local(morning + 8 * 3600, Some("America/Los_Angeles")),
            local(morning + 15 * 3600, Some("UTC"))
        );
    }
}
