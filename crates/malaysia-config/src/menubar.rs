use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct MenuBar {
    pub wifi: bool,
    pub bluetooth: bool,
    pub battery: bool,
    pub battery_percentage: bool,
    pub focus: Shown,
    pub display: Shown,
    pub sound: Shown,
    pub now_playing: Shown,
    pub timer: Shown,
    pub keyboard_brightness: bool,
    pub fast_user_switching: bool,
    pub fast_user_switching_shows: UserShown,
    pub vpn: bool,
    pub haibara: bool,
    pub clock_day_of_week: bool,
    pub clock_date: bool,
    pub clock_24_hour: bool,
    pub clock_am_pm: bool,
}

impl MenuBar {
    pub const SETTINGS: &[Setting] = &[
        Setting::new("wifi", ValueKind::Switch, "The menu bar shows Wi-Fi."),
        Setting::new(
            "bluetooth",
            ValueKind::Switch,
            "The menu bar shows Bluetooth.",
        ),
        Setting::new(
            "battery",
            ValueKind::Switch,
            "The menu bar shows the battery.",
        ),
        Setting::new(
            "battery-percentage",
            ValueKind::Switch,
            "The menu bar's battery shows its percentage.",
        ),
        Setting::new(
            "focus",
            ValueKind::Choice(&["when-active", "always", "never"]),
            "When the menu bar shows Focus (Do Not Disturb).",
        ),
        Setting::new(
            "display",
            ValueKind::Choice(&["when-active", "always", "never"]),
            "When the menu bar shows Display.",
        ),
        Setting::new(
            "sound",
            ValueKind::Choice(&["when-active", "always", "never"]),
            "When the menu bar shows Sound.",
        ),
        Setting::new(
            "now-playing",
            ValueKind::Choice(&["when-active", "always", "never"]),
            "When the menu bar shows Now Playing.",
        ),
        Setting::new(
            "timer",
            ValueKind::Choice(&["when-active", "always", "never"]),
            "When the menu bar shows the timer.",
        ),
        Setting::new(
            "keyboard-brightness",
            ValueKind::Switch,
            "The menu bar shows Keyboard Brightness.",
        ),
        Setting::new(
            "fast-user-switching",
            ValueKind::Switch,
            "The menu bar shows Fast User Switching.",
        ),
        Setting::new(
            "fast-user-switching-shows",
            ValueKind::Choice(&["full-name", "account-name", "icon"]),
            "What Fast User Switching shows in the menu bar.",
        ),
        Setting::new("vpn", ValueKind::Switch, "The menu bar shows VPN."),
        Setting::new(
            "haibara",
            ValueKind::Switch,
            "The menu bar shows Haibara, the desktop's search.",
        ),
        Setting::new(
            "clock-day-of-week",
            ValueKind::Switch,
            "The menu bar clock shows the day of the week.",
        ),
        Setting::new(
            "clock-date",
            ValueKind::Switch,
            "The menu bar clock shows the date.",
        ),
        Setting::new(
            "clock-24-hour",
            ValueKind::Switch,
            "The clock uses 24-hour time.",
        ),
        Setting::new(
            "clock-am-pm",
            ValueKind::Switch,
            "The 12-hour clock shows AM and PM.",
        ),
    ];
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Shown {
    #[default]
    WhenActive,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum UserShown {
    #[default]
    FullName,
    AccountName,
    Icon,
}

impl Default for MenuBar {
    fn default() -> MenuBar {
        MenuBar {
            wifi: false,
            bluetooth: false,
            battery: true,
            battery_percentage: false,
            focus: Shown::WhenActive,
            display: Shown::WhenActive,
            sound: Shown::WhenActive,
            now_playing: Shown::WhenActive,
            timer: Shown::WhenActive,
            keyboard_brightness: false,
            fast_user_switching: false,
            fast_user_switching_shows: UserShown::FullName,
            vpn: false,
            haibara: true,
            clock_day_of_week: true,
            clock_date: true,
            clock_24_hour: false,
            clock_am_pm: true,
        }
    }
}

impl Shown {
    pub fn key(self) -> &'static str {
        match self {
            Shown::WhenActive => "when-active",
            Shown::Always => "always",
            Shown::Never => "never",
        }
    }

    pub fn shows(self, active: bool) -> bool {
        match self {
            Shown::WhenActive => active,
            Shown::Always => true,
            Shown::Never => false,
        }
    }
}

impl UserShown {
    pub const ALL: [UserShown; 3] = [UserShown::FullName, UserShown::AccountName, UserShown::Icon];

    pub fn key(self) -> &'static str {
        match self {
            UserShown::FullName => "full-name",
            UserShown::AccountName => "account-name",
            UserShown::Icon => "icon",
        }
    }
}

impl MenuBar {
    pub fn load() -> MenuBar {
        crate::load("menubar")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_menu_bar_shows_battery_and_haibara_and_the_rest_only_when_active_like_macos() {
        let fresh: MenuBar = toml::from_str("").unwrap();
        assert_eq!(fresh, MenuBar::default());
        assert!(!fresh.wifi && fresh.battery && fresh.haibara && !fresh.bluetooth && !fresh.vpn);
        assert!(!fresh.sound.shows(false) && fresh.sound.shows(true));
        let chosen: MenuBar = crate::tolerant(
            "bluetooth = true\nsound = \"always\"\nfocus = \"loud\""
                .parse()
                .unwrap(),
        );
        assert!(chosen.bluetooth && chosen.sound.shows(false));
        assert_eq!(chosen.focus, Shown::WhenActive);
    }
}
