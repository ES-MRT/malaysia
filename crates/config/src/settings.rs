use ctappearance::AppearanceConfig;
use ctappearance::preferences::Setting;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{
    Accessibility, ControlCenter, Displays, Dock, Energy, Expansion, Focuses, GameControllers,
    GameMode, Haibara, InternetAccounts, Keyboard, LockScreen, Logs, MenuBar, Mouse, Notifications,
    OtherDesktops, Printing, ScreenFrame, ScreenTime, Screenshot, SoftwareUpdate, Sound,
    StageManager, Tiling, Trackpad, Wallpaper, Widgets, Wifi,
};

pub struct Domain {
    pub name: &'static str,
    pub settings: &'static [Setting],
    defaults: fn() -> toml::Table,
    fits: fn(toml::Table) -> bool,
    read: fn(toml::Table) -> toml::Table,
}

pub const DOMAINS: [Domain; 31] = [
    Domain {
        read: crate::accessibility::read,
        ..domain::<Accessibility>("accessibility", Accessibility::SETTINGS)
    },
    domain::<AppearanceConfig>("appearance", AppearanceConfig::SETTINGS),
    domain::<ControlCenter>("control-center", ControlCenter::SETTINGS),
    domain::<Displays>("displays", Displays::SETTINGS),
    domain::<Dock>("dock", Dock::SETTINGS),
    domain::<Energy>("energy", Energy::SETTINGS),
    domain::<Expansion>(Expansion::DOMAIN, Expansion::SETTINGS),
    domain::<Focuses>("focus", Focuses::SETTINGS),
    domain::<GameControllers>("game-controllers", GameControllers::SETTINGS),
    domain::<GameMode>("game-mode", GameMode::SETTINGS),
    domain::<Haibara>("haibara", Haibara::SETTINGS),
    domain::<InternetAccounts>(InternetAccounts::DOMAIN, InternetAccounts::SETTINGS),
    domain::<Keyboard>("keyboard", Keyboard::SETTINGS),
    domain::<LockScreen>("lock-screen", LockScreen::SETTINGS),
    domain::<Logs>(Logs::DOMAIN, Logs::SETTINGS),
    domain::<MenuBar>("menubar", MenuBar::SETTINGS),
    domain::<Mouse>("mouse", Mouse::SETTINGS),
    domain::<Notifications>("notifications", Notifications::SETTINGS),
    domain::<OtherDesktops>(OtherDesktops::DOMAIN, OtherDesktops::SETTINGS),
    domain::<Printing>(Printing::DOMAIN, Printing::SETTINGS),
    domain::<ScreenFrame>(ScreenFrame::DOMAIN, ScreenFrame::SETTINGS),
    domain::<ScreenTime>("screen-time", ScreenTime::SETTINGS),
    domain::<Screenshot>(Screenshot::DOMAIN, Screenshot::SETTINGS),
    domain::<SoftwareUpdate>(SoftwareUpdate::DOMAIN, SoftwareUpdate::SETTINGS),
    domain::<Sound>("sound", Sound::SETTINGS),
    domain::<StageManager>(StageManager::DOMAIN, StageManager::SETTINGS),
    domain::<Tiling>(Tiling::DOMAIN, Tiling::SETTINGS),
    domain::<Trackpad>("trackpad", Trackpad::SETTINGS),
    domain::<Wallpaper>("wallpaper", Wallpaper::SETTINGS),
    domain::<Widgets>("widgets", Widgets::SETTINGS),
    domain::<Wifi>("wifi", Wifi::SETTINGS),
];

const fn domain<T: Default + Serialize + DeserializeOwned>(
    name: &'static str,
    settings: &'static [Setting],
) -> Domain {
    Domain {
        name,
        settings,
        defaults: defaults::<T>,
        fits: fits::<T>,
        read: read::<T>,
    }
}

fn defaults<T: Default + Serialize>() -> toml::Table {
    written(T::default())
}

pub(crate) fn read<T: Default + Serialize + DeserializeOwned>(stored: toml::Table) -> toml::Table {
    written(crate::tolerant::<T>(stored))
}

fn written(settings: impl Serialize) -> toml::Table {
    let mut written = toml::Table::try_from(settings).unwrap_or_default();
    for (_, value) in &mut written {
        shorten_widened_f32(value);
    }
    written
}

fn shorten_widened_f32(value: &mut toml::Value) {
    match value {
        toml::Value::Float(number) if f64::from(*number as f32) == *number => {
            *number = (*number as f32).to_string().parse().unwrap_or(*number)
        }
        toml::Value::Array(values) => values.iter_mut().for_each(shorten_widened_f32),
        toml::Value::Table(table) => table
            .iter_mut()
            .for_each(|(_, value)| shorten_widened_f32(value)),
        _ => {}
    }
}

fn fits<T: DeserializeOwned>(table: toml::Table) -> bool {
    toml::Value::Table(table).try_into::<T>().is_ok()
}

pub fn value_at<'a>(table: &'a toml::Table, key: &str) -> Option<&'a toml::Value> {
    match key.split_once('.') {
        Some((parent, rest)) => value_at(table.get(parent)?.as_table()?, rest),
        None => table.get(key),
    }
}

