use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use bk::date::days_in_month;
use config::WidgetKind;
use tz::UtcDateTime;

use super::clock::{known_offset, now, offset};
use super::files::{entries, folder, has_extension, text_within};

pub(super) const DAY: i64 = 86_400;
const WEEKDAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
const LONGEST_CALENDAR: u64 = 1 << 24;
const LONGEST_ZONE_PREFIX: usize = 3;
const OVER_A_YEAR: i64 = 400;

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

type Field<'a> = (&'a str, Option<&'a str>, &'a str);
type Changes = Vec<(i64, i64, i64)>;

#[derive(Clone, Copy)]
enum Zone<'a> {
    Known(&'a str),
    Written(&'a Changes),
}

struct Rule {
    frequency: String,
    interval: i64,
    count: Option<usize>,
    until: Option<i64>,
    week_start: i64,
    months: Vec<i64>,
    weekdays: Vec<(i64, i64)>,
    month_days: Vec<i64>,
    positions: Vec<i64>,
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

impl<'a> Zone<'a> {
    fn named(name: &'a str, written: &'a HashMap<String, Changes>) -> Option<Zone<'a>> {
        std::iter::successors(Some(name), |name| Some(name.split_once('/')?.1))
            .take(LONGEST_ZONE_PREFIX + 1)
            .find(|name| *name == "UTC" || known_offset(name, 0).is_some())
            .map(Zone::Known)
            .or_else(|| written.get(name).map(Zone::Written))
    }

    fn ahead(self, instant: i64) -> i64 {
        match self {
            Zone::Known(name) => offset(name, instant),
            Zone::Written(changes) => match changes.partition_point(|(at, ..)| *at <= instant) {
                0 => changes[0].1,
                next => changes[next - 1].2,
            },
        }
    }
}

fn shift(value: &str) -> Option<i64> {
    let (sign, digits) = value.split_at_checked(1)?;
    let number = |from: usize| digits.get(from..from + 2)?.parse::<i64>().ok();
    let seconds = number(0)? * 3600 + number(2)? * 60 + number(4).unwrap_or(0);
    Some(if sign == "-" { -seconds } else { seconds })
}

fn fields(block: &str) -> Vec<Field<'_>> {
    block
        .lines()
        .filter_map(|line| {
            let mut quoted = false;
            let colon = line.find(|sign| {
                quoted ^= sign == '"';
                sign == ':' && !quoted
            })?;
            let mut parts = line[..colon].split(';');
            let name = parts.next()?;
            let value = line[colon + 1..].trim();
            let zone = match value.ends_with('Z') {
                true => Some("UTC"),
                false => parts
                    .find_map(|part| part.strip_prefix("TZID="))
                    .filter(|_| value.contains('T')),
            };
            Some((name, zone.map(|zone| zone.trim_matches('"')), value))
        })
        .collect()
}

fn value_of<'a>(fields: &[Field<'a>], wanted: &str) -> Option<&'a str> {
    let (.., value) = fields.iter().find(|(name, ..)| *name == wanted)?;
    Some(value)
}

fn zones_in(calendar: &str, from: i64, to: i64) -> HashMap<String, Changes> {
    calendar
        .split("BEGIN:VTIMEZONE")
        .skip(1)
        .filter_map(|zone| {
            let zone = zone.split("END:VTIMEZONE").next()?;
            let name = plain(value_of(&fields(zone), "TZID")?);
            let mut changes: Changes = zone
                .split("BEGIN:")
                .skip(1)
                .filter_map(|change| changes_of(&fields(change), from, to))
                .flatten()
                .collect();
            changes.sort_unstable();
            (!changes.is_empty()).then_some((name, changes))
        })
        .collect()
}

fn changes_of(fields: &[Field], from: i64, to: i64) -> Option<Changes> {
    let before = shift(value_of(fields, "TZOFFSETFROM")?)?;
    let after = shift(value_of(fields, "TZOFFSETTO")?)?;
    let (written, _) = moment(value_of(fields, "DTSTART")?)?;
    let (first, clock) = (written.div_euclid(DAY), written.rem_euclid(DAY));
    let days = match value_of(fields, "RRULE") {
        Some(rule) => {
            let rule = Rule::parse(rule, clock, |_| Some(before));
            let from = rule.until.map_or(from, |until| until.min(from));
            rule.days(first, from - OVER_A_YEAR, to.max(first))
        }
        None => vec![first],
    };
    let change = |day| (day * DAY + clock - before, before, after);
    Some(days.into_iter().map(change).collect())
}

