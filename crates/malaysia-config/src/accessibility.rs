use std::ops::RangeInclusive;

use serde::{Deserialize, Deserializer};

pub const DISPLAY_CONTRAST: RangeInclusive<f32> = 1.0..=4.0;

#[derive(Debug, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Accessibility {
    pub shake_to_locate: bool,
    pub invert_colors: bool,
    #[serde(deserialize_with = "display_contrast")]
    pub display_contrast: f32,
    pub color_filters: bool,
    pub color_filter: ColorFilter,
    #[serde(deserialize_with = "intensity")]
    pub color_filter_intensity: f32,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum ColorFilter {
    #[default]
    Grayscale,
    RedGreen,
    GreenRed,
    BlueYellow,
}

impl ColorFilter {
    pub const ALL: [ColorFilter; 4] = [
        ColorFilter::Grayscale,
        ColorFilter::RedGreen,
        ColorFilter::GreenRed,
        ColorFilter::BlueYellow,
    ];

    pub fn key(self) -> &'static str {
        match self {
            ColorFilter::Grayscale => "grayscale",
            ColorFilter::RedGreen => "red-green",
            ColorFilter::GreenRed => "green-red",
            ColorFilter::BlueYellow => "blue-yellow",
        }
    }
}

impl Default for Accessibility {
    fn default() -> Accessibility {
        Accessibility {
            shake_to_locate: true,
            invert_colors: false,
            display_contrast: *DISPLAY_CONTRAST.start(),
            color_filters: false,
            color_filter: ColorFilter::Grayscale,
            color_filter_intensity: 1.0,
        }
    }
}

fn display_contrast<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    Ok(f32::deserialize(deserializer)?.clamp(*DISPLAY_CONTRAST.start(), *DISPLAY_CONTRAST.end()))
}

fn intensity<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    Ok(f32::deserialize(deserializer)?.clamp(0.0, 1.0))
}

impl Accessibility {
    pub fn load() -> Accessibility {
        crate::load("accessibility")
    }

    pub fn store(key: &str, value: impl Into<toml::Value>) -> std::io::Result<()> {
        crate::store("accessibility", key, value)
    }
}
