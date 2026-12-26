use std::io;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct ControlCenter {
    #[serde(deserialize_with = "valid_modules")]
    pub modules: Vec<Module>,
    #[serde(deserialize_with = "valid_pages")]
    pub pages: Vec<Vec<Module>>,
}

impl ControlCenter {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "modules",
            ValueKind::List,
            "Controls on Control Center's first page, in order, each {control, size: small, medium, large or wide, cell: [column, row]}.",
        ),
        Setting::new(
            "pages",
            ValueKind::List,
            "Control Center's further pages, each a list of controls shaped as in modules.",
        ),
    ];
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Module {
    pub control: String,
    pub size: ModuleSize,
    #[serde(
        default,
        deserialize_with = "near_cell",
        skip_serializing_if = "Option::is_none"
    )]
    pub cell: Option<(usize, usize)>,
}

const FARTHEST_ROW: usize = 255;

fn near_cell<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<(usize, usize)>, D::Error> {
    let cell = Option::<(usize, usize)>::deserialize(deserializer)?;
    Ok(cell.filter(|&(_, row)| row <= FARTHEST_ROW))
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
            pages: Vec::new(),
        }
    }
}

fn valid_modules<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Module>, D::Error> {
    Ok(modules_of(Vec::<toml::Value>::deserialize(deserializer)?))
}

fn valid_pages<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Vec<Module>>, D::Error> {
    let pages = Vec::<Vec<toml::Value>>::deserialize(deserializer)?;
    Ok(pages.into_iter().map(modules_of).collect())
}

fn modules_of(modules: Vec<toml::Value>) -> Vec<Module> {
    modules
        .into_iter()
        .filter_map(|module| module.try_into().ok())
        .collect()
}

impl ControlCenter {
    pub fn load() -> ControlCenter {
        crate::load("control-center")
    }

    pub fn page(&self, page: usize) -> &[Module] {
        match page {
            0 => &self.modules,
            page => self.pages.get(page - 1).map_or(&[], Vec::as_slice),
        }
    }

    pub fn store_page(&mut self, page: usize, modules: Vec<Module>) -> io::Result<()> {
        let kept = match page {
            0 => Some(&mut self.modules),
            page => self.pages.get_mut(page - 1),
        };
        if let Some(kept) = kept {
            *kept = modules;
        }
        let (key, value) = match page {
            0 => ("modules", toml::Value::try_from(&self.modules)),
            _ => ("pages", toml::Value::try_from(&self.pages)),
        };
        crate::store("control-center", key, value.map_err(io::Error::other)?)
    }

    pub fn add_page(&mut self) -> io::Result<usize> {
        self.pages.retain(|page| !page.is_empty());
        self.pages.push(Vec::new());
        let pages = toml::Value::try_from(&self.pages).map_err(io::Error::other)?;
        crate::store("control-center", "pages", pages)?;
        Ok(self.pages.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_keeps_its_valid_modules_and_a_missing_page_reads_empty() {
        let read: ControlCenter = toml::from_str(
            r#"pages = [[{ control = "wifi", size = "medium" }, { control = "x" }], []]"#,
        )
        .unwrap();
        assert_eq!(read.page(1)[0].control, "wifi");
        assert_eq!(read.page(1).len(), 1);
        assert!(read.page(2).is_empty());
        assert!(read.page(3).is_empty());
        assert_eq!(read.page(0), ControlCenter::default().modules);
    }

    #[test]
    fn a_layout_with_a_broken_module_keeps_the_valid_ones_in_order() {
        let read: ControlCenter = toml::from_str(
            "[[modules]]\ncontrol = \"wifi\"\nsize = \"medium\"\n\n\
             [[modules]]\ncontrol = \"sound\"\nsize = \"huge\"\n\n\
             [[modules]]\ncell = \"x\"\n\n\
             [[modules]]\ncontrol = \"focus\"\nsize = \"medium\"\ncell = [2, 0]\n",
        )
        .unwrap();
        let kept: Vec<&str> = read
            .modules
            .iter()
            .map(|module| module.control.as_str())
            .collect();
        assert_eq!(kept, ["wifi", "focus"]);
        assert_eq!(read.modules[1].cell, Some((2, 0)));
    }

    #[test]
    fn a_cell_too_far_down_is_forgotten_and_its_control_stays() {
        let read: ControlCenter = toml::from_str(
            r#"modules = [{ control = "wifi", size = "small", cell = [0, 4000000000] }]"#,
        )
        .unwrap();
        assert_eq!(read.modules.len(), 1);
        assert_eq!(read.modules[0].cell, None);
    }
}
