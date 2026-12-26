use std::path::PathBuf;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum AppsLayout {
    #[default]
    Grid,
    List,
}

impl AppsLayout {
    pub const GRID: &str = "grid";
    pub const LIST: &str = "list";
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Haibara {
    pub excluded: Vec<PathBuf>,
    pub paused: bool,
    pub apps: bool,
    pub calculator: bool,
    pub files: bool,
    pub folders: bool,
    pub actions: bool,
    pub system_settings: bool,
    pub apps_view: AppsLayout,
}

impl Haibara {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "excluded",
            ValueKind::List,
            "Folders Haibara, the desktop's search, leaves out of its index, as paths.",
        ),
        Setting::new(
            "paused",
            ValueKind::Switch,
            "Haibara's indexing of files is paused.",
        ),
        Setting::new("apps", ValueKind::Switch, "Haibara finds apps."),
        Setting::new(
            "calculator",
            ValueKind::Switch,
            "Haibara answers arithmetic.",
        ),
        Setting::new("files", ValueKind::Switch, "Haibara finds files."),
        Setting::new("folders", ValueKind::Switch, "Haibara finds folders."),
        Setting::new(
            "actions",
            ValueKind::Switch,
            "Haibara finds actions, such as Dark Mode, Restart or the ones apps offer.",
        ),
        Setting::new(
            "system-settings",
            ValueKind::Switch,
            "Haibara finds the panes of System Settings.",
        ),
        Setting::new(
            "apps-view",
            ValueKind::Choice(&[AppsLayout::GRID, AppsLayout::LIST]),
            "How Haibara's Apps view shows the apps: grid or list.",
        ),
    ];
}

impl Haibara {
    pub fn load() -> Haibara {
        crate::load("haibara")
    }

    pub fn history_path() -> Option<PathBuf> {
        Some(ctappearance::data_dir().join("haibara-history"))
    }
}

impl Default for Haibara {
    fn default() -> Haibara {
        Haibara {
            excluded: Vec::new(),
            paused: false,
            apps: true,
            calculator: true,
            files: true,
            folders: true,
            actions: true,
            system_settings: true,
            apps_view: AppsLayout::default(),
        }
    }
}
