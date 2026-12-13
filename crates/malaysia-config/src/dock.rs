use serde::Deserialize;

#[derive(Debug, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Dock {
    pub persistent_apps: Vec<String>,
    pub minimize_effect: MinimizeEffect,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum MinimizeEffect {
    #[default]
    Genie,
    Scale,
}

impl Default for Dock {
    fn default() -> Dock {
        Dock {
            persistent_apps: ["org.malaysia.Fushi", "malaysia-expansion", "foot"]
                .map(str::to_owned)
                .into(),
            minimize_effect: MinimizeEffect::Genie,
        }
    }
}

impl Dock {
    pub fn load() -> Dock {
        ctappearance::load_domain("dock")
    }
}
