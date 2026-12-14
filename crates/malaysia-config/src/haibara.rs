use std::path::PathBuf;

use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Haibara {
    pub excluded: Vec<PathBuf>,
    pub paused: bool,
}

impl Haibara {
    pub fn load() -> Haibara {
        ctappearance::load_domain("haibara")
    }
}
