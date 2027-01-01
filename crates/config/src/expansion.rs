use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

use crate::screen_frame::{EDGE_BACKGROUNDS, EDGE_COLORS, EDGE_TRANSPARENCY, EdgeSurface};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Expansion {
    pub domains: DomainsAxis,
    #[serde(flatten)]
    pub surface: EdgeSurface,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum DomainsAxis {
    #[default]
    Horizontal,
    Vertical,
}

impl Expansion {
    pub const DOMAIN: &str = "expansion";

    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "domains",
            ValueKind::Choice(&["horizontal", "vertical"]),
            "Domains are beside each other, or one under another.",
        ),
        Setting::new(
            "color",
            EDGE_COLORS,
            "Color of the bar with the domains: automatic is a neutral gray, wallpaper the picture's own, custom the one in custom-color.",
        ),
        Setting::new(
            "custom-color",
            ValueKind::Color,
            "Color of that bar while color is custom.",
        ),
        Setting::new(
            "background",
            EDGE_BACKGROUNDS,
            "That bar shows what is behind it blurred, or is solid.",
        ),
        Setting::new(
            "transparency",
            EDGE_TRANSPARENCY,
            "How much of what is behind shows through that bar while background is solid, from 0 to 0.9.",
        ),
    ];

    pub fn load() -> Expansion {
        crate::load(Expansion::DOMAIN)
    }
}
