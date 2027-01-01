use std::io;
use std::ops::RangeInclusive;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Deserializer, Serialize};

use crate::{AppearanceConfig, Keyboard, store};

pub const DISPLAY_CONTRAST: RangeInclusive<f32> = 1.0..=2.0;
pub const COLOR_FILTER_INTENSITY: RangeInclusive<f32> = 0.15..=1.0;
pub const POINTER_SIZE: RangeInclusive<f32> = 1.0..=4.0;
pub const POINTER_OUTLINE: [f32; 3] = [1.0; 3];
pub const POINTER_FILL: [f32; 3] = [0.0; 3];
pub const ZOOM: RangeInclusive<f32> = 1.0..=20.0;
pub const SLOW_KEYS_DELAY: RangeInclusive<f32> = 0.1..=2.0;
pub const MOUSE_KEYS_DELAY: RangeInclusive<f32> = 0.1..=2.0;
pub const MOUSE_KEYS_SPEED: RangeInclusive<f32> = 100.0..=3000.0;

const MOVED_FROM_APPEARANCE: [&str; 7] = [
    "shake_to_locate",
    "pointer_size",
    "invert_colors",
    "display_contrast",
    "color_filters",
    "color_filter",
    "color_filter_intensity",
];

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Accessibility {
    pub shake_to_locate: bool,
    #[serde(deserialize_with = "pointer_size")]
    pub pointer_size: f32,
    #[serde(deserialize_with = "color")]
    pub pointer_outline_color: [f32; 3],
    #[serde(deserialize_with = "color")]
    pub pointer_fill_color: [f32; 3],
    pub invert_colors: bool,
    #[serde(deserialize_with = "display_contrast")]
    pub display_contrast: f32,
    pub color_filters: bool,
    pub color_filter: ColorFilter,
    #[serde(deserialize_with = "intensity")]
    pub color_filter_intensity: f32,
    #[serde(deserialize_with = "color")]
    pub color_tint: [f32; 3],
    pub zoom_scroll: bool,
    #[serde(deserialize_with = "zoom")]
    pub zoom_minimum: f32,
    #[serde(deserialize_with = "zoom")]
    pub zoom_maximum: f32,
    pub sticky_keys: bool,
    pub sticky_keys_shortcut: bool,
    pub sticky_keys_display: bool,
    pub slow_keys: bool,
    #[serde(deserialize_with = "slow_keys_delay")]
    pub slow_keys_delay: f32,
    pub mouse_keys: bool,
    pub mouse_keys_shortcut: bool,
    #[serde(deserialize_with = "mouse_keys_delay")]
    pub mouse_keys_delay: f32,
    #[serde(deserialize_with = "mouse_keys_speed")]
    pub mouse_keys_speed: f32,
    pub shortcut_features: Vec<AccessibilityFeature>,
}

