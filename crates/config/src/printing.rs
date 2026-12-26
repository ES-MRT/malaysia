use std::collections::BTreeMap;
use std::io;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

const DOMAIN: &str = "printing";
const PRESETS: &str = "presets";

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Printing {
    pub last_printer: String,
    pub last_used: PrintSettings,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub presets: BTreeMap<String, PrintSettings>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct PrintSettings {
    pub copies: i32,
    pub color: bool,
    pub sides: String,
    pub paper: String,
    pub paper_type: String,
    pub tray: String,
    pub quality: i32,
    pub pages_per_sheet: i32,
    pub direction: String,
    pub border: String,
    pub reverse_orientation: bool,
    pub mirror: bool,
    pub collate: bool,
    pub sheets: String,
    pub reverse: bool,
    pub fit: bool,
    pub cover: String,
    pub bin: String,
    pub finishing: i32,
}

impl Default for PrintSettings {
    fn default() -> PrintSettings {
        PrintSettings {
            copies: 1,
            color: true,
            sides: String::new(),
            paper: String::new(),
            paper_type: String::new(),
            tray: String::new(),
            quality: 0,
            pages_per_sheet: 1,
            direction: String::new(),
            border: String::new(),
            reverse_orientation: false,
            mirror: false,
            collate: true,
            sheets: String::new(),
            reverse: false,
            fit: false,
            cover: String::new(),
            bin: String::new(),
            finishing: 0,
        }
    }
}

impl Printing {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "last-printer",
            ValueKind::Text,
            "The queue of the printer used last; the print dialog keeps it.",
        )
        .read_only(),
        Setting::new(
            "last-used",
            ValueKind::Table,
            "The settings of the last print, which the print dialog offers as Last Used Settings.",
        )
        .read_only(),
        Setting::new(
            PRESETS,
            ValueKind::Table,
            "The presets of the print dialog, by name: copies, colour, sides, paper and the rest of its settings.",
        )
        .read_only(),
    ];

    pub fn load() -> Printing {
        crate::load(DOMAIN)
    }

    pub fn store_last(printer: &str, settings: &PrintSettings) -> io::Result<()> {
        crate::store(DOMAIN, "last-printer", printer)?;
        crate::store(DOMAIN, "last-used", written(settings)?)
    }

    pub fn store_preset(name: &str, settings: &PrintSettings) -> io::Result<()> {
        crate::store_at(DOMAIN, &[PRESETS, name], written(settings)?)
    }

    pub fn delete_preset(name: &str) -> io::Result<()> {
        crate::edit(DOMAIN, |table| {
            if let Some(toml::Value::Table(presets)) = table.get_mut(PRESETS) {
                presets.remove(name);
            }
        })
    }
}

fn written(settings: &PrintSettings) -> io::Result<toml::Value> {
    toml::Value::try_from(settings).map_err(io::Error::other)
}
