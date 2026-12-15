use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use ctappearance::{config_dir, lenient, replace_file};
use serde::Deserialize;

const DOMAIN: &str = "notifications";

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Notifications {
    pub apps: BTreeMap<String, AppNotifications>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct AppNotifications {
    pub name: String,
    pub icon: Option<PathBuf>,
    pub allow: bool,
    #[serde(deserialize_with = "lenient")]
    pub style: AlertStyle,
    pub lock_screen: bool,
    pub center: bool,
    pub badge: bool,
    pub sound: bool,
    #[serde(deserialize_with = "lenient")]
    pub previews: Previews,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum AlertStyle {
    None,
    #[default]
    Temporary,
    Persistent,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Previews {
    Always,
    #[default]
    WhenUnlocked,
    Never,
}

impl Default for AppNotifications {
    fn default() -> AppNotifications {
        AppNotifications {
            name: String::new(),
            icon: None,
            allow: true,
            style: AlertStyle::Temporary,
            lock_screen: true,
            center: true,
            badge: true,
            sound: true,
            previews: Previews::WhenUnlocked,
        }
    }
}

impl AlertStyle {
    pub const ALL: [AlertStyle; 3] = [
        AlertStyle::None,
        AlertStyle::Temporary,
        AlertStyle::Persistent,
    ];

    pub fn key(self) -> &'static str {
        match self {
            AlertStyle::None => "none",
            AlertStyle::Temporary => "temporary",
            AlertStyle::Persistent => "persistent",
        }
    }
}

impl Previews {
    pub const ALL: [Previews; 3] = [Previews::Always, Previews::WhenUnlocked, Previews::Never];

    pub fn key(self) -> &'static str {
        match self {
            Previews::Always => "always",
            Previews::WhenUnlocked => "when-unlocked",
            Previews::Never => "never",
        }
    }
}

impl Notifications {
    pub fn load() -> Notifications {
        ctappearance::load_domain(DOMAIN)
    }

    pub fn app(&self, app_id: &str) -> AppNotifications {
        self.apps.get(app_id).cloned().unwrap_or_default()
    }
}

pub fn store_app(app_id: &str, key: &str, value: impl Into<toml::Value>) -> io::Result<()> {
    let path = config_dir().join(format!("{DOMAIN}.domain"));
    let mut table: toml::Table = match std::fs::read_to_string(&path) {
        Ok(text) => text.parse().map_err(io::Error::other)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => toml::Table::new(),
        Err(error) => return Err(error),
    };
    set_app(&mut table, app_id, key, value.into());
    replace_file(&path, table.to_string().as_bytes(), 0o644)
}

fn set_app(table: &mut toml::Table, app_id: &str, key: &str, value: toml::Value) {
    let apps = table
        .entry("apps")
        .or_insert_with(|| toml::Table::new().into());
    if !apps.is_table() {
        *apps = toml::Table::new().into();
    }
    let Some(apps) = apps.as_table_mut() else {
        return;
    };
    let app = apps
        .entry(app_id)
        .or_insert_with(|| toml::Table::new().into());
    if !app.is_table() {
        *app = toml::Table::new().into();
    }
    if let Some(app) = app.as_table_mut() {
        app.insert(key.to_owned(), value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_never_seen_gets_macos_defaults_temporary_banners_with_everything_on() {
        let fresh: Notifications = toml::from_str("").unwrap();
        let app = fresh.app("org.lab.Mail");
        assert_eq!(app.style, AlertStyle::Temporary);
        assert!(app.allow && app.center && app.badge && app.sound && app.lock_screen);
        assert_eq!(app.previews, Previews::WhenUnlocked);
    }

    #[test]
    fn a_stored_choice_reads_back_and_an_unknown_style_falls_back_to_temporary() {
        let mut table = toml::Table::new();
        set_app(&mut table, "org.lab.Mail", "style", "persistent".into());
        set_app(&mut table, "org.lab.Mail", "sound", false.into());
        set_app(&mut table, "org.lab.Chat", "style", "loud".into());
        let read: Notifications = toml::from_str(&table.to_string()).unwrap();
        let mail = read.app("org.lab.Mail");
        assert_eq!(mail.style, AlertStyle::Persistent);
        assert!(!mail.sound && mail.badge);
        assert_eq!(read.app("org.lab.Chat").style, AlertStyle::Temporary);
    }

    #[test]
    fn a_broken_apps_value_is_replaced_instead_of_refusing_the_choice() {
        let mut table: toml::Table = toml::from_str("apps = 3").unwrap();
        set_app(&mut table, "org.lab.Mail", "allow", false.into());
        let read: Notifications = toml::from_str(&table.to_string()).unwrap();
        assert!(!read.app("org.lab.Mail").allow);
    }
}
