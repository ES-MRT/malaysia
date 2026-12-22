use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Keyboard {
    pub repeat_delay: u16,
    pub repeat_rate: u16,
}

impl Keyboard {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "repeat-delay",
            ValueKind::Integer(0, u16::MAX as i64),
            "Milliseconds a key is held before it starts repeating.",
        ),
        Setting::new(
            "repeat-rate",
            ValueKind::Integer(0, u16::MAX as i64),
            "Times per second a held key repeats.",
        ),
    ];
}

impl Default for Keyboard {
    fn default() -> Keyboard {
        Keyboard {
            repeat_delay: 200,
            repeat_rate: 25,
        }
    }
}

impl Keyboard {
    pub fn load() -> Keyboard {
        crate::load("keyboard")
    }
}
