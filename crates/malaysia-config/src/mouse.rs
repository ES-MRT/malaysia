use std::ops::RangeInclusive;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Deserializer, Serialize};

pub const TRACKING_SPEEDS: RangeInclusive<f32> = -1.0..=1.0;
pub const SCROLL_SPEEDS: RangeInclusive<f32> = 0.25..=1.75;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Mouse {
    #[serde(deserialize_with = "tracking_speed")]
    pub tracking_speed: f32,
    pub acceleration: bool,
    pub natural_scrolling: bool,
    pub secondary_click: SecondaryButton,
    #[serde(deserialize_with = "scroll_speed")]
    pub scroll_speed: f32,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum SecondaryButton {
    #[default]
    Right,
    Left,
}

pub fn tracking_speed<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, TRACKING_SPEEDS)
}

pub fn scroll_speed<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, SCROLL_SPEEDS)
}

impl Mouse {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "tracking-speed",
            ValueKind::Number(
                *TRACKING_SPEEDS.start() as f64,
                *TRACKING_SPEEDS.end() as f64,
            ),
            "How fast the pointer follows the mouse: -1 is slowest, 0 is the usual speed, 1 is fastest.",
        ),
        Setting::new(
            "acceleration",
            ValueKind::Switch,
            "The pointer goes farther when the mouse moves faster.",
        ),
        Setting::new(
            "natural-scrolling",
            ValueKind::Switch,
            "Content follows the finger on the mouse wheel (natural scrolling).",
        ),
        Setting::new(
            "secondary-click",
            ValueKind::Choice(&["right", "left"]),
            "The mouse button that right-clicks; the other one clicks.",
        ),
        Setting::new(
            "scroll-speed",
            ValueKind::Number(*SCROLL_SPEEDS.start() as f64, *SCROLL_SPEEDS.end() as f64),
            "How far the mouse wheel scrolls: 1 is the usual distance, 0.5 half of it.",
        ),
    ];

    pub fn load() -> Mouse {
        crate::load("mouse")
    }
}

impl Default for Mouse {
    fn default() -> Mouse {
        Mouse {
            tracking_speed: 0.0,
            acceleration: true,
            natural_scrolling: false,
            secondary_click: SecondaryButton::default(),
            scroll_speed: 1.0,
        }
    }
}