impl Accessibility {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "shake-to-locate",
            ValueKind::Switch,
            "Shaking the pointer quickly makes it grow for a moment, so it is easy to find.",
        ),
        Setting::new(
            "pointer-size",
            ValueKind::Number(*POINTER_SIZE.start() as f64, *POINTER_SIZE.end() as f64),
            "Size of the pointer, from 1 (normal) to 4 times as large.",
        ),
        Setting::new(
            "pointer-outline-color",
            ValueKind::Color,
            "Color of the pointer's outline as [red, green, blue] from 0 to 1; white is the normal one.",
        ),
        Setting::new(
            "pointer-fill-color",
            ValueKind::Color,
            "Color inside the pointer as [red, green, blue] from 0 to 1; black is the normal one.",
        ),
        Setting::new(
            "invert-colors",
            ValueKind::Switch,
            "Inverts the colors of the whole screen; Settings never leaves it on together with a color filter that shifts hue.",
        ),
        Setting::new(
            "display-contrast",
            ValueKind::Number(
                *DISPLAY_CONTRAST.start() as f64,
                *DISPLAY_CONTRAST.end() as f64,
            ),
            "Contrast of the whole screen, from 1 (normal) to 2 (most).",
        ),
        Setting::new(
            "color-filters",
            ValueKind::Switch,
            "Applies color-filter to the whole screen, for color blindness or tint; Settings never leaves it on together with invert-colors when the filter shifts hue.",
        ),
        Setting::new(
            "color-filter",
            ValueKind::Choice(&[
                "grayscale",
                "red-green",
                "green-red",
                "blue-yellow",
                "color-tint",
            ]),
            "The screen's color filter: grayscale, red-green (protanopia), green-red (deuteranopia), blue-yellow (tritanopia) or color-tint.",
        ),
        Setting::new(
            "color-filter-intensity",
            ValueKind::Number(
                *COLOR_FILTER_INTENSITY.start() as f64,
                *COLOR_FILTER_INTENSITY.end() as f64,
            ),
            "Strength of the color filter, from 0.15 to 1.",
        ),
        Setting::new(
            "color-tint",
            ValueKind::Color,
            "Color of the color-tint filter as [red, green, blue] from 0 to 1.",
        ),
        Setting::new(
            "zoom-scroll",
            ValueKind::Switch,
            "Scrolling up or down with Control held zooms the whole screen in or out around the pointer.",
        ),
        Setting::new(
            "zoom-minimum",
            ValueKind::Number(*ZOOM.start() as f64, *ZOOM.end() as f64),
            "The least the screen zoom goes back to; 1 is no zoom.",
        ),
        Setting::new(
            "zoom-maximum",
            ValueKind::Number(*ZOOM.start() as f64, *ZOOM.end() as f64),
            "The most the screen zooms in, from 1 to 20 times as large.",
        ),
        Setting::new(
            "sticky-keys",
            ValueKind::Switch,
            "Shift, Control, Option and Command stay down after a tap until the next key, and after two taps until a third.",
        ),
        Setting::new(
            "sticky-keys-shortcut",
            ValueKind::Switch,
            "Pressing Shift five times turns sticky-keys on or off.",
        ),
        Setting::new(
            "sticky-keys-display",
            ValueKind::Switch,
            "Shows on screen which keys sticky-keys holds down.",
        ),
        Setting::new(
            "slow-keys",
            ValueKind::Switch,
            "A key counts only after it is held for slow-keys-delay.",
        ),
        Setting::new(
            "slow-keys-delay",
            ValueKind::Number(
                *SLOW_KEYS_DELAY.start() as f64,
                *SLOW_KEYS_DELAY.end() as f64,
            ),
            "Seconds a key is held before slow-keys accepts it, from 0.1 to 2.",
        ),
        Setting::new(
            "mouse-keys",
            ValueKind::Switch,
            "The number pad, or 7 8 9 U O J K L with I M and the period, moves the pointer and clicks instead of typing.",
        ),
        Setting::new(
            "mouse-keys-shortcut",
            ValueKind::Switch,
            "Pressing Option five times turns mouse-keys on or off.",
        ),
        Setting::new(
            "mouse-keys-delay",
            ValueKind::Number(
                *MOUSE_KEYS_DELAY.start() as f64,
                *MOUSE_KEYS_DELAY.end() as f64,
            ),
            "Seconds a mouse key is held before the pointer keeps moving, from 0.1 to 2.",
        ),
        Setting::new(
            "mouse-keys-speed",
            ValueKind::Number(
                *MOUSE_KEYS_SPEED.start() as f64,
                *MOUSE_KEYS_SPEED.end() as f64,
            ),
            "The most points a second mouse-keys moves the pointer, from 100 to 3000.",
        ),
        Setting::new(
            "shortcut-features",
            ValueKind::List,
            "What the accessibility shortcut turns on and off: zoom, invert-colors, color-filters, increase-contrast, reduce-transparency, reduce-motion, sticky-keys, slow-keys, mouse-keys.",
        ),
    ];
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum ColorFilter {
    #[default]
    Grayscale,
    #[serde(alias = "red_green")]
    RedGreen,
    #[serde(alias = "green_red")]
    GreenRed,
    #[serde(alias = "blue_yellow")]
    BlueYellow,
    ColorTint,
}

