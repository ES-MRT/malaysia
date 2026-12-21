use serde::Deserialize;

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Privacy {
    pub location_services: bool,
    pub agent_control: bool,
}

impl Privacy {
    pub fn load() -> Privacy {
        crate::load("privacy")
    }
}
