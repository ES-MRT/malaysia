use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

use bk::date::days_in_month;
use malaysia_config::{MenuBar, WidgetKind};
use tz::UtcDateTime;

use super::clock::offset;
use super::files::{entries, folder, has_extension, text_within};
use super::forecast::{time_name, weekday};
use super::listing::{Action, Lead, Listing, MOST_ROWS, Row};
use crate::localize::tr;

const DAY: i64 = 86_400;
const WEEKDAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
const MONTH_AHEAD: i64 = 31;
const WEEK_AHEAD: i64 = 7;
const LONGEST_CALENDAR: u64 = 1 << 24;

#[derive(Clone, Debug, PartialEq)]
struct Event {
    title: String,
    start: i64,
    end: i64,
    whole_day: bool,
    calendar: usize,
}

struct Rule {
    frequency: String,
    interval: i64,
    count: Option<usize>,
    until: Option<i64>,
    weekdays: Vec<(i64, i64)>,
    month_days: Vec<i64>,
}

fn civil(day: i64) -> (i64, i64, i64) {
    UtcDateTime::from_timespec(day * DAY, 0).map_or((1970, 1, 1), |date| {
        (
            i64::from(date.year()),
            i64::from(date.month()),
            i64::from(date.month_day()),
        )
    })
}

fn weekday_of(day: i64) -> i64 {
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
    let instant = written - offset(zone, written);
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
                (year - first_year) % self.interval == 0
                    && month == first_month
                    && month_day == first_day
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
        if field("STATUS").is_some_and(|(.., status)| *status == "CANCELLED") {
            continue;
        }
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
        let title = field("SUMMARY").map_or(String::new(), |(.., title)| plain(title));
        let events = days
            .into_iter()
            .map(|day| local(day * DAY + clock, *zone))
            .filter(|start| !skipped.contains(&start.div_euclid(DAY)))
            .map(|start| Event {
                title: title.clone(),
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

fn local_now() -> i64 {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    now + offset("", now)
}

pub(super) fn listing(kind: WidgetKind) -> Listing {
    let now = local_now();
    let today = now.div_euclid(DAY);
    let ahead = match kind {
        WidgetKind::Events => MONTH_AHEAD,
        _ => WEEK_AHEAD,
    };
    let mut calendars: Vec<_> = folder(kind)
        .iter()
        .flat_map(|folder| entries(folder))
        .filter(|path| has_extension(path, &["ics"]))
        .collect();
    calendars.sort();
    let mut events: Vec<Event> = calendars
        .iter()
        .enumerate()
        .filter_map(|(number, path)| Some((number, text_within(path, LONGEST_CALENDAR)?)))
        .flat_map(|(number, text)| events_in(&text, number, today, today + ahead))
        .filter(|event| event.end > now || event.start >= now)
        .collect();
    events.sort_by_key(|event| (event.start.max(today * DAY), !event.whole_day));
    let full_day = MenuBar::load().clock_24_hour;
    let day_name = |event: &Event| {
        let day = event.start.div_euclid(DAY).max(today);
        match day - today {
            0 => tr!("today").to_owned(),
            1 => tr!("widget-tomorrow").to_owned(),
            2..7 => weekday(day * DAY),
            _ => {
                let (_, month, day) = civil(day);
                tr!("clock-date", month = month, day = day)
            }
        }
    };
    let hours = |event: &Event| match (event.whole_day, event.end > event.start) {
        (true, _) => tr!("widget-all-day").to_owned(),
        (false, true) => format!(
            "{} – {}",
            time_name(event.start, full_day),
            time_name(event.end, full_day)
        ),
        (false, false) => time_name(event.start, full_day),
    };
    let empty = match calendars.is_empty() {
        true => tr!("widget-events-no-calendars"),
        false => tr!("widget-events-empty"),
    };
    Listing {
        heading: match kind {
            WidgetKind::Events => tr!("calendar").to_owned(),
            _ => tr!("widget-up-next").to_owned(),
        },
        rows: events
            .iter()
            .take(MOST_ROWS)
            .map(|event| Row {
                lead: Lead::Mark(event.calendar),
                title: event.title.clone(),
                detail: format!("{}, {}", day_name(event), hours(event)),
                ..Row::default()
            })
            .collect(),
        whole: Some(Action::Folder(kind)),
        empty,
        ..Listing::default()
    }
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
}
