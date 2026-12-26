use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Wifi {
    pub ask_to_join_networks: AskToJoinNetworks,
}

impl Wifi {
    pub const SETTINGS: &[Setting] = &[Setting::new(
        "ask-to-join-networks",
        ValueKind::Choice(&["off", "notify", "ask"]),
        "With no known network nearby: join nothing, notify of networks, or ask to join one.",
    )];
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum AskToJoinNetworks {
    Off,
    #[default]
    Notify,
    Ask,
}

impl AskToJoinNetworks {
    pub const ALL: [AskToJoinNetworks; 3] = [
        AskToJoinNetworks::Off,
        AskToJoinNetworks::Notify,
        AskToJoinNetworks::Ask,
    ];

    pub fn key(self) -> &'static str {
        match self {
            AskToJoinNetworks::Off => "off",
            AskToJoinNetworks::Notify => "notify",
            AskToJoinNetworks::Ask => "ask",
        }
    }
}

impl Wifi {
    pub fn load() -> Wifi {
        crate::load("wifi")
    }
}
