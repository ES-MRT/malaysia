use std::collections::HashMap;
use std::time::Instant;

use zbus::connection::Builder;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, Value};

const NAME: &str = "org.mpris.MediaPlayer2.MalaysiaTest";
const PATH: &str = "/org/mpris/MediaPlayer2";
const LENGTH_MICROS: i64 = 423_000_000;
const POSITION_MICROS: i64 = 143_000_000;

struct Root;

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    #[zbus(property)]
    fn identity(&self) -> &str {
        "Malaysia Test Player"
    }
}

struct Player {
    title: String,
    artist: String,
    art: String,
    playing: bool,
    announces_seeks: bool,
    rate: f64,
    held: i64,
    held_at: Instant,
}

impl Player {
    fn position_now(&self) -> i64 {
        let played = match self.playing {
            true => (self.held_at.elapsed().as_micros() as f64 * self.rate) as i64,
            false => 0,
        };
        (self.held + played).rem_euclid(LENGTH_MICROS)
    }

    fn hold(&mut self, position: i64) {
        self.held = position.rem_euclid(LENGTH_MICROS);
        self.held_at = Instant::now();
    }

    async fn jump(&mut self, position: i64, emitter: &SignalEmitter<'_>) -> zbus::fdo::Result<()> {
        self.hold(position);
        if self.announces_seeks {
            Self::seeked(emitter, self.held).await?;
        }
        Ok(())
    }
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    async fn play_pause(
        &mut self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        self.hold(self.position_now());
        self.playing = !self.playing;
        self.playback_status_changed(&emitter).await?;
        Ok(())
    }

    async fn seek(
        &mut self,
        offset: i64,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        self.jump(self.position_now() + offset, &emitter).await
    }

    async fn set_position(
        &mut self,
        _track: ObjectPath<'_>,
        position: i64,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        self.jump(position, &emitter).await
    }

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        match self.playing {
            true => "Playing",
            false => "Paused",
        }
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        self.rate
    }

    #[zbus(property)]
    fn set_rate(&mut self, rate: f64) {
        self.hold(self.position_now());
        self.rate = rate;
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        self.position_now()
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<&str, Value<'_>> {
        HashMap::from([
            (
                "mpris:trackid",
                Value::from(ObjectPath::from_static_str_unchecked(
                    "/org/malaysia/test/track",
                )),
            ),
            ("mpris:length", Value::from(LENGTH_MICROS)),
            ("xesam:title", Value::from(self.title.as_str())),
            ("xesam:artist", Value::from(vec![self.artist.as_str()])),
            ("mpris:artUrl", Value::from(self.art.as_str())),
        ])
    }
}

fn main() -> zbus::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let word = |at: usize| args.get(at).cloned().unwrap_or_default();
    let player = Player {
        title: word(0),
        artist: word(1),
        art: word(2),
        playing: word(3) != "paused",
        announces_seeks: word(4) != "quiet",
        rate: 1.0,
        held: POSITION_MICROS,
        held_at: Instant::now(),
    };
    async_io::block_on(async {
        let _connection = Builder::session()?
            .name(NAME)?
            .serve_at(PATH, Root)?
            .serve_at(PATH, player)?
            .build()
            .await?;
        std::future::pending::<zbus::Result<()>>().await
    })
}
