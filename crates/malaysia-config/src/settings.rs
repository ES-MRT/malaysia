use ctappearance::AppearanceConfig;
use ctappearance::preferences::Setting;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{
    Accessibility, ControlCenter, Displays, Dock, Energy, Focuses, GameMode, Haibara, Keyboard,
    LockScreen, MenuBar, Mouse, Notifications, OtherDesktops, ScreenTime, Screenshot, Sound,
    Trackpad, Wallpaper, Widgets, Wifi,
};

pub struct Domain {
    pub name: &'static str,
    pub settings: &'static [Setting],
    defaults: fn() -> toml::Table,
    fits: fn(toml::Table) -> bool,
}

pub const DOMAINS: [Domain; 22] = [
    domain::<Accessibility>("accessibility", Accessibility::SETTINGS),
    domain::<AppearanceConfig>("appearance", AppearanceConfig::SETTINGS),
    domain::<ControlCenter>("control-center", ControlCenter::SETTINGS),
    domain::<Displays>("displays", Displays::SETTINGS),
    domain::<Dock>("dock", Dock::SETTINGS),
    domain::<Energy>("energy", Energy::SETTINGS),
    domain::<Focuses>("focus", Focuses::SETTINGS),
    domain::<GameMode>("game-mode", GameMode::SETTINGS),
    domain::<Haibara>("haibara", Haibara::SETTINGS),
    domain::<Keyboard>("keyboard", Keyboard::SETTINGS),
    domain::<LockScreen>("lock-screen", LockScreen::SETTINGS),
    domain::<MenuBar>("menubar", MenuBar::SETTINGS),
    domain::<Mouse>("mouse", Mouse::SETTINGS),
    domain::<Notifications>("notifications", Notifications::SETTINGS),
    domain::<OtherDesktops>(OtherDesktops::DOMAIN, OtherDesktops::SETTINGS),
    domain::<ScreenTime>("screen-time", ScreenTime::SETTINGS),
    domain::<Screenshot>(Screenshot::DOMAIN, Screenshot::SETTINGS),
    domain::<Sound>("sound", Sound::SETTINGS),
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
    }
}

fn defaults<T: Default + Serialize>() -> toml::Table {
    toml::Table::try_from(T::default()).unwrap_or_default()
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

    pub fn current(
        &self,
        setting: &Setting,
        stored: &toml::Table,
        defaults: &toml::Table,
    ) -> Option<toml::Value> {
        value_at(stored, setting.key)
            .filter(|value| setting.kind.accepts(value))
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
        let mut candidate = self.defaults();
        crate::set(
            &mut candidate,
            &key.split('.').collect::<Vec<_>>(),
            value.clone(),
        );
        match setting.kind.accepts(value) && (self.fits)(candidate) {
            true => Ok(()),
            false => Err(format!(
                "{value} is not a valid value for {}.{key}",
                self.name
            )),
        }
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
}
