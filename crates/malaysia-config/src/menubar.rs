use serde::Deserialize;

#[derive(Clone, Debug, Deserialize, PartialEq)]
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

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Shown {
    #[default]
    WhenActive,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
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
