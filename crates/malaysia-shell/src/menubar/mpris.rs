use std::path::PathBuf;
use std::time::{Duration, Instant};

use bk::extension::connection;
use cursetools::bus::{Feed, Properties, SETTLE, get};
use futures_channel::mpsc::UnboundedSender;
use futures_util::{FutureExt, StreamExt};
use zbus::fdo::DBusProxy;
use zbus::{Connection, MatchRule, MessageStream};

use super::bus::{session, within};

pub(crate) const PREFIX: &str = "org.mpris.MediaPlayer2.";
pub(crate) const PATH: &str = "/org/mpris/MediaPlayer2";
pub(crate) const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Playing {
    pub(crate) player: String,
    pub(crate) title: String,
    pub(crate) subtitle: String,
    pub(crate) artwork: Option<PathBuf>,
    pub(crate) playing: bool,
    pub(crate) position: Duration,
    pub(crate) length: Duration,
    pub(super) read_at: Instant,
}

impl Playing {
    pub(super) fn elapsed(&self, now: Instant) -> Duration {
        let moved = match self.playing {
            true => now.saturating_duration_since(self.read_at),
            false => Duration::ZERO,
        };
        (self.position + moved).min(self.length.max(self.position))
    }
}

pub(crate) fn watch(sender: UnboundedSender<Feed<Playing>>) {
    async_io::block_on(async {
        if let Err(error) = follow(&sender).await {
            eprintln!("Now Playing does not follow MPRIS: {error}");
            let _ = sender.unbounded_send(Feed::Missing);
        }
    });
}

async fn follow(sender: &UnboundedSender<Feed<Playing>>) -> zbus::Result<()> {
    let bus = connection().await?;
    let dbus = DBusProxy::new(&bus).await?;
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .path(PATH)?
        .build();
    let mut signals = MessageStream::for_match_rule(rule, &bus, None).await?;
    let mut owners = dbus.receive_name_owner_changed().await?;
    loop {
        let shown = match read(&bus, &dbus).await {
            Some(playing) => Feed::Ready(playing),
            None => Feed::Missing,
        };
        if sender.unbounded_send(shown).is_err() {
            return Ok(());
        }
        loop {
            futures_util::select! {
                signal = signals.next().fuse() => if signal.is_some() { break } else { return Ok(()) },
                change = owners.next().fuse() => match change {
                    Some(change) if change.args().is_ok_and(|args| args.name().starts_with(PREFIX)) => break,
                    Some(_) => continue,
                    None => return Ok(()),
                },
            }
        }
        async_io::Timer::after(SETTLE).await;
        while let Some(Some(_)) = signals.next().now_or_never() {}
    }
}

async fn read(bus: &Connection, dbus: &DBusProxy<'_>) -> Option<Playing> {
    followed(players(bus, dbus).await.ok()?)
}

pub(crate) fn followed(players: Vec<(String, Playing)>) -> Option<Playing> {
    let mut found: Vec<Playing> = players
        .into_iter()
        .filter(|(status, _)| status != "Stopped")
        .map(|(_, playing)| playing)
        .collect();
    found.sort_by_key(|playing| !playing.playing);
    found.into_iter().next()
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
        let Some(player) = properties(bus, name, PLAYER).await else {
            continue;
        };
        let status: String = get(&player, "PlaybackStatus").unwrap_or_default();
        let identity: String = match properties(bus, name, ROOT).await {
            Some(root) => get(&root, "Identity").unwrap_or_default(),
            None => String::new(),
        };
        let playing = playing(name.to_string(), &player, status == "Playing", identity);
        found.push((status, playing));
    }
    Ok(found)
}

async fn properties(bus: &Connection, name: &str, interface: &str) -> Option<Properties> {
    within(bus.call_method(Some(name), PATH, Some(PROPERTIES), "GetAll", &(interface,)))
        .await
        .ok()?
        .body()
        .deserialize()
        .ok()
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
    let microseconds = |value: i64| Duration::from_micros(value.max(0) as u64);
    Playing {
        title: if title.is_empty() {
            identity.clone()
        } else {
            title
        },
        subtitle: artists.join(", "),
        artwork,
        playing,
        position: microseconds(get(properties, "Position").unwrap_or_default()),
        length: microseconds(length),
        read_at: Instant::now(),
        player,
    }
}

pub(crate) fn control(player: &str, method: &'static str) {
    let player = player.to_owned();
    std::thread::spawn(move || {
        let sent = session().and_then(|bus| {
            bus.call_method(Some(player.as_str()), PATH, Some(PLAYER), method, &())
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

    #[test]
    fn elapsed_time_runs_only_while_playing_and_stops_at_the_end() {
        let start = Instant::now();
        let mut playing = Playing {
            player: String::new(),
            title: String::new(),
            subtitle: String::new(),
            artwork: None,
            playing: true,
            position: Duration::from_secs(4),
            length: Duration::from_secs(30),
            read_at: start,
        };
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
}
