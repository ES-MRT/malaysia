use std::io;

use ctappearance::{config_dir, lenient, replace_file};
use serde::{Deserialize, Deserializer};

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Dock {
    #[serde(deserialize_with = "lenient")]
    pub persistent_apps: Vec<String>,
    #[serde(deserialize_with = "lenient")]
    pub persistent_others: Vec<String>,
    #[serde(deserialize_with = "lenient")]
    pub stack_view: StackView,
    #[serde(deserialize_with = "lenient")]
    pub stack_sort: StackSort,
    #[serde(
        rename = "mineffect",
        alias = "minimize-effect",
        deserialize_with = "lenient"
    )]
    pub minimize_effect: MinimizeEffect,
    #[serde(deserialize_with = "icon_size")]
    pub tilesize: f32,
    #[serde(deserialize_with = "lenient")]
    pub magnification: bool,
    #[serde(deserialize_with = "icon_size")]
    pub largesize: f32,
    #[serde(deserialize_with = "lenient")]
    pub orientation: Orientation,
    #[serde(deserialize_with = "lenient")]
    pub minimize_to_application: bool,
    #[serde(deserialize_with = "lenient")]
    pub autohide: bool,
    #[serde(deserialize_with = "seconds")]
    pub autohide_delay: f32,
    #[serde(deserialize_with = "seconds")]
    pub autohide_time_modifier: f32,
    #[serde(deserialize_with = "lenient")]
    pub launchanim: bool,
    #[serde(deserialize_with = "lenient")]
    pub show_process_indicators: bool,
    #[serde(deserialize_with = "lenient")]
    pub show_recents: bool,
    #[serde(deserialize_with = "lenient")]
    pub recent_apps: Vec<String>,
    #[serde(rename = "AppleActionOnDoubleClick", deserialize_with = "lenient")]
    pub action_on_double_click: DoubleClick,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum MinimizeEffect {
    #[default]
    Genie,
    Scale,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum StackView {
    #[default]
    Automatic,
    Fan,
    Grid,
    List,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum StackSort {
    #[default]
    Added,
    Name,
    Modified,
    Created,
    Kind,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Orientation {
    Left,
    #[default]
    Bottom,
    Right,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
pub enum DoubleClick {
    #[default]
    Fill,
    #[serde(alias = "Maximize")]
    Zoom,
    Minimize,
    None,
}

const ICON_SIZES: std::ops::RangeInclusive<f32> = 16.0..=128.0;

impl Default for Dock {
    fn default() -> Dock {
        Dock {
            persistent_apps: [
                "org.malaysia.Fushi",
                "org.malaysia.Apps",
                "malaysia-expansion",
                "foot",
            ]
            .map(str::to_owned)
            .into(),
            persistent_others: vec!["~/Downloads".to_owned()],
            stack_view: StackView::Automatic,
            stack_sort: StackSort::Added,
            minimize_effect: MinimizeEffect::Genie,
            tilesize: 48.0,
            magnification: false,
            largesize: 128.0,
            orientation: Orientation::Bottom,
            minimize_to_application: false,
            autohide: false,
            autohide_delay: 0.2,
            autohide_time_modifier: 0.5,
            launchanim: true,
            show_process_indicators: true,
            show_recents: true,
            recent_apps: Vec::new(),
            action_on_double_click: DoubleClick::Fill,
        }
    }
}

fn icon_size<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    let size = lenient::<D, Option<f32>>(deserializer)?.unwrap_or(48.0);
    Ok(size.clamp(*ICON_SIZES.start(), *ICON_SIZES.end()))
}

fn seconds<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    Ok(lenient::<D, Option<f32>>(deserializer)?.map_or(0.0, |seconds| seconds.clamp(0.0, 10.0)))
}

impl Dock {
    pub fn load() -> Dock {
        ctappearance::load_domain("dock")
    }

    pub fn magnified_size(&self) -> f32 {
        match self.magnification {
            true => self.largesize.max(self.tilesize),
            false => self.tilesize,
        }
    }

    pub fn store(key: &str, value: impl Into<toml::Value>) -> io::Result<()> {
        let path = config_dir().join("dock.domain");
        let mut table: toml::Table = match std::fs::read_to_string(&path) {
            Ok(text) => text.parse().map_err(io::Error::other)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => toml::Table::new(),
            Err(error) => return Err(error),
        };
        table.insert(key.to_owned(), value.into());
        replace_file(&path, table.to_string().as_bytes(), 0o644)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_macos_keys_are_read_and_others_keep_apple_defaults() {
        let dock: Dock = toml::from_str(
            "autohide = true\nmagnification = true\nlargesize = 128\ntilesize = 59\nlaunchanim = true\norientation = \"left\"\nmineffect = \"scale\"",
        )
        .unwrap();
        assert_eq!(
            dock,
            Dock {
                autohide: true,
                magnification: true,
                largesize: 128.0,
                tilesize: 59.0,
                orientation: Orientation::Left,
                minimize_effect: MinimizeEffect::Scale,
                ..Dock::default()
            }
        );
    }

    #[test]
    fn sizes_stay_between_16_and_128_and_a_bad_value_falls_back_alone() {
        let dock: Dock = toml::from_str(
            "tilesize = 4\nlargesize = 900\nautohide = \"yes\"\nshow-recents = false",
        )
        .unwrap();
        assert_eq!((dock.tilesize, dock.largesize), (16.0, 128.0));
        assert!(!dock.autohide);
        assert!(!dock.show_recents);
    }

    #[test]
    fn the_older_minimize_effect_key_still_reads() {
        let dock: Dock = toml::from_str("minimize-effect = \"scale\"").unwrap();
        assert_eq!(dock.minimize_effect, MinimizeEffect::Scale);
    }

    #[test]
    fn magnification_never_shrinks_an_icon() {
        let dock = Dock {
            magnification: true,
            tilesize: 100.0,
            largesize: 64.0,
            ..Dock::default()
        };
        assert_eq!(dock.magnified_size(), 100.0);
    }
}
