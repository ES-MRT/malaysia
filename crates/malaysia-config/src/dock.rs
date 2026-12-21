use std::io;

use serde::{Deserialize, Deserializer};

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Dock {
    pub persistent_apps: Vec<String>,
    pub persistent_others: Vec<String>,
    pub stack_view: StackView,
    pub stack_display_as: StackDisplay,
    pub stack_sort: StackSort,
    #[serde(rename = "mineffect")]
    pub minimize_effect: MinimizeEffect,
    #[serde(deserialize_with = "icon_size")]
    pub tilesize: f32,
    pub magnification: bool,
    #[serde(deserialize_with = "icon_size")]
    pub largesize: f32,
    pub orientation: Orientation,
    pub minimize_to_application: bool,
    pub autohide: bool,
    #[serde(deserialize_with = "seconds")]
    pub autohide_delay: f32,
    #[serde(deserialize_with = "seconds")]
    pub autohide_time_modifier: f32,
    pub launchanim: bool,
    pub show_process_indicators: bool,
    pub show_recents: bool,
    pub recent_apps: Vec<String>,
    pub switch_on_activate: bool,
    pub mru_spaces: bool,
    pub top_window_drag: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum MinimizeEffect {
    #[default]
    Genie,
    Scale,
    Suck,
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
pub enum StackDisplay {
    #[default]
    Stack,
    Folder,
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

pub const DOCK_ICON_SIZES: std::ops::RangeInclusive<f32> = 16.0..=128.0;
const EXPANSION_ID: &str = "org.malaysia.Expansion";
const OLD_EXPANSION_ID: &str = "malaysia-expansion";

fn rename_expansion(table: &mut toml::Table) {
    if let Some(toml::Value::Array(apps)) = table.get_mut("persistent-apps") {
        apps.iter_mut()
            .filter(|app| app.as_str() == Some(OLD_EXPANSION_ID))
            .for_each(|app| *app = EXPANSION_ID.into());
    }
}

impl Default for Dock {
    fn default() -> Dock {
        Dock {
            persistent_apps: [
                "org.malaysia.Fushi",
                "org.malaysia.Apps",
                EXPANSION_ID,
                "foot",
            ]
            .map(str::to_owned)
            .into(),
            persistent_others: vec!["~/Downloads".to_owned()],
            stack_view: StackView::Automatic,
            stack_display_as: StackDisplay::Stack,
            stack_sort: StackSort::Added,
            minimize_effect: MinimizeEffect::Genie,
            tilesize: 64.0,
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
            switch_on_activate: true,
            mru_spaces: true,
            top_window_drag: true,
        }
    }
}

fn icon_size<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    Ok(f32::deserialize(deserializer)?.clamp(*DOCK_ICON_SIZES.start(), *DOCK_ICON_SIZES.end()))
}

fn seconds<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    Ok(f32::deserialize(deserializer)?.clamp(0.0, 10.0))
}

impl Dock {
    pub fn load() -> Dock {
        crate::load("dock")
    }

    pub fn magnified_size(&self) -> f32 {
        match self.magnification {
            true => self.largesize.max(self.tilesize),
            false => self.tilesize,
        }
    }

    pub fn store(key: &str, value: impl Into<toml::Value>) -> io::Result<()> {
        crate::store("dock", key, value)
    }

    pub fn migrate() -> io::Result<()> {
        crate::edit("dock", rename_expansion)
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
        let dock: Dock = crate::tolerant(
            "tilesize = 4\nlargesize = 900\nautohide = \"yes\"\nshow-recents = false"
                .parse()
                .unwrap(),
        );
        assert_eq!((dock.tilesize, dock.largesize), (16.0, 128.0));
        assert!(!dock.autohide);
        assert!(!dock.show_recents);
    }

    #[test]
    fn a_bad_value_falls_back_to_the_default_of_its_key() {
        let dock: Dock = crate::tolerant(
            "persistent-apps = \"foot\"\nlargesize = \"big\"\nlaunchanim = 3\nmineffect = \"scale\""
                .parse()
                .unwrap(),
        );
        assert_eq!(
            dock,
            Dock {
                minimize_effect: MinimizeEffect::Scale,
                ..Dock::default()
            }
        );
    }

    #[test]
    fn the_old_expansion_id_becomes_its_desktop_id_and_nothing_else_changes() {
        let mut table: toml::Table = "autohide = true\npersistent-apps = [\"foot\", \"malaysia-expansion\", \"org.malaysia.Fushi\"]\n[extra]\nkept = 1"
            .parse()
            .unwrap();
        let mut expected = table.clone();
        expected["persistent-apps"] =
            toml::Value::try_from(["foot", "org.malaysia.Expansion", "org.malaysia.Fushi"])
                .unwrap();
        rename_expansion(&mut table);
        assert_eq!(table, expected);
        rename_expansion(&mut table);
        assert_eq!(table, expected);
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
