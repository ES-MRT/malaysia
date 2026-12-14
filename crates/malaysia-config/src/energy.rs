use ctappearance::lenient;
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Energy {
    #[serde(deserialize_with = "lenient")]
    pub low_power_mode: LowPowerMode,
    pub profile_before_low_power: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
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
        ctappearance::load_domain("energy")
    }
}
