use std::path::PathBuf;
use std::pin::pin;
use std::time::{Duration, Instant};

use bk::extension::connection;
use freya_core::prelude::WritableUtils;
use futures_channel::mpsc::UnboundedSender;
use futures_util::future::{Either, select};
use serde::Serialize;
use services::bus::{Feed, Live, Properties, get};
use zbus::fdo::DBusProxy;
use zbus::names::BusName;
use zbus::zvariant::{DynamicType, Value};
use zbus::{Connection, Message};

use crate::shared::base::bus::{Heard, Named, PROPERTIES, properties, session, within};

pub(crate) const PREFIX: &str = "org.mpris.MediaPlayer2.";
pub(crate) const PATH: &str = "/org/mpris/MediaPlayer2";
pub(crate) const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const ROOT: &str = "org.mpris.MediaPlayer2";
const REFRESH: Duration = Duration::from_secs(1);
const DRIFT: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Playing {
    pub(crate) player: String,
    pub(crate) title: String,
    pub(crate) subtitle: String,
    pub(crate) artwork: Option<PathBuf>,
    pub(crate) playing: bool,
    pub(crate) rate: f64,
    pub(crate) position: Duration,
    pub(crate) length: Duration,
    pub(crate) read_at: Instant,
}

impl Playing {
    pub(crate) fn elapsed(&self, now: Instant) -> Duration {
        let waited = now.saturating_duration_since(self.read_at).as_secs_f64();
        let moved = match self.playing {
            true => Duration::try_from_secs_f64(waited * self.rate).unwrap_or_default(),
            false => Duration::ZERO,
        };
        let reached = self.position.saturating_add(moved);
        match self.length.is_zero() {
            true => reached,
            false => reached.min(self.length.max(self.position)),
        }
    }

    pub(crate) fn second_ends_in(&self, now: Instant) -> Option<Duration> {
        let left = 1.0 - self.elapsed(now).as_secs_f64().fract();
        Duration::try_from_secs_f64(left / self.rate)
            .ok()
            .filter(|_| self.playing)
    }
}

pub(crate) fn watch(sender: UnboundedSender<Feed<Playing>>) {
    watch_with(true, move |shown| sender.unbounded_send(shown).is_ok());
}

pub(crate) fn watch_with(tells_position: bool, show: impl Fn(Feed<Playing>) -> bool) {
    async_io::block_on(async {
        if let Err(error) = follow(tells_position, &show).await {
            eprintln!("Now Playing does not follow MPRIS: {error}");
            show(Feed::Missing);
        }
    });
}

async fn follow(tells_position: bool, show: &impl Fn(Feed<Playing>) -> bool) -> zbus::Result<()> {
    let bus = connection().await?;
    let dbus = DBusProxy::new(&bus).await?;
    let mut players = Named::follow(&bus, PATH, PREFIX).await?;
    let mut shown = read(&bus, &dbus, None, None).await;
    loop {
        if !show(shown.clone().map_or(Feed::Missing, Feed::Ready)) {
            return Ok(());
        }
        let mut changed = pin!(players.changed());
        shown = loop {
            let refresh = match &shown {
                Some(playing) if tells_position && playing.playing => {
                    async_io::Timer::after(REFRESH)
                }
                _ => async_io::Timer::never(),
            };
            match (select(changed.as_mut(), refresh).await, &shown) {
                (Either::Left((None, _)), _) => return Ok(()),
                (Either::Left((Some(heard), _)), last) => {
                    break read(&bus, &dbus, last.as_ref(), Some(&heard)).await;
                }
                (Either::Right(_), Some(last)) => {
                    if let Some(moved) = reread(&bus, last).await {
                        break Some(moved);
                    }
                }
                (Either::Right(_), None) => {}
            }
        };
    }
}

async fn read(
    bus: &Connection,
    dbus: &DBusProxy<'_>,
    last: Option<&Playing>,
    heard: Option<&Heard>,
) -> Option<Playing> {
    let last = last.map(|last| last.player.as_str());
    let mut playing = followed(players(bus, dbus).await.ok()?, last)?;
    if let Some(heard) = heard
        && let Some((sender, position)) = heard.signals.iter().rev().find_map(sought)
        && let Ok(player) = BusName::try_from(playing.player.as_str())
        && dbus
            .get_name_owner(player)
            .await
            .is_ok_and(|owner| owner.as_str() == sender)
    {
        playing.position = position;
        playing.read_at = heard.at;
    }
    Some(playing)
}

