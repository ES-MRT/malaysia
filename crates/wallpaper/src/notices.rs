use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use sctk::reexports::calloop::channel::Sender;
use shaders::{SolarNotice, Universe};
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::Value;

use crate::localize::tr;

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const RETOLD_EVERY: Duration = Duration::from_secs(1);
const SHOWN_PRIMES: usize = 14;
const ICONS: [(&str, &[u8]); 4] = [
    (
        "made-in-heaven.svg",
        include_bytes!("../icons/made-in-heaven.svg"),
    ),
    (
        "new-universe.svg",
        include_bytes!("../icons/new-universe.svg"),
    ),
    ("incursion.svg", include_bytes!("../icons/incursion.svg")),
    (
        "battleworld.svg",
        include_bytes!("../icons/battleworld.svg"),
    ),
];

pub enum Heard {
    Posted(SolarNotice, Option<u32>),
    Invoked(u32, usize),
    Closed(u32),
}

enum Order {
    Post(Post),
    Close(u32),
}

struct Post {
    notice: SolarNotice,
    replaced: u32,
    title: &'static str,
    body: String,
    answers: &'static [Answer],
    lasts: Duration,
}

type Answer = fn() -> (&'static str, u64);

struct Note {
    notice: SolarNotice,
    id: Option<u32>,
    answer: Option<usize>,
    told_at: Instant,
    ends: Instant,
    since: Instant,
    body: String,
}

struct Facts<'a> {
    earth: &'a str,
    left: Option<Duration>,
    merged: f64,
}

pub struct Notices {
    heard: Sender<Heard>,
    orders: Option<mpsc::Sender<Order>>,
    notes: Vec<Note>,
    own_earth: String,
}

impl Notices {
    pub fn new(heard: Sender<Heard>, own_earth: String) -> Notices {
        Notices {
            heard,
            orders: None,
            notes: Vec::new(),
            own_earth,
        }
    }

    pub fn follow(&mut self, universe: &mut Universe) {
        for notice in universe.take_notices() {
            self.notes.retain(|note| note.notice != notice);
            let now = Instant::now();
            self.notes.push(Note {
                notice,
                id: None,
                answer: None,
                told_at: now,
                ends: now + lasting(notice),
                since: now,
                body: String::new(),
            });
        }
        if self.notes.is_empty() {
            return;
        }
        let facts = Facts {
            earth: &self.own_earth,
            left: universe.incursion_in(),
            merged: universe.merged_part().unwrap_or(1.0),
        };
        let merging = universe.merged_part().is_some();
        let orders = self.orders.get_or_insert_with(|| start(self.heard.clone()));
        self.notes.retain_mut(|note| {
            let over = match note.notice {
                SolarNotice::Merging => !merging && !note.body.is_empty(),
                SolarNotice::OtherEarth => merging,
                _ => false,
            };
            if over && let Some(id) = note.id {
                let _ = orders.send(Order::Close(id));
                return false;
            }
            tell(note, &facts, orders);
            true
        });
    }

    pub fn hear(&mut self, heard: Heard, universe: &mut Universe) {
        match heard {
            Heard::Posted(notice, id) => {
                if let Some(note) = self.notes.iter_mut().find(|note| note.notice == notice) {
                    note.id = id;
                }
                if id.is_none() {
                    self.forget(universe, |note| note.notice == notice);
                }
            }
            Heard::Invoked(id, answer) => {
                let Some(note) = self.notes.iter_mut().find(|note| note.id == Some(id)) else {
                    return;
                };
                let Some((_, seconds)) = answers(note.notice).get(answer).map(|answer| answer())
                else {
                    return;
                };
                if (note.notice, answer) == (SolarNotice::OtherEarth, 0) {
                    universe.accept_incursion();
                }
                let now = Instant::now();
                note.id = None;
                note.answer = Some(answer);
                note.since = now;
                note.ends = now + Duration::from_secs(seconds);
                note.body.clear();
                self.follow(universe);
            }
            Heard::Closed(id) => self.forget(universe, |note| note.id == Some(id)),
        }
    }

    fn forget(&mut self, universe: &mut Universe, gone: impl Fn(&Note) -> bool) {
        self.notes.retain(|note| {
            let gone = gone(note);
            if gone {
                universe.notice_closed(note.notice);
            }
            !gone
        });
    }
}

