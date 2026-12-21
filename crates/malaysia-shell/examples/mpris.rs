use std::collections::HashMap;

use zbus::connection::Builder;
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
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn play_pause(&mut self) {
        self.playing = !self.playing;
    }

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        match self.playing {
            true => "Playing",
            false => "Paused",
        }
    }

    #[zbus(property)]
    fn position(&self) -> i64 {
        POSITION_MICROS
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
