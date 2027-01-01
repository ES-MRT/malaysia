use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct ScreenFrame {
    pub shown: bool,
    pub dock: FrameDock,
    #[serde(flatten)]
    pub surface: EdgeSurface,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct EdgeSurface {
    pub color: EdgeColor,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_color: Option<[f32; 3]>,
    pub background: EdgeBackground,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum EdgeColor {
    #[default]
    Automatic,
    Light,
    Dark,
    Accent,
    Wallpaper,
    Custom,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum EdgeBackground {
    #[default]
    Blurred,
    Solid,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum FrameDock {
    #[default]
    PartOfFrame,
    Independent,
}

pub(crate) const EDGE_COLORS: ValueKind = ValueKind::Choice(&[
    "automatic",
    "light",
    "dark",
    "accent",
    "wallpaper",
    "custom",
]);
pub(crate) const EDGE_BACKGROUNDS: ValueKind = ValueKind::Choice(&["blurred", "solid"]);

impl ScreenFrame {
    pub const DOMAIN: &str = "screen-frame";

    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "shown",
            ValueKind::Switch,
            "A frame with round inner corners goes around each display; the menu bar is part of it.",
        ),
        Setting::new(
            "dock",
            ValueKind::Choice(&["part-of-frame", "independent"]),
            "The Dock joins the frame, or keeps its own glass a little further in.",
        ),
        Setting::new(
            "color",
            EDGE_COLORS,
            "Color of the frame: automatic is a neutral gray, wallpaper the picture's own, custom the one in custom-color.",
        ),
        Setting::new(
            "custom-color",
            ValueKind::Color,
            "Color of the frame while color is custom.",
        ),
        Setting::new(
            "background",
            EDGE_BACKGROUNDS,
            "The frame shows what is behind it blurred, or is solid.",
        ),
    ];

    pub fn load() -> ScreenFrame {
        crate::load(ScreenFrame::DOMAIN)
    }
}
