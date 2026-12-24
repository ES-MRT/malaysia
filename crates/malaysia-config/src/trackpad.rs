use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

use crate::mouse::{SCROLL_SPEEDS, TRACKING_SPEEDS, scroll_speed, tracking_speed};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Trackpad {
    #[serde(deserialize_with = "tracking_speed")]
    pub tracking_speed: f32,
    pub tap_to_click: bool,
    pub natural_scrolling: bool,
    pub secondary_click: SecondaryClick,
    #[serde(deserialize_with = "scroll_speed")]
    pub scroll_speed: f32,
    pub swipe_between_desktops: SwipeFingers,
    pub mission_control: SwipeFingers,
}

impl Trackpad {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "tracking-speed",
            ValueKind::Number(
                *TRACKING_SPEEDS.start() as f64,
                *TRACKING_SPEEDS.end() as f64,
            ),
            "How fast the pointer follows a finger on the trackpad: -1 is slowest, 0 is the usual speed, 1 is fastest.",
        ),
        Setting::new(
            "tap-to-click",
            ValueKind::Switch,
            "A tap on the trackpad clicks.",
        ),
        Setting::new(
            "natural-scrolling",
            ValueKind::Switch,
            "Content follows the fingers when scrolling (natural scrolling).",
        ),
        Setting::new(
            "secondary-click",
            ValueKind::Choice(&["two-fingers", "bottom-right-corner"]),
            "How the trackpad right-clicks: a two-finger click or a click in its bottom right corner.",
        ),
        Setting::new(
            "scroll-speed",
            ValueKind::Number(*SCROLL_SPEEDS.start() as f64, *SCROLL_SPEEDS.end() as f64),
            "How far two fingers scroll on the trackpad: 1 is the usual distance, 0.5 half of it.",
        ),
        Setting::new(
            "swipe-between-desktops",
            ValueKind::Choice(SwipeFingers::KEYS),
            "How many fingers swipe left or right on the trackpad to change desktop.",
        ),
        Setting::new(
            "mission-control",
            ValueKind::Choice(SwipeFingers::KEYS),
            "How many fingers swipe up on the trackpad to open Mission Control, and down to close it.",
        ),
    ];
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum SecondaryClick {
    #[default]
    TwoFingers,
    BottomRightCorner,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum SwipeFingers {
    Off,
    #[default]
    Three,
    Four,
}

impl SwipeFingers {
    pub const ALL: [SwipeFingers; 3] = [Self::Off, Self::Three, Self::Four];
    pub const KEYS: &[&str] = &["off", "three", "four"];

    pub fn count(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Three => 3,
            Self::Four => 4,
        }
    }
}

impl Default for Trackpad {
    fn default() -> Trackpad {
        Trackpad {
            tracking_speed: 0.0,
            tap_to_click: true,
            natural_scrolling: true,
            secondary_click: SecondaryClick::default(),
            scroll_speed: 1.0,
            swipe_between_desktops: SwipeFingers::default(),
            mission_control: SwipeFingers::default(),
        }
    }
}

impl Trackpad {
    pub fn load() -> Trackpad {
        crate::load("trackpad")
    }
}
