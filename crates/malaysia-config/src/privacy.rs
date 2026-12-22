use serde::Deserialize;

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Privacy {
    pub location_services: bool,
    pub agent_control: bool,
    pub input_control_apps: Vec<String>,
}

impl Privacy {
    pub fn load() -> Privacy {
        crate::load("privacy")
    }
}
