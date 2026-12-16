use ctappearance::lenient;
use serde::Deserialize;

#[derive(Debug, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Trackpad {
    pub tap_to_click: bool,
    pub natural_scrolling: bool,
    #[serde(deserialize_with = "lenient")]
    pub secondary_click: SecondaryClick,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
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
        ctappearance::load_domain("trackpad")
    }
}
