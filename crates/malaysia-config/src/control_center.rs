use std::io;

use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default)]
pub struct ControlCenter {
    #[serde(deserialize_with = "valid_modules")]
    pub modules: Vec<Module>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Module {
    pub control: String,
    pub size: ModuleSize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell: Option<(usize, usize)>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ModuleSize {
    Small,
    Medium,
    Large,
    Wide,
}

impl ModuleSize {
    pub fn cells(self) -> (usize, usize) {
        match self {
            ModuleSize::Small => (1, 1),
            ModuleSize::Medium => (2, 1),
            ModuleSize::Large => (2, 2),
            ModuleSize::Wide => (4, 1),
        }
    }
}

const MACOS: [(&str, ModuleSize); 11] = [
    ("wifi", ModuleSize::Medium),
    ("now-playing", ModuleSize::Large),
    ("bluetooth", ModuleSize::Medium),
    ("airdrop", ModuleSize::Medium),
    ("stage-manager", ModuleSize::Small),
    ("screen-mirroring", ModuleSize::Small),
    ("dark-mode", ModuleSize::Small),
    ("dock-hiding", ModuleSize::Small),
    ("focus", ModuleSize::Medium),
    ("display", ModuleSize::Wide),
    ("sound", ModuleSize::Wide),
];

impl Default for ControlCenter {
    fn default() -> ControlCenter {
        ControlCenter {
            modules: MACOS
                .iter()
                .map(|(control, size)| Module {
                    control: (*control).to_owned(),
                    size: *size,
                    cell: None,
                })
                .collect(),
        }
    }
}

fn valid_modules<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Module>, D::Error> {
    let modules = Vec::<toml::Value>::deserialize(deserializer)?;
    Ok(modules
        .into_iter()
        .filter_map(|module| module.try_into().ok())
        .collect())
}

impl ControlCenter {
    pub fn load() -> ControlCenter {
        crate::load("control-center")
    }

    pub fn store(modules: &[Module]) -> io::Result<()> {
        let modules = toml::Value::try_from(modules).map_err(io::Error::other)?;
        crate::store("control-center", "modules", modules)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_control_center_has_macos_27_modules_and_a_stored_layout_reads_back() {
        let fresh: ControlCenter = toml::from_str("").unwrap();
        assert_eq!(fresh, ControlCenter::default());
        assert_eq!(fresh.modules[1].control, "now-playing");
        let stored = toml::Value::try_from(&fresh.modules[..2]).unwrap();
        let mut table = toml::Table::new();
        table.insert("modules".to_owned(), stored);
        let read: ControlCenter = toml::from_str(&table.to_string()).unwrap();
        assert_eq!(read.modules, fresh.modules[..2]);
    }
}