fn sought(signal: &Message) -> Option<(String, Duration)> {
    let header = signal.header();
    (header.member()?.as_str() == "Seeked").then_some(())?;
    let position = signal.body().deserialize().ok()?;
    Some((header.sender()?.to_string(), microseconds(position)))
}

async fn reread(bus: &Connection, shown: &Playing) -> Option<Playing> {
    let player = Some(shown.player.as_str());
    let asked = bus.call_method(player, PATH, Some(PROPERTIES), "Get", &(PLAYER, "Position"));
    let reply = within(asked).await.ok()?;
    let body = reply.body();
    let position = microseconds(i64::try_from(body.deserialize::<Value>().ok()?).ok()?);
    let read_at = Instant::now();
    drifted(shown.elapsed(read_at), position).then(|| Playing {
        position,
        read_at,
        ..shown.clone()
    })
}

fn drifted(clock: Duration, read: Duration) -> bool {
    clock.abs_diff(read) >= DRIFT
}

fn microseconds(value: i64) -> Duration {
    Duration::from_micros(value.max(0) as u64)
}

fn followed(players: Vec<(String, Playing)>, last: Option<&str>) -> Option<Playing> {
    players
        .into_iter()
        .filter(|(status, _)| status != "Stopped")
        .map(|(_, playing)| playing)
        .min_by_key(|playing| (!playing.playing, Some(playing.player.as_str()) != last))
}

pub(crate) fn listed() -> zbus::Result<Vec<(String, Playing)>> {
    async_io::block_on(async {
        let bus = connection().await?;
        let dbus = DBusProxy::new(&bus).await?;
        players(&bus, &dbus).await
    })
}

async fn players(bus: &Connection, dbus: &DBusProxy<'_>) -> zbus::Result<Vec<(String, Playing)>> {
    let names = dbus.list_names().await?;
    let mut found = Vec::new();
    for name in names.iter().filter(|name| name.starts_with(PREFIX)) {
        let Some(player) = properties(bus, name, PATH, PLAYER).await else {
            continue;
        };
        let status: String = get(&player, "PlaybackStatus").unwrap_or_default();
        let identity: String = match properties(bus, name, PATH, ROOT).await {
            Some(root) => get(&root, "Identity").unwrap_or_default(),
            None => String::new(),
        };
        let playing = playing(name.to_string(), &player, status == "Playing", identity);
        found.push((status, playing));
    }
    Ok(found)
}

fn playing(player: String, properties: &Properties, playing: bool, identity: String) -> Playing {
    let metadata: Properties = get(properties, "Metadata").unwrap_or_default();
    let artists: Vec<String> = get(&metadata, "xesam:artist").unwrap_or_default();
    let title: String = get(&metadata, "xesam:title").unwrap_or_default();
    let length = get::<i64>(&metadata, "mpris:length")
        .or_else(|| get::<u64>(&metadata, "mpris:length").map(|length| length as i64))
        .unwrap_or_default();
    let artwork =
        get::<String>(&metadata, "mpris:artUrl").and_then(|url| ctappearance::file_path(&url));
    Playing {
        title: if title.is_empty() {
            identity.clone()
        } else {
            title
        },
        subtitle: artists.join(", "),
        artwork,
        playing,
        rate: get(properties, "Rate").unwrap_or(1.0),
        position: microseconds(get(properties, "Position").unwrap_or_default()),
        length: microseconds(length),
        read_at: Instant::now(),
        player,
    }
}

pub(crate) fn control(player: &str, method: &'static str) {
    send(player, method, ());
}

pub(crate) fn seek(live: Live<Playing>, fraction: f32) {
    let Feed::Ready(playing) = live.feed.peek().clone() else {
        return;
    };
    let now = Instant::now();
    let to = playing.length.mul_f32(fraction);
    let offset = to.as_micros() as i64 - playing.elapsed(now).as_micros() as i64;
    send(&playing.player, "Seek", (offset,));
    let mut feed = live.feed;
    feed.set(Feed::Ready(Playing {
        position: to,
        read_at: now,
        ..playing
    }));
}

