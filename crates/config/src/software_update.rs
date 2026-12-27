use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct SoftwareUpdate {
    pub check: bool,
    pub download: bool,
    pub flatpaks: bool,
    pub flake: String,
}

impl Default for SoftwareUpdate {
    fn default() -> SoftwareUpdate {
        SoftwareUpdate {
            check: true,
            download: false,
            flatpaks: false,
            flake: String::new(),
        }
    }
}

impl SoftwareUpdate {
    pub const DOMAIN: &str = "software-update";

    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "check",
            ValueKind::Switch,
            "Software Update looks for updates when it is opened.",
        ),
        Setting::new(
            "download",
            ValueKind::Switch,
            "Software Update downloads and builds an update it finds, without installing it.",
        ),
        Setting::new(
            "flatpaks",
            ValueKind::Switch,
            "The Flatpak apps are updated by themselves once a day, unless the network is metered.",
        ),
        Setting::new(
            "flake",
            ValueKind::Text,
            "The folder of the NixOS configuration when it is not /etc/nixos, as nixos-rebuild --flake takes it: /home/ana/nixos#laptop. Changed only by hand, because an administrator installs what it describes.",
        )
        .read_only(),
    ];

    pub fn load() -> SoftwareUpdate {
        crate::load(SoftwareUpdate::DOMAIN)
    }
}
