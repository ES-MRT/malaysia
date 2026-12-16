use serde::Deserialize;

#[derive(Debug, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Accessibility {
    pub shake_to_locate: bool,
}

impl Default for Accessibility {
    fn default() -> Accessibility {
        Accessibility {
            shake_to_locate: true,
        }
    }
}

impl Accessibility {
    pub fn load() -> Accessibility {
        ctappearance::load_domain("accessibility")
    }
}