impl Domain {
    pub fn named(name: &str) -> Option<&'static Domain> {
        DOMAINS.iter().find(|domain| domain.name == name)
    }

    pub fn setting(&self, key: &str) -> Result<&'static Setting, String> {
        self.settings
            .iter()
            .find(|setting| setting.key == key)
            .ok_or_else(|| format!("{} has no key {key}", self.name))
    }

    pub fn defaults(&self) -> toml::Table {
        (self.defaults)()
    }

    pub fn read(&self, stored: toml::Table) -> toml::Table {
        (self.read)(stored)
    }

    pub fn current(
        &self,
        setting: &Setting,
        read: &toml::Table,
        stored: &toml::Table,
        defaults: &toml::Table,
    ) -> Option<toml::Value> {
        value_at(read, setting.key)
            .or_else(|| value_at(stored, setting.key).filter(|value| self.accepts(setting, value)))
            .or_else(|| value_at(defaults, setting.key))
            .cloned()
    }

    pub fn check(&self, key: &str, value: Option<&toml::Value>) -> Result<(), String> {
        let setting = self.setting(key)?;
        if !setting.writable {
            return Err(format!("{}.{key} cannot be set by a tool", self.name));
        }
        let Some(value) = value else {
            return Ok(());
        };
        match self.accepts(setting, value) {
            true => Ok(()),
            false => Err(format!(
                "{value} is not a valid value for {}.{key}",
                self.name
            )),
        }
    }

    fn accepts(&self, setting: &Setting, value: &toml::Value) -> bool {
        let mut candidate = self.defaults();
        crate::set(
            &mut candidate,
            &setting.key.split('.').collect::<Vec<_>>(),
            value.clone(),
        );
        setting.kind.accepts(value) && (self.fits)(candidate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ctappearance::preferences::ValueKind;

    #[test]
    fn every_described_key_is_a_key_of_its_domain_and_its_default_fits_its_own_kind() {
        for domain in &DOMAINS {
            let defaults = domain.defaults();
            for setting in domain.settings {
                if let Some(default) = value_at(&defaults, setting.key) {
                    assert!(
                        setting.kind.accepts(default),
                        "{}.{}",
                        domain.name,
                        setting.key
                    );
                }
                let ValueKind::Choice(choices) = setting.kind else {
                    continue;
                };
                for choice in choices {
                    let value = toml::Value::from(*choice);
                    let check = domain.check(setting.key, Some(&value));
                    assert!(
                        check.is_ok() || !setting.writable,
                        "{}.{}",
                        domain.name,
                        setting.key
                    );
                }
            }
            let described = |key: &String| {
                domain
                    .settings
                    .iter()
                    .any(|setting| setting.key.split('.').next() == Some(key))
            };
            assert!(defaults.keys().all(described), "{}", domain.name);
        }
    }

    #[test]
    fn the_current_value_is_the_one_the_desktop_reads_and_never_one_its_type_refuses() {
        let current = |domain: &str, stored: &str, key: &str| {
            let domain = Domain::named(domain).unwrap();
            let stored: toml::Table = stored.parse().unwrap();
            let read = domain.read(stored.clone());
            let setting = domain.setting(key).unwrap();
            domain.current(setting, &read, &stored, &domain.defaults())
        };
        let dock = "tilesize = 200\nautohide-delay = 0.3\nautohide = \"yes\"";
        assert_eq!(current("dock", dock, "tilesize"), Some(128.0.into()));
        assert_eq!(current("dock", dock, "autohide-delay"), Some(0.3.into()));
        assert_eq!(current("dock", dock, "autohide"), Some(false.into()));
        assert_eq!(current("dock", "", "autohide-delay"), Some(0.2.into()));
        let accent: toml::Table = "accent_color = [0.2, 0.4, 1.0]".parse().unwrap();
        assert_eq!(
            current("appearance", &accent.to_string(), "accent_color").as_ref(),
            accent.get("accent_color")
        );
        assert_eq!(current("wallpaper", "crop = [0, 0, 0, 0]", "crop"), None);
    }

    #[test]
    fn a_value_is_refused_outside_its_range_with_the_wrong_type_or_for_a_kept_key() {
        let dock = Domain::named("dock").unwrap();
        assert!(dock.check("tilesize", Some(&48.into())).is_ok());
        assert!(dock.check("tilesize", Some(&300.into())).is_err());
        assert!(dock.check("autohide", Some(&"yes".into())).is_err());
        assert!(
            dock.check("recent-apps", Some(&toml::Value::Array(Vec::new())))
                .is_err()
        );
        assert!(
            dock.check("persistent-apps", Some(&toml::Value::Array(vec![3.into()])))
                .is_err()
        );
        let displays = Domain::named("displays").unwrap();
        assert!(
            displays
                .check("night-shift.warmth", Some(&0.3.into()))
                .is_ok()
        );
        assert!(
            displays
                .check("night-shift.warmth", Some(&3.into()))
                .is_err()
        );
    }

    #[test]
    fn a_tool_saves_captures_to_a_named_place_and_never_to_a_path_of_its_choice() {
        let screenshot = Domain::named("screenshot").unwrap();
        let saved_to = |place: &str| screenshot.check("location", Some(&place.into()));
        assert!(saved_to("documents").is_ok());
        assert!(saved_to("/tmp").is_err());
    }
}
