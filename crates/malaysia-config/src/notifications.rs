use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use ctappearance::{config_dir, lenient, replace_file};
use serde::Deserialize;

const DOMAIN: &str = "notifications";

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default)]
pub struct Notifications {
    #[serde(deserialize_with = "lenient")]
    pub previews: Previews,
    pub apps: BTreeMap<String, AppNotifications>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct AppNotifications {
    pub name: String,
    pub icon: Option<PathBuf>,
    pub allow: bool,
    pub desktop: bool,
    pub center: bool,
    pub lock_screen: bool,
    #[serde(deserialize_with = "lenient")]
    pub style: AlertStyle,
    pub badge: bool,
    pub sound: bool,
    #[serde(deserialize_with = "lenient")]
    pub previews: Previews,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum AlertStyle {
    #[default]
    Temporary,
    Persistent,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Previews {
    #[default]
    Default,
    Always,
    WhenUnlocked,
    Never,
}

impl Default for AppNotifications {
    fn default() -> AppNotifications {
        AppNotifications {
            name: String::new(),
            icon: None,
            allow: true,
            desktop: true,
            center: true,
            lock_screen: true,
            style: AlertStyle::Temporary,
            badge: true,
            sound: true,
            previews: Previews::Default,
        }
    }
}

impl Default for Notifications {
    fn default() -> Notifications {
        Notifications {
            previews: Previews::WhenUnlocked,
            apps: BTreeMap::new(),
        }
    }
}

impl AlertStyle {
    pub const ALL: [AlertStyle; 2] = [AlertStyle::Temporary, AlertStyle::Persistent];

    pub fn key(self) -> &'static str {
        match self {
            AlertStyle::Temporary => "temporary",
            AlertStyle::Persistent => "persistent",
        }
    }
}

impl Previews {
    pub const ALL: [Previews; 4] = [
        Previews::Default,
        Previews::Always,
        Previews::WhenUnlocked,
        Previews::Never,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Previews::Default => "default",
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
    store(&["apps", app_id, key], value.into())
}

pub fn store_previews(previews: Previews) -> io::Result<()> {
    store(&["previews"], previews.key().into())
}

fn store(path_in_table: &[&str], value: toml::Value) -> io::Result<()> {
    let path = config_dir().join(format!("{DOMAIN}.domain"));
    let mut table: toml::Table = match std::fs::read_to_string(&path) {
        Ok(text) => text.parse().map_err(io::Error::other)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => toml::Table::new(),
        Err(error) => return Err(error),
    };
    set(&mut table, path_in_table, value);
    replace_file(&path, table.to_string().as_bytes(), 0o644)
}

fn set(table: &mut toml::Table, path: &[&str], value: toml::Value) {
    let Some((key, parents)) = path.split_last() else {
        return;
    };
    let mut table = table;
    for parent in parents {
        let entry = table
            .entry(*parent)
            .or_insert_with(|| toml::Table::new().into());
        if !entry.is_table() {
            *entry = toml::Table::new().into();
        }
        let Some(child) = entry.as_table_mut() else {
            return;
        };
        table = child;
    }
    table.insert((*key).to_owned(), value);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_never_seen_gets_macos_defaults_temporary_banners_with_everything_on() {
        let fresh: Notifications = toml::from_str("").unwrap();
        let app = fresh.app("org.lab.Mail");
        assert_eq!(app.style, AlertStyle::Temporary);
        assert!(app.allow && app.desktop && app.center && app.lock_screen);
        assert!(app.badge && app.sound);
        assert_eq!(app.previews, Previews::Default);
        assert_eq!(fresh.previews, Previews::WhenUnlocked);
    }

    #[test]
    fn a_stored_choice_reads_back_and_an_unknown_style_falls_back_to_temporary() {
        let mut table = toml::Table::new();
        set(
            &mut table,
            &["apps", "org.lab.Mail", "style"],
            "persistent".into(),
        );
        set(&mut table, &["apps", "org.lab.Mail", "sound"], false.into());
        set(&mut table, &["previews"], "never".into());
        set(
            &mut table,
            &["apps", "org.lab.Chat", "style"],
            "none".into(),
        );
        let read: Notifications = toml::from_str(&table.to_string()).unwrap();
        let mail = read.app("org.lab.Mail");
        assert_eq!(mail.style, AlertStyle::Persistent);
        assert!(!mail.sound && mail.badge);
        assert_eq!(read.app("org.lab.Chat").style, AlertStyle::Temporary);
        assert_eq!(read.previews, Previews::Never);
    }

    #[test]
    fn a_broken_apps_value_is_replaced_instead_of_refusing_the_choice() {
        let mut table: toml::Table = toml::from_str("apps = 3").unwrap();
        set(&mut table, &["apps", "org.lab.Mail", "allow"], false.into());
        let read: Notifications = toml::from_str(&table.to_string()).unwrap();
        assert!(!read.app("org.lab.Mail").allow);
    }
}