fn tell(note: &mut Note, facts: &Facts, orders: &mpsc::Sender<Order>) {
    let now = Instant::now();
    let fresh = note.body.is_empty();
    let lasts = note.ends.saturating_duration_since(now);
    let retold = note.id.is_some() && now - note.told_at >= RETOLD_EVERY && !lasts.is_zero();
    if !fresh && !retold {
        return;
    }
    let body = body(note, facts);
    if body == note.body {
        return;
    }
    note.told_at = now;
    note.body.clone_from(&body);
    let answered = match note.notice {
        SolarNotice::OtherEarth => note.answer == Some(0),
        _ => note.answer.is_some(),
    };
    let _ = orders.send(Order::Post(Post {
        notice: note.notice,
        replaced: note.id.unwrap_or_default(),
        title: title(note.notice),
        body,
        answers: match answered {
            true => &[],
            false => answers(note.notice),
        },
        lasts,
    }));
}

fn lasting(notice: SolarNotice) -> Duration {
    Duration::from_millis(match notice {
        SolarNotice::Destination => 6000,
        SolarNotice::Boarded => 6500,
        SolarNotice::Speeding => 12_000,
        SolarNotice::NewUniverse => 11_000,
        SolarNotice::OtherEarth => 15_000,
        SolarNotice::Merging => 35_000,
        SolarNotice::Battleworld => 10_000,
    })
}

fn title(notice: SolarNotice) -> &'static str {
    match notice {
        SolarNotice::Destination => tr!("destination"),
        SolarNotice::Boarded => tr!("boarded"),
        SolarNotice::Speeding => tr!("speeding"),
        SolarNotice::NewUniverse => tr!("new-universe"),
        SolarNotice::OtherEarth => tr!("other-earth"),
        SolarNotice::Merging => tr!("merging"),
        SolarNotice::Battleworld => tr!("battleworld"),
    }
}

fn answers(notice: SolarNotice) -> &'static [Answer] {
    match notice {
        SolarNotice::Destination => &[|| (tr!("destination-who"), 5)],
        SolarNotice::Boarded => &[],
        SolarNotice::Speeding => &[|| (tr!("speeding-count"), 14)],
        SolarNotice::NewUniverse => &[|| (tr!("new-universe-name"), 7)],
        SolarNotice::OtherEarth => &[
            || (tr!("other-earth-accept"), 60),
            || (tr!("other-earth-keep"), 9),
            || (tr!("other-earth-skip"), 9),
        ],
        SolarNotice::Merging => &[|| (tr!("merging-cancel"), 35)],
        SolarNotice::Battleworld => &[|| (tr!("battleworld-open"), 8)],
    }
}

fn body(note: &Note, facts: &Facts) -> String {
    let earth = facts.earth;
    let left = time_left(facts.left.unwrap_or_default());
    let part = (facts.merged * 100.0) as u32;
    match (note.notice, note.answer) {
        (SolarNotice::Destination, None) => tr!("destination-body").to_owned(),
        (SolarNotice::Destination, _) => tr!("destination-who-answer").to_owned(),
        (SolarNotice::Boarded, _) => tr!("boarded-body").to_owned(),
        (SolarNotice::Speeding, None) => tr!("speeding-body").to_owned(),
        (SolarNotice::Speeding, _) => {
            tr!(
                "speeding-count-answer",
                primes = primes(note.since.elapsed())
            )
        }
        (SolarNotice::NewUniverse, None) => tr!("new-universe-body").to_owned(),
        (SolarNotice::NewUniverse, _) => tr!("new-universe-name-answer").to_owned(),
        (SolarNotice::OtherEarth, None) => tr!("other-earth-body", earth = earth, left = left),
        (SolarNotice::OtherEarth, Some(0)) => match facts.left {
            Some(remaining) if !remaining.is_zero() => tr!("other-earth-accepted", left = left),
            _ => tr!("other-earth-ready").to_owned(),
        },
        (SolarNotice::OtherEarth, Some(1)) => tr!("other-earth-kept", left = left),
        (SolarNotice::OtherEarth, _) => tr!("other-earth-skipped", left = left),
        (SolarNotice::Merging, None) => tr!("merging-body", earth = earth, part = part),
        (SolarNotice::Merging, _) => tr!("merging-cancelled", part = part),
        (SolarNotice::Battleworld, None) => tr!("battleworld-body", earth = earth),
        (SolarNotice::Battleworld, _) => tr!("battleworld-opened").to_owned(),
    }
}

fn time_left(left: Duration) -> String {
    let seconds = left.as_secs_f64().ceil() as u64;
    let minutes = seconds.div_ceil(60);
    match (minutes / 60, minutes % 60) {
        _ if seconds <= 60 => tr!("seconds-left", seconds = seconds),
        (0, minutes) => tr!("minutes-left", minutes = minutes),
        (hours, 0) => tr!("hours-left", hours = hours),
        (hours, minutes) => tr!("hours-minutes-left", hours = hours, minutes = minutes),
    }
}

