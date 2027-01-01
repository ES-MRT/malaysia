use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::OwnedValue;

const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

const SOURCES: ValueKind = ValueKind::Choice(&["never", "always", "on-battery", "on-adapter"]);

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Energy {
    pub low_power_mode: AppliesOn,
    pub high_power_mode: AppliesOn,
    pub profile_before_low_power: Option<String>,
    pub prevent_sleep_on_adapter: bool,
    pub dim_on_battery: bool,
    pub brightness_before_battery: Option<u32>,
    pub charging_to_full: bool,
}

impl Default for Energy {
    fn default() -> Energy {
        Energy {
            low_power_mode: AppliesOn::Never,
            high_power_mode: AppliesOn::Never,
            profile_before_low_power: None,
            prevent_sleep_on_adapter: true,
            dim_on_battery: true,
            brightness_before_battery: None,
            charging_to_full: false,
        }
    }
}

impl Energy {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "low-power-mode",
            SOURCES,
            "When Low Power Mode is on: never, always, only on battery, or only on the power adapter; it saves energy with the power-saver profile.",
        ),
        Setting::new(
            "high-power-mode",
            SOURCES,
            "When High Power is on, with the performance profile: never, always, only on battery, or only on the power adapter. Low Power Mode comes first.",
        ),
        Setting::new(
            "profile-before-low-power",
            ValueKind::Text,
            "The power profile the desktop goes back to when Low Power Mode or High Power ends; the desktop keeps it.",
        )
        .read_only(),
        Setting::new(
            "prevent-sleep-on-adapter",
            ValueKind::Switch,
            "Whether the computer stays awake on the power adapter once the display has turned off. On battery it sleeps a minute later.",
        ),
        Setting::new(
            "dim-on-battery",
            ValueKind::Switch,
            "Whether the built-in display is slightly dimmed on battery.",
        ),
        Setting::new(
            "brightness-before-battery",
            ValueKind::Integer(0, u32::MAX as i64),
            "The brightness the display goes back to on the power adapter; the desktop keeps it.",
        )
        .read_only(),
        Setting::new(
            "charging-to-full",
            ValueKind::Switch,
            "Whether the charge limit is off until the battery is full; the desktop keeps it.",
        )
        .read_only(),
    ];

    pub fn load() -> Energy {
        crate::load("energy")
    }

    pub fn mode(&self, on_battery: bool) -> EnergyMode {
        match (
            self.low_power_mode.covers(on_battery),
            self.high_power_mode.covers(on_battery),
        ) {
            (true, _) => EnergyMode::LowPower,
            (false, true) => EnergyMode::HighPower,
            (false, false) => EnergyMode::Automatic,
        }
    }

    pub fn with_mode(self, on_battery: bool, mode: EnergyMode) -> Energy {
        let modes = [true, false].map(|source| match source == on_battery {
            true => mode,
            false => self.mode(source),
        });
        let on = |wanted| AppliesOn::sources(modes.map(|mode| mode == wanted));
        Energy {
            low_power_mode: on(EnergyMode::LowPower),
            high_power_mode: on(EnergyMode::HighPower),
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EnergyMode {
    Automatic,
    LowPower,
    HighPower,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum AppliesOn {
    #[default]
    Never,
    Always,
    OnBattery,
    OnAdapter,
}

impl AppliesOn {
    pub const ALL: [AppliesOn; 4] = [
        AppliesOn::Never,
        AppliesOn::Always,
        AppliesOn::OnBattery,
        AppliesOn::OnAdapter,
    ];

    pub fn key(self) -> &'static str {
        match self {
            AppliesOn::Never => "never",
            AppliesOn::Always => "always",
            AppliesOn::OnBattery => "on-battery",
            AppliesOn::OnAdapter => "on-adapter",
        }
    }

    fn covers(self, on_battery: bool) -> bool {
        match self {
            AppliesOn::Never => false,
            AppliesOn::Always => true,
            AppliesOn::OnBattery => on_battery,
            AppliesOn::OnAdapter => !on_battery,
        }
    }

    fn sources([battery, adapter]: [bool; 2]) -> AppliesOn {
        match (battery, adapter) {
            (false, false) => AppliesOn::Never,
            (true, true) => AppliesOn::Always,
            (true, false) => AppliesOn::OnBattery,
            (false, true) => AppliesOn::OnAdapter,
        }
    }
}

pub fn power_changes(connection: &Connection) -> zbus::Result<MessageIterator> {
    let changes = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(UPOWER)?
        .path(UPOWER_PATH)?
        .interface(PROPERTIES)?
        .member("PropertiesChanged")?
        .build();
    MessageIterator::for_match_rule(changes, connection, None)
}

pub fn on_battery(connection: &Connection) -> zbus::Result<bool> {
    let on_battery: OwnedValue = connection
        .call_method(
            Some(UPOWER),
            UPOWER_PATH,
            Some(PROPERTIES),
            "Get",
            &(UPOWER, "OnBattery"),
        )?
        .body()
        .deserialize()?;
    Ok(bool::try_from(on_battery)?)
}

pub fn has_battery() -> bool {
    std::fs::read_dir("/sys/class/power_supply")
        .into_iter()
        .flatten()
        .flatten()
        .any(|supply| {
            let read = |file| std::fs::read_to_string(supply.path().join(file));
            read("type").is_ok_and(|kind| kind.trim() == "Battery")
                && read("scope").map_or(true, |scope| scope.trim() != "Device")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choosing_the_mode_of_one_source_keeps_the_other_and_low_power_comes_first() {
        let energy = Energy {
            low_power_mode: AppliesOn::Always,
            high_power_mode: AppliesOn::OnAdapter,
            ..Energy::default()
        };
        assert_eq!(energy.mode(false), EnergyMode::LowPower);
        let energy = energy.with_mode(false, EnergyMode::HighPower);
        assert_eq!(energy.mode(true), EnergyMode::LowPower);
        assert_eq!(energy.mode(false), EnergyMode::HighPower);
        assert_eq!(energy.low_power_mode, AppliesOn::OnBattery);
        let energy = energy.with_mode(true, EnergyMode::Automatic);
        assert_eq!(energy.low_power_mode, AppliesOn::Never);
        assert_eq!(energy.high_power_mode, AppliesOn::OnAdapter);
    }
}
