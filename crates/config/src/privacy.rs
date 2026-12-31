use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use serde::Deserialize;

const DOMAIN: &str = "privacy";

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Privacy {
    pub location_services: bool,
    pub agent_control: bool,
    pub agent_changes_without_asking: bool,
    pub input_control_apps: Vec<String>,
    #[serde(deserialize_with = "crate::tolerant_entries")]
    pub agent_apps: BTreeMap<String, AgentApp>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct AgentApp {
    pub name: String,
    pub icon: Option<PathBuf>,
    pub comment: Option<String>,
    pub allowed: bool,
}

impl Privacy {
    pub fn load() -> Privacy {
        crate::load(DOMAIN)
    }

    pub fn agent_app(&self, app_id: &str) -> AgentApp {
        self.agent_apps.get(app_id).cloned().unwrap_or_default()
    }
}

pub fn store_agent_app(app_id: &str, key: &str, value: impl Into<toml::Value>) -> io::Result<()> {
    crate::store_at(DOMAIN, &["agent-apps", app_id, key], value.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::set;

    #[test]
    fn an_app_stays_off_until_allowed_and_a_broken_entry_reads_as_off() {
        let mut table = toml::Table::new();
        set(
            &mut table,
            &["agent-apps", "org.lab.Mail", "allowed"],
            true.into(),
        );
        set(
            &mut table,
            &["agent-apps", "org.lab.Chat", "allowed"],
            "yes".into(),
        );
        let read: Privacy = toml::from_str(&table.to_string()).unwrap();
        assert!(read.agent_app("org.lab.Mail").allowed);
        assert!(!read.agent_app("org.lab.Chat").allowed);
        assert!(!read.agent_app("org.lab.Notes").allowed);
        assert!(!read.agent_changes_without_asking);
    }
}
