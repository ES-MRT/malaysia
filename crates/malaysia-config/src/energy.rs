use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Energy {
    pub low_power_mode: LowPowerMode,
    pub profile_before_low_power: Option<String>,
}

impl Energy {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "low-power-mode",
            ValueKind::Choice(&["never", "always", "on-battery", "on-adapter"]),
            "When Low Power Mode is on: never, always, only on battery, or only on the power adapter; it saves energy with the power-saver profile.",
        ),
        Setting::new(
            "profile-before-low-power",
            ValueKind::Text,
            "The power profile Low Power Mode goes back to when it ends; the desktop keeps it.",
        )
        .read_only(),
    ];
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum LowPowerMode {
    #[default]
    Never,
    Always,
    OnBattery,
    OnAdapter,
}

impl LowPowerMode {
    pub const ALL: [LowPowerMode; 4] = [
        LowPowerMode::Never,
        LowPowerMode::Always,
        LowPowerMode::OnBattery,
        LowPowerMode::OnAdapter,
    ];

    pub fn key(self) -> &'static str {
        match self {
            LowPowerMode::Never => "never",
            LowPowerMode::Always => "always",
            LowPowerMode::OnBattery => "on-battery",
            LowPowerMode::OnAdapter => "on-adapter",
        }
    }

    pub fn applies(self, on_battery: bool) -> bool {
        match self {
            LowPowerMode::Never => false,
            LowPowerMode::Always => true,
            LowPowerMode::OnBattery => on_battery,
            LowPowerMode::OnAdapter => !on_battery,
        }
    }
}

impl Energy {
    pub fn load() -> Energy {
        crate::load("energy")
    }
}
