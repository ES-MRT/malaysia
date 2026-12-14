use ctappearance::lenient;
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Wifi {
    #[serde(deserialize_with = "lenient")]
    pub ask_to_join_networks: AskToJoinNetworks,
    #[serde(deserialize_with = "lenient")]
    pub ask_to_join_hotspots: AskToJoinHotspots,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum AskToJoinNetworks {
    Off,
    #[default]
    Notify,
    Ask,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum AskToJoinHotspots {
    Never,
    #[default]
    Ask,
    Automatic,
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

impl AskToJoinHotspots {
    pub const ALL: [AskToJoinHotspots; 3] = [
        AskToJoinHotspots::Never,
        AskToJoinHotspots::Ask,
        AskToJoinHotspots::Automatic,
    ];

    pub fn key(self) -> &'static str {
        match self {
            AskToJoinHotspots::Never => "never",
            AskToJoinHotspots::Ask => "ask",
            AskToJoinHotspots::Automatic => "automatic",
        }
    }
}

impl Wifi {
    pub fn load() -> Wifi {
        ctappearance::load_domain("wifi")
    }
}