fn send(player: &str, method: &'static str, asked: impl Serialize + DynamicType + Send + 'static) {
    let player = player.to_owned();
    std::thread::spawn(move || {
        let sent = session().and_then(|bus| {
            bus.call_method(Some(player.as_str()), PATH, Some(PLAYER), method, &asked)
                .map(drop)
        });
        if let Err(error) = sent {
            eprintln!("the player did not answer {method}: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(name: &str, playing: bool) -> Playing {
        Playing {
            player: name.to_owned(),
            title: String::new(),
            subtitle: String::new(),
            artwork: None,
            playing,
            rate: 1.0,
            position: Duration::from_secs(4),
            length: Duration::from_secs(30),
            read_at: Instant::now(),
        }
    }

    #[test]
    fn elapsed_time_runs_only_while_playing_and_stops_at_the_end() {
        let mut playing = player("", true);
        let start = playing.read_at;
        assert_eq!(
            playing.elapsed(start + Duration::from_secs(2)),
            Duration::from_secs(6)
        );
        assert_eq!(
            playing.elapsed(start + Duration::from_secs(90)),
            Duration::from_secs(30)
        );
        playing.playing = false;
        assert_eq!(
            playing.elapsed(start + Duration::from_secs(2)),
            Duration::from_secs(4)
        );
    }

    #[test]
    fn elapsed_time_runs_at_the_players_rate_and_past_an_unknown_length() {
        let mut playing = player("", true);
        let later = playing.read_at + Duration::from_secs(3);
        playing.rate = 2.0;
        assert_eq!(playing.elapsed(later), Duration::from_secs(10));
        playing.rate = 0.0;
        assert_eq!(playing.elapsed(later), Duration::from_secs(4));
        playing.rate = f64::NAN;
        assert_eq!(playing.elapsed(later), Duration::from_secs(4));
        playing.rate = 1.0;
        playing.length = Duration::ZERO;
        assert_eq!(playing.elapsed(later), Duration::from_secs(7));
    }

    #[test]
    fn the_shown_second_ends_sooner_at_a_faster_rate_and_never_while_paused() {
        let mut playing = player("", true);
        playing.position = Duration::from_millis(4250);
        let now = playing.read_at;
        assert_eq!(
            playing.second_ends_in(now),
            Some(Duration::from_millis(750))
        );
        playing.rate = 2.0;
        assert_eq!(
            playing.second_ends_in(now),
            Some(Duration::from_millis(375))
        );
        playing.rate = 0.0;
        assert_eq!(playing.second_ends_in(now), None);
        playing.rate = 1.0;
        playing.playing = false;
        assert_eq!(playing.second_ends_in(now), None);
    }

    #[test]
    fn a_position_in_whole_seconds_does_not_pull_an_exact_clock_back() {
        let clock = Duration::from_millis(14_001);
        assert!(!drifted(clock, Duration::from_secs(13)));
        assert!(!drifted(clock, Duration::from_secs(15)));
        assert!(drifted(clock, Duration::from_secs(12)));
        assert!(drifted(clock, Duration::from_secs(114)));
    }

    #[test]
    fn a_seeked_signal_gives_its_sender_and_the_exact_position() {
        let signal = |member| {
            Message::signal(PATH, PLAYER, member)
                .and_then(|signal| signal.sender(":1.31"))
                .and_then(|signal| signal.build(&6_620_854_i64))
                .unwrap()
        };
        assert_eq!(
            sought(&signal("Seeked")),
            Some((":1.31".to_owned(), Duration::from_micros(6_620_854)))
        );
        assert_eq!(sought(&signal("Sought")), None);
    }

    #[test]
    fn a_playing_player_is_followed_first_and_a_pause_keeps_the_one_followed() {
        let listed = |first: bool, second: bool| {
            vec![
                ("Paused".to_owned(), player("first", first)),
                ("Paused".to_owned(), player("second", second)),
                ("Stopped".to_owned(), player("stopped", true)),
            ]
        };
        let name = |followed: Option<Playing>| followed.map(|playing| playing.player);
        assert_eq!(
            name(followed(listed(false, true), Some("first"))),
            Some("second".to_owned())
        );
        assert_eq!(
            name(followed(listed(false, false), Some("second"))),
            Some("second".to_owned())
        );
        assert_eq!(
            name(followed(listed(true, true), Some("second"))),
            Some("second".to_owned())
        );
        assert_eq!(
            name(followed(listed(false, false), None)),
            Some("first".to_owned())
        );
        assert_eq!(name(followed(Vec::new(), Some("first"))), None);
    }
}
