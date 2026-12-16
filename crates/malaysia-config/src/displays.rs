use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use ctappearance::replace_file;
use serde::{Deserialize, Serialize};

const VARIABLE: &str = "variable";

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Displays {
    #[serde(deserialize_with = "crate::valid_entries")]
    pub refresh: BTreeMap<String, RefreshRate>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub scale: BTreeMap<String, f64>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub layout: BTreeMap<String, Layout>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub mode: BTreeMap<String, (i32, i32)>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Layout {
    pub main: Option<String>,
    pub at: BTreeMap<String, (i32, i32)>,
    pub mirror: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(try_from = "toml::Value")]
pub enum RefreshRate {
    Variable,
    Millihertz(u32),
}

impl TryFrom<toml::Value> for RefreshRate {
    type Error = String;

    fn try_from(value: toml::Value) -> Result<RefreshRate, String> {
        match value {
            toml::Value::String(text) if text == VARIABLE => Ok(RefreshRate::Variable),
            toml::Value::Integer(rate) => u32::try_from(rate)
                .map(RefreshRate::Millihertz)
                .map_err(|error| error.to_string()),
            other => Err(format!("not a refresh rate: {other}")),
        }
    }
}

impl From<RefreshRate> for toml::Value {
    fn from(rate: RefreshRate) -> toml::Value {
        match rate {
            RefreshRate::Variable => VARIABLE.into(),
            RefreshRate::Millihertz(rate) => i64::from(rate).into(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Offer {
    pub rates: Vec<u32>,
    pub variable: bool,
    pub variable_minimum: Option<u32>,
    pub width: i32,
    pub height: i32,
    pub scales: Vec<f64>,
    pub automatic_scale: f64,
    pub sizes: Vec<(i32, i32)>,
    pub identity: String,
    pub at: (i32, i32),
    pub main: bool,
}

impl Displays {
    pub fn load() -> Displays {
        crate::load("displays")
    }

    pub fn layout_for(mut self, identities: &[String]) -> Layout {
        if let Some(exact) = self.layout.remove(&setup(identities)) {
            return exact;
        }
        let known = |layout: &Layout| {
            identities
                .iter()
                .filter(|identity| layout.at.contains_key(*identity))
                .count()
        };
        let Some(mut layout) = self
            .layout
            .into_values()
            .filter(|layout| known(layout) >= 2)
            .max_by_key(known)
        else {
            return Layout::default();
        };
        layout
            .at
            .retain(|identity, _| identities.contains(identity));
        layout
            .mirror
            .retain(|mirror, source| identities.contains(mirror) && identities.contains(source));
        layout.main = layout.main.filter(|main| layout.at.contains_key(main));
        layout
    }

    pub fn refresh_of(&self, identity: &str, connector: &str) -> Option<RefreshRate> {
        self.refresh
            .get(identity)
            .or(self.refresh.get(connector))
            .copied()
    }

    pub fn scale_of(&self, identity: &str, connector: &str) -> Option<f64> {
        self.scale
            .get(identity)
            .or(self.scale.get(connector))
            .copied()
    }

    pub fn mode_of(&self, identity: &str, connector: &str) -> Option<(i32, i32)> {
        self.mode
            .get(identity)
            .or(self.mode.get(connector))
            .copied()
    }

    pub fn store_mode(display: &str, (width, height): (i32, i32)) -> io::Result<()> {
        let size = vec![i64::from(width), i64::from(height)];
        crate::store_at("displays", &["mode", display], size.into())
    }

    pub fn store_refresh(display: &str, rate: RefreshRate) -> io::Result<()> {
        crate::store_at("displays", &["refresh", display], rate.into())
    }

    pub fn store_scale(display: &str, scale: f64) -> io::Result<()> {
        crate::store_at("displays", &["scale", display], scale.into())
    }

    pub fn store_layout(setup: &str, layout: &Layout) -> io::Result<()> {
        let places = layout
            .at
            .iter()
            .map(|(display, (x, y))| (display.clone(), vec![i64::from(*x), i64::from(*y)].into()))
            .collect::<toml::Table>();
        let mirrors = layout
            .mirror
            .iter()
            .map(|(mirror, source)| (mirror.clone(), source.as_str().into()))
            .collect::<toml::Table>();
        let main = layout
            .main
            .as_deref()
            .map(|main| ("main".to_owned(), main.into()));
        let layout = toml::Table::from_iter(main.into_iter().chain([
            ("at".to_owned(), places.into()),
            ("mirror".to_owned(), mirrors.into()),
        ]));
        crate::store_at("displays", &["layout", setup], layout.into())
    }
}

pub fn setup(identities: &[String]) -> String {
    let mut sorted = identities.to_vec();
    sorted.sort();
    sorted.join("+")
}

fn offers_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(|dir| PathBuf::from(dir).join("malaysia").join("displays.toml"))
}

pub fn offers() -> BTreeMap<String, Offer> {
    offers_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| toml::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn publish_offers(offers: &BTreeMap<String, Offer>) -> io::Result<()> {
    let path = offers_path().ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is not set"))?;
    let text = toml::to_string(offers).map_err(io::Error::other)?;
    replace_file(&path, text.as_bytes(), 0o644)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refresh_rate_is_stored_as_millihertz_or_variable_and_a_scale_as_a_number() {
        let text = "[refresh]\nDP-1 = \"variable\"\neDP-1 = 143973\n[scale]\neDP-1 = 1.25\n";
        let displays: Displays = toml::from_str(text).unwrap();
        assert_eq!(displays.refresh["DP-1"], RefreshRate::Variable);
        assert_eq!(displays.refresh["eDP-1"], RefreshRate::Millihertz(143973));
        assert_eq!(displays.scale["eDP-1"], 1.25);
        assert_eq!(
            toml::Value::from(RefreshRate::Millihertz(60000)),
            toml::Value::Integer(60000)
        );
    }

    #[test]
    fn a_new_set_of_displays_keeps_the_places_of_the_most_displays_it_already_knows() {
        let text = "[layout.\"A+B\"]\nmain = \"A\"\nat = { A = [0, 0], B = [1536, 0] }\n\
                    [layout.\"B+C+D\"]\nmain = \"D\"\nat = { B = [0, 0], C = [0, 900], D = [9, 9] }\n";
        let displays: Displays = toml::from_str(text).unwrap();
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        let reused = displays.clone().layout_for(&names(&["A", "B", "E"]));
        assert_eq!(reused.main.as_deref(), Some("A"));
        assert_eq!(reused.at.len(), 2);
        let partial = displays.clone().layout_for(&names(&["B", "C", "E"]));
        assert_eq!(partial.main, None);
        assert_eq!(partial.at["C"], (0, 900));
        assert!(!partial.at.contains_key("D"));
        assert_eq!(displays.layout_for(&names(&["A", "E"])), Layout::default());
    }
}
