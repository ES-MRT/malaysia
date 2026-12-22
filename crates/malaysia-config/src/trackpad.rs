use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Trackpad {
    pub tap_to_click: bool,
    pub natural_scrolling: bool,
    pub secondary_click: SecondaryClick,
}

impl Trackpad {
    pub const SETTINGS: &[Setting] = &[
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
    ];
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum SecondaryClick {
    #[default]
    TwoFingers,
    BottomRightCorner,
}

impl Default for Trackpad {
    fn default() -> Trackpad {
        Trackpad {
            tap_to_click: true,
            natural_scrolling: true,
            secondary_click: SecondaryClick::default(),
        }
    }
}

impl Trackpad {
    pub fn load() -> Trackpad {
        crate::load("trackpad")
    }
}
