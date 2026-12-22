use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct LockScreen {
    pub display_sleep_seconds: u64,
    pub idle_timeout_seconds: u64,
}

impl LockScreen {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "display-sleep-seconds",
            ValueKind::Integer(0, i64::MAX),
            "Seconds without input before the displays turn off; 0 never.",
        ),
        Setting::new(
            "idle-timeout-seconds",
            ValueKind::Integer(0, i64::MAX),
            "Seconds without input before the screen locks; 0 never. Only the person at the computer changes it, in Settings.",
        ).read_only(),
    ];
}

impl Default for LockScreen {
    fn default() -> LockScreen {
        LockScreen {
            display_sleep_seconds: 600,
            idle_timeout_seconds: 600,
        }
    }
}

impl LockScreen {
    pub fn load() -> LockScreen {
        crate::load("lock-screen")
    }
}