impl ColorFilter {
    pub const ALL: [ColorFilter; 5] = [
        ColorFilter::Grayscale,
        ColorFilter::RedGreen,
        ColorFilter::GreenRed,
        ColorFilter::BlueYellow,
        ColorFilter::ColorTint,
    ];

    pub fn key(self) -> &'static str {
        match self {
            ColorFilter::Grayscale => "grayscale",
            ColorFilter::RedGreen => "red-green",
            ColorFilter::GreenRed => "green-red",
            ColorFilter::BlueYellow => "blue-yellow",
            ColorFilter::ColorTint => "color-tint",
        }
    }

    pub fn shifts_hue(self) -> bool {
        self != ColorFilter::Grayscale
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum AccessibilityFeature {
    Zoom,
    InvertColors,
    ColorFilters,
    IncreaseContrast,
    ReduceTransparency,
    ReduceMotion,
    StickyKeys,
    SlowKeys,
    MouseKeys,
}

impl AccessibilityFeature {
    pub const ALL: [AccessibilityFeature; 9] = [
        AccessibilityFeature::Zoom,
        AccessibilityFeature::InvertColors,
        AccessibilityFeature::ColorFilters,
        AccessibilityFeature::IncreaseContrast,
        AccessibilityFeature::ReduceTransparency,
        AccessibilityFeature::ReduceMotion,
        AccessibilityFeature::StickyKeys,
        AccessibilityFeature::SlowKeys,
        AccessibilityFeature::MouseKeys,
    ];

    pub fn key(self) -> &'static str {
        match self {
            AccessibilityFeature::Zoom => "zoom",
            AccessibilityFeature::InvertColors => "invert-colors",
            AccessibilityFeature::ColorFilters => "color-filters",
            AccessibilityFeature::IncreaseContrast => "increase-contrast",
            AccessibilityFeature::ReduceTransparency => "reduce-transparency",
            AccessibilityFeature::ReduceMotion => "reduce-motion",
            AccessibilityFeature::StickyKeys => "sticky-keys",
            AccessibilityFeature::SlowKeys => "slow-keys",
            AccessibilityFeature::MouseKeys => "mouse-keys",
        }
    }

    pub fn on(
        self,
        accessibility: &Accessibility,
        appearance: &AppearanceConfig,
        keyboard: &Keyboard,
    ) -> bool {
        match self {
            AccessibilityFeature::Zoom => keyboard
                .zoom_shortcuts()
                .all(|shortcut| shortcut.on(keyboard)),
            AccessibilityFeature::InvertColors => accessibility.invert_colors,
            AccessibilityFeature::ColorFilters => accessibility.color_filters,
            AccessibilityFeature::IncreaseContrast => appearance.contrast,
            AccessibilityFeature::ReduceTransparency => appearance.reduce_transparency,
            AccessibilityFeature::ReduceMotion => appearance.reduced_motion,
            AccessibilityFeature::StickyKeys => accessibility.sticky_keys,
            AccessibilityFeature::SlowKeys => accessibility.slow_keys,
            AccessibilityFeature::MouseKeys => accessibility.mouse_keys,
        }
    }

    pub fn store(self, on: bool) -> io::Result<()> {
        let (domain, key) = match self {
            AccessibilityFeature::Zoom => return Keyboard::store_zoom_shortcuts(on),
            AccessibilityFeature::IncreaseContrast => ("appearance", "contrast"),
            AccessibilityFeature::ReduceTransparency => ("appearance", "reduce_transparency"),
            AccessibilityFeature::ReduceMotion => ("appearance", "reduced_motion"),
            _ => ("accessibility", self.key()),
        };
        store(domain, key, on)?;
        let rival = match self {
            AccessibilityFeature::InvertColors => "color-filters",
            AccessibilityFeature::ColorFilters => "invert-colors",
            _ => return Ok(()),
        };
        match on && Accessibility::load().color_filter.shifts_hue() {
            true => store(domain, rival, false),
            false => Ok(()),
        }
    }
}