fn local(written: i64, zone: Option<Zone>) -> i64 {
    let Some(zone) = zone else {
        return written;
    };
    let guess = written - zone.ahead(written);
    let instant = written - zone.ahead(guess);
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
    fn parse(value: &str, clock: i64, ahead: impl Fn(i64) -> Option<i64>) -> Rule {
        let parts: HashMap<&str, &str> = value
            .split(';')
            .filter_map(|part| part.split_once('='))
            .collect();
        let list = |name: &str| parts.get(name).into_iter().flat_map(|list| list.split(','));
        let numbers = |name: &str| {
            list(name)
                .filter_map(|number| number.parse().ok())
                .collect()
        };
        let weekday = |name: &str| WEEKDAYS.iter().position(|weekday| *weekday == name);
        Rule {
            frequency: parts.get("FREQ").copied().unwrap_or_default().to_owned(),
            interval: parts
                .get("INTERVAL")
                .and_then(|interval| interval.parse().ok())
                .unwrap_or(1)
                .max(1),
            count: parts.get("COUNT").and_then(|count| count.parse().ok()),
            until: parts.get("UNTIL").and_then(|until| {
                let (written, whole_day) = moment(until)?;
                let ahead = match until.ends_with('Z') {
                    true => ahead(written),
                    false => (!whole_day).then_some(0),
                };
                Some((written + ahead.map_or(0, |ahead| ahead - clock)).div_euclid(DAY))
            }),
            week_start: parts
                .get("WKST")
                .and_then(|name| weekday(name))
                .map_or(0, |start| start as i64),
            months: numbers("BYMONTH"),
            weekdays: list("BYDAY")
                .filter_map(|day| {
                    let (nth, name) = day.split_at_checked(day.len().checked_sub(2)?)?;
                    Some((nth.parse().unwrap_or(0), weekday(name)? as i64))
                })
                .collect(),
            month_days: numbers("BYMONTHDAY"),
            positions: numbers("BYSETPOS"),
        }
    }

    fn period(&self, day: i64) -> i64 {
        let (year, month, _) = civil(day);
        match &*self.frequency {
            "WEEKLY" => (day + 3 - self.week_start).div_euclid(7),
            "MONTHLY" => 12 * year + month,
            "YEARLY" => year,
            _ => day,
        }
    }

    fn falls_on(&self, first: i64, day: i64) -> bool {
        let period = self.period(day);
        let position = |step: i64| {
            (0..)
                .map(|away| day + away * step)
                .take_while(|other| self.period(*other) == period)
                .filter(|other| self.names(first, *other))
                .count() as i64
        };
        (period - self.period(first)) % self.interval == 0
            && self.names(first, day)
            && (self.positions.is_empty()
                || self.positions.contains(&position(-1))
                || self.positions.contains(&-position(1)))
    }

    fn names(&self, first: i64, day: i64) -> bool {
        let (_, first_month, first_day) = civil(first);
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
            (false, unnamed) => {
                let counted = [month_day, month_day - month_length - 1];
                (unnamed || on_weekday()) && self.month_days.iter().any(|day| counted.contains(day))
            }
        };
        let in_month = |unnamed: bool| match self.months.is_empty() {
            true => unnamed,
            false => self.months.contains(&month),
        };
        match &*self.frequency {
            "DAILY" => {
                let every_day = self.weekdays.is_empty() && self.month_days.is_empty();
                in_month(true) && (every_day || on_month_day())
            }
            "WEEKLY" => in_month(true) && on_weekday(),
            "MONTHLY" => in_month(true) && on_month_day(),
            "YEARLY" => in_month(month == first_month) && on_month_day(),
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
    let zones = zones_in(&calendar_text, from, to + 1);
    let mut found: Vec<(String, bool, Vec<Event>)> = Vec::new();
    let mut moved: HashSet<(String, i64)> = HashSet::new();
    for event in calendar_text.split("BEGIN:VEVENT").skip(1) {
        let event = event.split("END:VEVENT").next().unwrap_or_default();
        let event = event.split("BEGIN:VALARM").next().unwrap_or_default();
        let fields: Vec<(&str, Option<Zone>, &str)> = fields(event)
            .into_iter()
            .map(|(name, zone, value)| {
                let zone = zone.and_then(|zone| Zone::named(zone, &zones));
                (name, zone, value)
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
            Some((.., rule)) => {
                let ahead = |instant| zone.map(|zone| zone.ahead(instant));
                Rule::parse(rule, clock, ahead).days(first, earliest, to + 1)
            }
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
        let days = Rule::parse(rule, 0, |_| Some(0)).days(first, from, to);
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
    fn a_rule_counts_its_weeks_months_and_positions_as_rfc_5545_does() {
        let (first, to) = (day(1997, 8, 5), day(1997, 12, 31));
        let weeks = |start: &str| {
            let rule = format!("FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST={start}");
            days(&rule, first, first, to)
        };
        assert_eq!(weeks("MO"), [(8, 5), (8, 10), (8, 19), (8, 24)]);
        assert_eq!(weeks("SU"), [(8, 5), (8, 17), (8, 19), (8, 31)]);
        let (first, from, to) = (day(2026, 11, 2), day(2026, 12, 1), day(2027, 12, 31));
        assert_eq!(
            days("FREQ=MONTHLY;BYDAY=TU;BYSETPOS=2;COUNT=3", first, from, to),
            [(12, 8)]
        );
        assert_eq!(
            days(
                "FREQ=YEARLY;BYMONTH=3,12;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1",
                first,
                from,
                to
            ),
            [(12, 31), (12, 31)]
        );
        assert_eq!(
            days("FREQ=MONTHLY;BYDAY=FR;BYMONTHDAY=13", first, from, to),
            [(8, 13)]
        );
        assert_eq!(
            days("FREQ=MONTHLY;BYMONTH=3,6;BYMONTHDAY=1", first, from, to),
            [(3, 1), (6, 1)]
        );
        assert_eq!(
            days("FREQ=DAILY;BYMONTH=12;BYMONTHDAY=1,3", first, from, to),
            [(12, 1), (12, 3), (12, 1), (12, 3)]
        );
    }

    #[test]
    fn a_repetition_ends_at_the_hour_its_rule_says() {
        let last_days = |start: &str, until: &str| {
            let calendar = format!(
                "BEGIN:VEVENT\r\nDTSTART{start}\r\nRRULE:FREQ=DAILY;UNTIL={until}\r\nEND:VEVENT\r\n"
            );
            let from = day(2026, 12, 1);
            events_in(&calendar, 0, from, from + 7).len()
        };
        let (here, madrid) = (":20261201T200000", ";TZID=Europe/Madrid:20261201T233000");
        assert_eq!(last_days(here, "20261203T195959"), 2);
        assert_eq!(last_days(here, "20261203T200000"), 3);
        assert_eq!(last_days(here, "20261203"), 3);
        assert_eq!(last_days(madrid, "20261203T222959Z"), 2);
        assert_eq!(last_days(madrid, "20261203T223000Z"), 3);
        for until in ["20261203", "20261203T000000Z", "20261203T235959Z"] {
            assert_eq!(last_days(";VALUE=DATE:20261201", until), 3);
        }
        let unknown = ";TZID=Romance Standard Time:20261201T090000";
        assert_eq!(last_days(unknown, "20261203T080000Z"), 3);
    }

    #[test]
    fn a_zone_outlook_or_evolution_names_keeps_its_hour_and_an_unknown_one_the_written_hour() {
        let zone = |name: &str| {
            format!(
                "BEGIN:VTIMEZONE\r\nTZID:{name}\r\n\
                BEGIN:STANDARD\r\nDTSTART:16010101T030000\r\nTZOFFSETFROM:+0200\r\n\
                TZOFFSETTO:+0100\r\nRRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=10\r\n\
                END:STANDARD\r\n\
                BEGIN:DAYLIGHT\r\nDTSTART:16010101T020000\r\nTZOFFSETFROM:+0100\r\n\
                TZOFFSETTO:+0200\r\nRRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=3\r\n\
                END:DAYLIGHT\r\nEND:VTIMEZONE\r\n"
            )
        };
        let start = |named: &str, zones: &str, [month, on]: [u8; 2]| {
            let calendar = format!(
                "BEGIN:VEVENT\r\nDTSTART;TZID={named}:2026{month:02}{on:02}T160000\r\n\
                END:VEVENT\r\n{zones}"
            );
            let on = day(2026, month, on);
            events_in(&calendar, 0, on, on + 1)[0].start
        };
        let brussels = "(UTC+01:00) Brussels, Madrid";
        let since_2026 = zone("New")
            .replace("16010101T02", "20260329T02")
            .replace("16010101T03", "20261025T03");
        let named = [
            ("Romance Standard Time", zone("Romance Standard Time")),
            (
                &*format!("\"{brussels}\""),
                zone(&brussels.replace(',', "\\,")),
            ),
            (
                "/freeassociation.sourceforge.net/Europe/Madrid",
                String::new(),
            ),
        ];
        for on in [[1, 5], [3, 28], [3, 29], [7, 6]] {
            assert_eq!(
                start("New", &since_2026, on),
                start("Europe/Madrid", "", on)
            );
        }
        for (name, zones) in &named {
            for on in [[1, 5], [3, 28], [3, 29], [7, 6], [10, 24], [10, 25]] {
                assert_eq!(
                    start(name, zones, on),
                    start("Europe/Madrid", "", on),
                    "{name}"
                );
            }
        }
        let written = day(2026, 7, 6) * DAY + 16 * 3600;
        assert_eq!(start("Romance Standard Time", "", [7, 6]), written);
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
            local(morning + 8 * 3600, Some(Zone::Known("America/Los_Angeles"))),
            local(morning + 15 * 3600, Some(Zone::Known("UTC")))
        );
    }
}
