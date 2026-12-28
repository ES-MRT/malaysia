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
    pub overlay: GameOverlay,
    pub frame_limit: u32,
    pub battery_frame_limit: u32,
    pub background_frame_limit: u32,
    pub scaling: GameScaling,
    pub instant_replay: bool,
    pub replay_seconds: u32,
    pub graphics_card: String,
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

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum GameOverlay {
    #[default]
    None,
    Frames,
    Card,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum GameScaling {
    #[default]
    None,
    Whole,
    Sharp,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum VerticalSync {
    #[default]
    Automatic,
    On,
    Off,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Sharpness {
    #[default]
    None,
    Medium,
    High,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Game {
    pub name: String,
    pub icon: Option<PathBuf>,
    pub on: bool,
    pub frame_limit: Option<u32>,
    pub vertical_sync: VerticalSync,
    pub sharpness: Sharpness,
}

impl Default for Game {
    fn default() -> Game {
        Game {
            name: String::new(),
            icon: None,
            on: true,
            frame_limit: None,
            vertical_sync: VerticalSync::Automatic,
            sharpness: Sharpness::None,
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
            overlay: GameOverlay::None,
            frame_limit: 0,
            battery_frame_limit: 0,
            background_frame_limit: 0,
            scaling: GameScaling::None,
            instant_replay: false,
            replay_seconds: 30,
            graphics_card: GameMode::AUTOMATIC_CARD.to_owned(),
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

impl GameOverlay {
    pub const ALL: [(GameOverlay, &str); 3] = [
        (GameOverlay::Frames, "frames"),
        (GameOverlay::Card, "card"),
        (GameOverlay::None, "none"),
    ];
}

impl GameScaling {
    pub const ALL: [(GameScaling, &str); 3] = [
        (GameScaling::None, "none"),
        (GameScaling::Whole, "whole"),
        (GameScaling::Sharp, "sharp"),
    ];
}

impl VerticalSync {
    pub const ALL: [(VerticalSync, &str); 3] = [
        (VerticalSync::Automatic, "automatic"),
        (VerticalSync::On, "on"),
        (VerticalSync::Off, "off"),
    ];

    pub fn environment(self) -> &'static [&'static str] {
        match self {
            VerticalSync::Automatic => &[],
            VerticalSync::On => &[
                "MESA_VK_WSI_PRESENT_MODE=fifo",
                "vblank_mode=3",
                "__GL_SYNC_TO_VBLANK=1",
            ],
            VerticalSync::Off => &[
                "MESA_VK_WSI_PRESENT_MODE=mailbox",
                "vblank_mode=0",
                "__GL_SYNC_TO_VBLANK=0",
            ],
        }
    }
}

impl Sharpness {
    pub const ALL: [(Sharpness, &str); 3] = [
        (Sharpness::None, "none"),
        (Sharpness::Medium, "medium"),
        (Sharpness::High, "high"),
    ];
}

impl GameMode {
    pub const AUTOMATIC_CARD: &str = "automatic";
    pub const FRAME_LIMITS: [u32; 5] = [0, 30, 60, 120, 144];
    pub const BATTERY_FRAME_LIMITS: [u32; 4] = [0, 30, 40, 60];
    pub const BACKGROUND_FRAME_LIMITS: [u32; 5] = [0, 10, 20, 30, 60];
    pub const REPLAY_LENGTHS: [u32; 4] = [15, 30, 60, 120];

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
            "overlay",
            ValueKind::Choice(&["none", "frames", "card"]),
            "What Game Mode writes over the game: nothing, the frames per second, or also the use and temperature of the graphics card.",
        ),
        Setting::new(
            "frame-limit",
            ValueKind::Integer(0, 1000),
            "The most frames per second a game may show in Game Mode; 0 is no limit.",
        ),
        Setting::new(
            "battery-frame-limit",
            ValueKind::Integer(0, 1000),
            "The most frames per second a game may show without power, when it is lower than its own limit; 0 adds no limit.",
        ),
        Setting::new(
            "background-frame-limit",
            ValueKind::Integer(0, 1000),
            "The most frames per second a game may show while another window is in front; 0 is no limit.",
        ),
        Setting::new(
            "scaling",
            ValueKind::Choice(&["none", "whole", "sharp"]),
            "How Game Mode enlarges a game drawn smaller than the display: none leaves it to the game, whole uses exact multiples, sharp smooths and sharpens it.",
        ),
        Setting::new(
            "instant-replay",
            ValueKind::Switch,
            "Game Mode keeps the last seconds of the game in memory, to save them on request.",
        ),
        Setting::new(
            "replay-seconds",
            ValueKind::Integer(5, 120),
            "How many of the last seconds of the game instant-replay keeps; more seconds take more memory.",
        ),
        Setting::new(
            "graphics-card",
            ValueKind::Text,
            "The graphics card that runs the games opened from the desktop: automatic, or a card's PCI address, such as 0000:03:00.0. A card that is not connected counts as automatic.",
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
            "The games that filled the screen, by app id: name, icon, on (whether Game Mode turns on for them), frame-limit, vertical-sync and sharpness.",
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

    pub fn frame_limit_of(&self, game: &str) -> u32 {
        self.games
            .get(game)
            .and_then(|game| game.frame_limit)
            .unwrap_or(self.frame_limit)
    }

    pub fn front_limit(&self, game: &str, on_battery: bool) -> u32 {
        self.with_battery(self.frame_limit_of(game), on_battery)
    }

    pub fn background_limit(&self, on_battery: bool) -> u32 {
        match self.mode {
            GameModeChoice::Off => 0,
            _ => self.with_battery(self.background_frame_limit, on_battery),
        }
    }

    pub fn is_known_game(&self, app_id: &str) -> bool {
        self.games.get(app_id).is_some_and(|game| game.on)
    }

    fn with_battery(&self, limit: u32, on_battery: bool) -> u32 {
        match (limit, self.battery_frame_limit) {
            (limit, 0) => limit,
            (limit, _) if !on_battery => limit,
            (0, battery) => battery,
            (limit, battery) => limit.min(battery),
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

    #[test]
    fn without_power_a_game_takes_the_lower_of_its_limit_and_the_one_of_the_battery() {
        let mut settings: GameMode = crate::tolerant(
            "battery-frame-limit = 40\n[games.quake]\nframe-limit = 30\n[games.chess]\nframe-limit = 144"
                .parse()
                .unwrap(),
        );
        let limits = |settings: &GameMode, on_battery| {
            ["quake", "chess", "new"].map(|game| settings.front_limit(game, on_battery))
        };
        assert_eq!(limits(&settings, false), [30, 144, 0]);
        assert_eq!(limits(&settings, true), [30, 40, 40]);
        settings.battery_frame_limit = 0;
        assert_eq!(limits(&settings, true), [30, 144, 0]);
    }
}