fn primes(counting: Duration) -> String {
    let counted = 1 + (counting.as_secs_f64().powf(1.7) * 1.4) as usize;
    let prime = |number: &u32| {
        (2..)
            .take_while(|part| part * part <= *number)
            .all(|part| !number.is_multiple_of(part))
    };
    let found: Vec<String> = (2..)
        .filter(prime)
        .take(counted)
        .skip(counted.saturating_sub(SHOWN_PRIMES))
        .map(|prime| prime.to_string())
        .collect();
    let earlier = if counted > SHOWN_PRIMES { "… " } else { "" };
    format!("{earlier}{}", found.join(", "))
}

fn start(heard: Sender<Heard>) -> mpsc::Sender<Order> {
    let (orders, received) = mpsc::channel();
    std::thread::spawn(move || {
        let bus = Connection::session()
            .inspect_err(|error| tracing::warn!(%error, "the Solar System gives no notices"))
            .ok();
        if let Some(bus) = bus.clone() {
            let heard = heard.clone();
            std::thread::spawn(move || {
                if let Err(error) = listen(&bus, &heard) {
                    tracing::warn!(%error, "the answers to the notices are not heard");
                }
            });
        }
        for order in received {
            match order {
                Order::Post(post) => {
                    let id = bus.as_ref().and_then(|bus| {
                        send(bus, &post)
                            .inspect_err(|error| tracing::info!(%error, "a notice is not shown"))
                            .ok()
                    });
                    let _ = heard.send(Heard::Posted(post.notice, id));
                }
                Order::Close(id) => {
                    let _ = bus.as_ref().map(|bus| {
                        bus.call_method(Some(NAME), PATH, Some(NAME), "CloseNotification", &id)
                    });
                }
            }
        }
    });
    orders
}

fn send(bus: &Connection, post: &Post) -> zbus::Result<u32> {
    let icon = icon(post.notice).unwrap_or_default();
    let actions: Vec<String> = post
        .answers
        .iter()
        .enumerate()
        .flat_map(|(key, answer)| [key.to_string(), answer().0.to_owned()])
        .collect();
    let hints = HashMap::from([
        ("transient", Value::from(true)),
        ("suppress-sound", Value::from(true)),
    ]);
    bus.call_method(
        Some(NAME),
        PATH,
        Some(NAME),
        "Notify",
        &(
            tr!("solar-system"),
            post.replaced,
            icon.to_string_lossy(),
            post.title,
            &post.body,
            actions,
            hints,
            post.lasts.as_millis().max(1) as i32,
        ),
    )?
    .body()
    .deserialize()
}

fn icon(notice: SolarNotice) -> Option<PathBuf> {
    let (name, svg) = ICONS[match notice {
        SolarNotice::Destination | SolarNotice::Boarded | SolarNotice::Speeding => 0,
        SolarNotice::NewUniverse => 1,
        SolarNotice::OtherEarth | SolarNotice::Merging => 2,
        SolarNotice::Battleworld => 3,
    }];
    let path = config::runtime_path(name)?;
    if !path.exists() {
        ctappearance::replace_file(&path, svg, 0o644)
            .inspect_err(|error| tracing::warn!(%error, "a notice has no icon"))
            .ok()?;
    }
    Some(path)
}

fn listen(bus: &Connection, heard: &Sender<Heard>) -> zbus::Result<()> {
    let signals = MessageIterator::for_match_rule(
        MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(NAME)?
            .path(PATH)?
            .interface(NAME)?
            .build(),
        bus,
        None,
    )?;
    for signal in signals {
        let signal = signal?;
        let told = match signal.header().member().map(|member| member.as_str()) {
            Some("ActionInvoked") => {
                let (id, key): (u32, String) = signal.body().deserialize()?;
                key.parse().ok().map(|answer| Heard::Invoked(id, answer))
            }
            Some("NotificationClosed") => {
                let (id, _): (u32, u32) = signal.body().deserialize()?;
                Some(Heard::Closed(id))
            }
            _ => None,
        };
        if told.is_some_and(|told| heard.send(told).is_err()) {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_primes_go_on_faster_and_only_the_last_ones_stay() {
        assert_eq!(primes(Duration::ZERO), "2");
        assert_eq!(primes(Duration::from_secs(2)), "2, 3, 5, 7, 11");
        let later = primes(Duration::from_secs(10));
        assert!(later.starts_with("… ") && later.ends_with("353"));
    }
}
