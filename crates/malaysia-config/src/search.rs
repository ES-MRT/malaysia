use std::path::PathBuf;

use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Search {
    pub excluded: Vec<PathBuf>,
    pub paused: bool,
}

impl Search {
    pub fn load() -> Search {
        ctappearance::load_domain("search")
    }
}
