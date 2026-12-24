use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

const DOMAIN: &str = "game-mode";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct GameMode {
    pub mode: GameModeChoice,
    pub performance_profile: bool,
    pub silence_notifications: bool,
    pub pause_indexing: bool,
    pub active: bool,
    pub silenced: bool,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub games: BTreeMap<String, Game>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum GameModeChoice {
    #[default]
    Automatic,
    On,
    Off,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Game {
    pub name: String,
    pub icon: Option<PathBuf>,
    pub on: bool,
}

impl Default for Game {
    fn default() -> Game {
        Game {
            name: String::new(),
            icon: None,
            on: true,
        }
    }
}

impl Default for GameMode {
    fn default() -> GameMode {
        GameMode {
            mode: GameModeChoice::Automatic,
            performance_profile: true,
            silence_notifications: true,
            pause_indexing: true,
            active: false,
            silenced: false,
            games: BTreeMap::new(),
        }
    }
}

impl GameModeChoice {
    pub const ALL: [GameModeChoice; 3] = [
        GameModeChoice::Automatic,
        GameModeChoice::On,
        GameModeChoice::Off,
    ];

    pub fn key(self) -> &'static str {
        match self {
            GameModeChoice::Automatic => "automatic",
            GameModeChoice::On => "on",
            GameModeChoice::Off => "off",
        }
    }
}

impl GameMode {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "mode",
            ValueKind::Choice(&["automatic", "on", "off"]),
            "When Game Mode is on: automatic turns it on while a game fills the screen in front, on keeps it on, off never turns it on.",
        ),
        Setting::new(
            "performance-profile",
            ValueKind::Switch,
            "Game Mode holds the performance power profile, unless Low Power Mode is on.",
        ),
        Setting::new(
            "silence-notifications",
            ValueKind::Switch,
            "Game Mode turns on Do Not Disturb.",
        ),
        Setting::new(
            "pause-indexing",
            ValueKind::Switch,
            "Game Mode pauses Haibara's indexing of files.",
        ),
        Setting::new(
            "active",
            ValueKind::Switch,
            "Game Mode is on now; the desktop keeps it.",
        )
        .read_only(),
        Setting::new(
            "silenced",
            ValueKind::Switch,
            "Game Mode turned on Do Not Disturb and turns it off when it ends; the desktop keeps it.",
        )
        .read_only(),
        Setting::new(
            "games",
            ValueKind::Table,
            "The games that filled the screen, by app id: name, icon and on, whether Game Mode turns on for them.",
        )
        .read_only(),
    ];

    pub fn load() -> GameMode {
        crate::load(DOMAIN)
    }

    pub fn runs(&self, game: Option<&str>) -> bool {
        match (self.mode, game) {
            (GameModeChoice::Off, _) => false,
            (_, Some(game)) => self.games.get(game).is_none_or(|game| game.on),
            (mode, None) => mode == GameModeChoice::On,
        }
    }

    pub fn pauses_indexing(&self) -> bool {
        self.active && self.pause_indexing
    }
}

pub fn store_game(app_id: &str, key: &str, value: impl Into<toml::Value>) -> io::Result<()> {
    crate::store_at(DOMAIN, &["games", app_id, key], value.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_turned_off_stays_off_in_every_mode_and_without_a_game_only_on_runs() {
        let mut settings: GameMode = crate::tolerant(
            "[games.quake]\non = false\n[games.chess]\nname = \"Chess\""
                .parse()
                .unwrap(),
        );
        let runs = |settings: &GameMode| {
            [Some("quake"), Some("chess"), Some("new"), None].map(|game| settings.runs(game))
        };
        assert_eq!(runs(&settings), [false, true, true, false]);
        settings.mode = GameModeChoice::On;
        assert_eq!(runs(&settings), [false, true, true, true]);
        settings.mode = GameModeChoice::Off;
        assert_eq!(runs(&settings), [false; 4]);
    }
}
