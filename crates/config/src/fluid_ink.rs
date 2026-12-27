use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize};

use crate::wallpaper::{SnowDetail, WallpaperAppearance, part, thumbnails_dir};

pub const FLUID_INK: &str = "fluid-ink";
pub const INK_LOOK: [&str; 3] = ["palette", "inks", "background"];
pub const INK_SPEEDS: [f32; 4] = [0.25, 0.5, 1.0, 2.0];
pub const MOST_INKS: usize = 6;
pub const CUSTOM_INK_THUMBNAILS: &str = "fluid-ink-custom-";

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum InkPalette {
    #[default]
    Lagoon,
    Ember,
    Orchard,
    Dusk,
    Custom,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum InkFlow {
    #[default]
    Continuous,
    Separate,
    Same,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum InkCrossing {
    #[default]
    Blend,
    Carry,
    Cut,
}

#[derive(Debug, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum InkEvent {
    Drop,
    Clear,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct FluidInk {
    pub shown: bool,
    pub appearance: WallpaperAppearance,
    pub palette: InkPalette,
    #[serde(deserialize_with = "inks")]
    pub inks: Vec<[u8; 3]>,
    pub background: Option<[u8; 3]>,
    pub same_colors: bool,
    pub displays: BTreeMap<String, toml::Table>,
    #[serde(deserialize_with = "speed")]
    pub speed: f32,
    #[serde(deserialize_with = "part")]
    pub swirl: f32,
    #[serde(deserialize_with = "part")]
    pub amount: f32,
    #[serde(deserialize_with = "part")]
    pub lasting: f32,
    pub follows_pointer: bool,
    pub detail: SnowDetail,
    pub flow: InkFlow,
    pub crossing: InkCrossing,
    #[serde(deserialize_with = "part")]
    pub blend_width: f32,
    pub behind_gap: bool,
    #[serde(deserialize_with = "part")]
    pub gap: f32,
    pub now: Option<InkEvent>,
}

impl Default for FluidInk {
    fn default() -> FluidInk {
        FluidInk {
            shown: false,
            appearance: WallpaperAppearance::default(),
            palette: InkPalette::default(),
            inks: Vec::new(),
            background: None,
            same_colors: true,
            displays: BTreeMap::new(),
            speed: 1.0,
            swirl: 0.5,
            amount: 0.5,
            lasting: 0.5,
            follows_pointer: false,
            detail: SnowDetail::default(),
            flow: InkFlow::default(),
            crossing: InkCrossing::default(),
            blend_width: 0.5,
            behind_gap: false,
            gap: 0.3,
            now: None,
        }
    }
}

impl FluidInk {
    pub fn dark(&self, scheme_dark: bool) -> bool {
        match (self.palette, self.background, self.appearance) {
            (InkPalette::Custom, Some([red, green, blue]), _) => {
                2126 * u32::from(red) + 7152 * u32::from(green) + 722 * u32::from(blue) < 5000 * 255
            }
            (_, _, WallpaperAppearance::Automatic) => scheme_dark,
            (_, _, appearance) => appearance == WallpaperAppearance::Dark,
        }
    }

    pub fn on(&self, display: &str) -> FluidInk {
        let own = self.displays.get(display).filter(|_| !self.same_colors);
        let Some((own, mut shown)) = own.zip(toml::Table::try_from(self).ok()) else {
            return self.clone();
        };
        let own = own.iter().filter(|(key, _)| INK_LOOK.contains(&&***key));
        shown.extend(own.map(|(key, value)| (key.clone(), value.clone())));
        crate::tolerant(shown)
    }
}

pub fn fluid_ink_thumbnail(ink: &FluidInk, dark: bool) -> Option<PathBuf> {
    let look = if dark { "-dark" } else { "" };
    let colors = |colors: &[[u8; 3]]| -> String {
        colors
            .as_flattened()
            .iter()
            .map(|part| format!("{part:02x}"))
            .collect()
    };
    let name = match ink.palette {
        InkPalette::Custom => format!(
            "{CUSTOM_INK_THUMBNAILS}{}-{}",
            colors(ink.background.as_slice()),
            colors(&ink.inks)
        ),
        palette => format!("fluid-ink-{}", palette as u8),
    };
    Some(thumbnails_dir()?.join(format!("{name}{look}.png")))
}

fn inks<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<[u8; 3]>, D::Error> {
    let mut inks = Vec::<[u8; 3]>::deserialize(deserializer)?;
    inks.truncate(MOST_INKS);
    Ok(inks)
}

fn speed<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, INK_SPEEDS[0]..=INK_SPEEDS[3])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_has_its_own_colors_only_while_they_are_not_the_same_everywhere() {
        let own = toml::toml! {
            palette = "ember"
            swirl = 1.0
        };
        let mut ink = FluidInk {
            palette: InkPalette::Dusk,
            displays: BTreeMap::from([("LG".into(), own)]),
            ..FluidInk::default()
        };
        assert_eq!(ink.on("LG").palette, InkPalette::Dusk);
        ink.same_colors = false;
        assert_eq!(ink.on("LG").palette, InkPalette::Ember);
        assert_eq!(ink.on("LG").swirl, 0.5);
        assert_eq!(ink.on("Dell").palette, InkPalette::Dusk);
    }

    #[test]
    fn a_chosen_appearance_holds_in_light_and_in_dark_but_a_custom_background_decides_first() {
        let mut ink = FluidInk {
            appearance: WallpaperAppearance::Light,
            ..FluidInk::default()
        };
        assert!(!ink.dark(true));
        ink.appearance = WallpaperAppearance::Dark;
        assert!(ink.dark(false));
        (ink.palette, ink.background) = (InkPalette::Custom, Some([250, 250, 250]));
        assert!(!ink.dark(true));
    }
}
