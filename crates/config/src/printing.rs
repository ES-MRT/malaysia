use std::collections::BTreeMap;
use std::io;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

const PRESETS: &str = "presets";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Printing {
    pub last_printer: String,
    pub last_used: PrintSettings,
    #[serde(deserialize_with = "crate::tolerant_entries")]
    pub presets: BTreeMap<String, PrintSettings>,
    pub show_sidebar: bool,
    pub show_printer_icons: bool,
    pub show_everyones_jobs: bool,
    pub show_completed_jobs: bool,
    pub job_rows: JobRows,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum JobRows {
    #[default]
    Large,
    Compact,
}

impl Default for Printing {
    fn default() -> Printing {
        Printing {
            last_printer: String::new(),
            last_used: PrintSettings::default(),
            presets: BTreeMap::new(),
            show_sidebar: false,
            show_printer_icons: true,
            show_everyones_jobs: false,
            show_completed_jobs: false,
            job_rows: JobRows::default(),
        }
    }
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
    pub const DOMAIN: &str = "printing";
    pub const SHOW_SIDEBAR: &str = "show-sidebar";
    pub const SHOW_PRINTER_ICONS: &str = "show-printer-icons";
    pub const SHOW_EVERYONES_JOBS: &str = "show-everyones-jobs";
    pub const SHOW_COMPLETED_JOBS: &str = "show-completed-jobs";
    pub const JOB_ROWS: &str = "job-rows";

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
        Setting::new(
            Self::SHOW_SIDEBAR,
            ValueKind::Switch,
            "Print Center shows its sidebar, with all the jobs, the completed ones and the printers.",
        ),
        Setting::new(
            Self::SHOW_PRINTER_ICONS,
            ValueKind::Switch,
            "The printers in the sidebar of Print Center have an icon.",
        ),
        Setting::new(
            Self::SHOW_EVERYONES_JOBS,
            ValueKind::Switch,
            "Print Center lists the jobs of every user, not only yours.",
        ),
        Setting::new(
            Self::SHOW_COMPLETED_JOBS,
            ValueKind::Switch,
            "The sidebar of Print Center has the completed jobs.",
        ),
        Setting::new(
            Self::JOB_ROWS,
            ValueKind::Choice(&["large", "compact"]),
            "The rows of Print Center: large, with who sent the job and its size, or compact, on one line.",
        ),
    ];

    pub fn load() -> Printing {
        crate::load(Self::DOMAIN)
    }

    pub fn store_last(printer: &str, settings: &PrintSettings) -> io::Result<()> {
        crate::store(Self::DOMAIN, "last-printer", printer)?;
        crate::store(Self::DOMAIN, "last-used", written(settings)?)
    }

    pub fn store_preset(name: &str, settings: &PrintSettings) -> io::Result<()> {
        crate::store_at(Self::DOMAIN, &[PRESETS, name], written(settings)?)
    }

    pub fn delete_preset(name: &str) -> io::Result<()> {
        crate::edit(Self::DOMAIN, |table| {
            if let Some(toml::Value::Table(presets)) = table.get_mut(PRESETS) {
                presets.remove(name);
            }
        })
    }
}

fn written(settings: &PrintSettings) -> io::Result<toml::Value> {
    toml::Value::try_from(settings).map_err(io::Error::other)
}
