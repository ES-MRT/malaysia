use std::path::PathBuf;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Haibara {
    pub excluded: Vec<PathBuf>,
    pub paused: bool,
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
    ];
}

impl Haibara {
    pub fn load() -> Haibara {
        crate::load("haibara")
    }
}
