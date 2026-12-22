use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct OtherDesktops {
    pub firefox_traffic_lights: bool,
}

impl OtherDesktops {
    pub const DOMAIN: &str = "other-desktops";

    pub const SETTINGS: &[Setting] = &[Setting::new(
        "firefox-traffic-lights",
        ValueKind::Switch,
        "Firefox's title-bar buttons are drawn as macOS traffic lights; Malaysia adds a stylesheet to each Firefox profile and takes it away when this is off.",
    )];

    pub fn load() -> OtherDesktops {
        crate::load(Self::DOMAIN)
    }
}
