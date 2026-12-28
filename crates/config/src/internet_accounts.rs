use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct InternetAccounts {
    pub space_notice: bool,
}

impl Default for InternetAccounts {
    fn default() -> InternetAccounts {
        InternetAccounts { space_notice: true }
    }
}

impl InternetAccounts {
    pub const DOMAIN: &str = "internet-accounts";

    pub const SETTINGS: &[Setting] = &[Setting::new(
        "space-notice",
        ValueKind::Switch,
        "A notification tells when an account with files has less than a tenth of its space free.",
    )];

    pub fn load() -> InternetAccounts {
        crate::load(InternetAccounts::DOMAIN)
    }
}
