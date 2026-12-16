use serde::Deserialize;

#[derive(Debug, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct LockScreen {
    pub display_sleep_seconds: u64,
    pub idle_timeout_seconds: u64,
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
        ctappearance::load_domain("lock-screen")
    }
}
