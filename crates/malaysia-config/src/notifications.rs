use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Deserializer, Serialize};

const DOMAIN: &str = "notifications";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Notifications {
    pub previews: Previews,
    #[serde(rename = "lock-screen")]
    pub lock_screen: bool,
    #[serde(deserialize_with = "tolerant_apps")]
    pub apps: BTreeMap<String, AppNotifications>,
}

impl Notifications {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "previews",
            ValueKind::Choice(&["always", "when-unlocked", "never"]),
            "When notifications show their text: always, only while the screen is unlocked, or never.",
        ),
        Setting::new(
            "lock-screen",
            ValueKind::Switch,
            "Notifications show while the screen is locked.",
        ),
        Setting::new(
            "apps",
            ValueKind::Table,
            "Notification settings per app, by app id: allow, desktop, center, lock-screen, style (temporary or persistent), urgent, badge, sound, previews (default, always, when-unlocked or never) and grouping (automatic or off).",
        ),
    ];
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct AppNotifications {
    pub name: String,
    pub icon: Option<PathBuf>,
    pub allow: bool,
    pub desktop: bool,
    pub center: bool,
    pub lock_screen: bool,
    pub style: AlertStyle,
    pub urgent: bool,
    pub badge: bool,
    pub sound: bool,
    pub previews: Previews,
    pub grouping: Grouping,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Grouping {
    #[default]
    Automatic,
    Off,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum AlertStyle {
    #[default]
    Temporary,
    Persistent,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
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
            urgent: true,
            badge: true,
            sound: true,
            previews: Previews::Default,
            grouping: Grouping::Automatic,
        }
    }
}

impl Default for Notifications {
    fn default() -> Notifications {
        Notifications {
            previews: Previews::WhenUnlocked,
            lock_screen: true,
            apps: BTreeMap::new(),
        }
    }
}

impl Grouping {
    pub const ALL: [Grouping; 2] = [Grouping::Automatic, Grouping::Off];

    pub fn key(self) -> &'static str {
        match self {
            Grouping::Automatic => "automatic",
            Grouping::Off => "off",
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
        crate::load(DOMAIN)
    }

    pub fn app(&self, app_id: &str) -> AppNotifications {
        self.apps.get(app_id).cloned().unwrap_or_default()
    }

    pub fn previews_of(&self, app_id: &str) -> Previews {
        match self.app(app_id).previews {
            Previews::Default => self.previews,
            chosen => chosen,
        }
    }
}

pub fn store_app(app_id: &str, key: &str, value: impl Into<toml::Value>) -> io::Result<()> {
    store(&["apps", app_id, key], value.into())
}

pub fn store_previews(previews: Previews) -> io::Result<()> {
    store(&["previews"], previews.key().into())
}

fn store(path_in_table: &[&str], value: toml::Value) -> io::Result<()> {
    crate::store_at(DOMAIN, path_in_table, value)
}

fn tolerant_apps<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, AppNotifications>, D::Error> {
    let apps = BTreeMap::<String, toml::Value>::deserialize(deserializer)?;
    Ok(apps
        .into_iter()
        .filter_map(|(id, app)| match app {
            toml::Value::Table(app) => Some((id, crate::tolerant(app))),
            _ => None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::set;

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

    #[test]
    fn a_bad_app_setting_falls_back_alone_and_other_apps_keep_theirs() {
        let read: Notifications = crate::tolerant(
            "previews = 7\n[apps.foot]\nallow = \"no\"\nbadge = false\n[apps.mpv]\nallow = false"
                .parse()
                .unwrap(),
        );
        assert_eq!(read.previews, Previews::WhenUnlocked);
        assert!(read.app("foot").allow && !read.app("foot").badge);
        assert!(!read.app("mpv").allow);
    }
}