impl Default for Accessibility {
    fn default() -> Accessibility {
        Accessibility {
            shake_to_locate: true,
            pointer_size: *POINTER_SIZE.start(),
            pointer_outline_color: POINTER_OUTLINE,
            pointer_fill_color: POINTER_FILL,
            invert_colors: false,
            display_contrast: *DISPLAY_CONTRAST.start(),
            color_filters: false,
            color_filter: ColorFilter::Grayscale,
            color_filter_intensity: *COLOR_FILTER_INTENSITY.end(),
            color_tint: [1.0, 0.0, 0.0],
            zoom_scroll: false,
            zoom_minimum: *ZOOM.start(),
            zoom_maximum: 10.0,
            sticky_keys: false,
            sticky_keys_shortcut: false,
            sticky_keys_display: true,
            slow_keys: false,
            slow_keys_delay: 0.25,
            mouse_keys: false,
            mouse_keys_shortcut: false,
            mouse_keys_delay: 0.5,
            mouse_keys_speed: 1000.0,
            shortcut_features: AccessibilityFeature::ALL.to_vec(),
        }
    }
}

fn pointer_size<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, POINTER_SIZE)
}

fn display_contrast<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, DISPLAY_CONTRAST)
}

fn intensity<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, COLOR_FILTER_INTENSITY)
}

fn zoom<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, ZOOM)
}

fn slow_keys_delay<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, SLOW_KEYS_DELAY)
}

fn mouse_keys_delay<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, MOUSE_KEYS_DELAY)
}

fn mouse_keys_speed<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, MOUSE_KEYS_SPEED)
}

fn color<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[f32; 3], D::Error> {
    let channels = <[f32; 3]>::deserialize(deserializer)?;
    match channels.iter().any(|channel| channel.is_nan()) {
        true => Err(serde::de::Error::custom("not a number")),
        false => Ok(channels.map(|channel| channel.clamp(0.0, 1.0))),
    }
}

impl Accessibility {
    pub fn pointer_colors(&self) -> Option<[[f32; 3]; 2]> {
        let colors = [self.pointer_fill_color, self.pointer_outline_color];
        (colors != [POINTER_FILL, POINTER_OUTLINE]).then_some(colors)
    }

    pub fn load() -> Accessibility {
        crate::tolerant(with_moved_keys(
            crate::table("accessibility"),
            crate::table("appearance"),
        ))
    }
}

pub(crate) fn read(stored: toml::Table) -> toml::Table {
    crate::settings::read::<Accessibility>(with_moved_keys(stored, crate::table("appearance")))
}

fn with_moved_keys(mut accessibility: toml::Table, appearance: toml::Table) -> toml::Table {
    for (key, value) in appearance {
        if MOVED_FROM_APPEARANCE.contains(&key.as_str()) {
            accessibility.entry(key.replace('_', "-")).or_insert(value);
        }
    }
    accessibility
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(accessibility: &str, appearance: &str) -> Accessibility {
        crate::tolerant(with_moved_keys(
            accessibility.parse().unwrap(),
            appearance.parse().unwrap(),
        ))
    }

    #[test]
    fn the_old_keys_of_the_appearance_domain_apply_until_the_accessibility_domain_sets_them() {
        let appearance = "invert_colors = true\ncolor_filter = \"blue_yellow\"\npointer_size = 9.0\ncontrast = true";
        let moved = parsed("", appearance);
        assert!(moved.invert_colors);
        assert_eq!(moved.color_filter, ColorFilter::BlueYellow);
        assert_eq!(moved.pointer_size, *POINTER_SIZE.end());
        let set = parsed("invert-colors = false", appearance);
        assert!(!set.invert_colors);
        assert_eq!(set.color_filter, ColorFilter::BlueYellow);
    }
}
