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
    pub graphics: bool,
    pub graphics_card: String,
    pub wallpaper: bool,
    pub tiling: bool,
    pub stage_manager: bool,
    pub haibara: bool,
    pub clock_day_of_week: bool,
    pub clock_date: bool,
    pub clock_24_hour: bool,
    pub clock_am_pm: bool,
    pub recent_items: u8,
    pub large_text: bool,
}

pub const RECENT_ITEMS: [u8; 7] = [0, 5, 10, 15, 20, 30, 50];

impl MenuBar {
    pub const BUSIEST_CARD: &str = "busiest";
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
            "graphics",
            ValueKind::Switch,
            "The menu bar shows how much the graphics card is used.",
        ),
        Setting::new(
            "graphics-card",
            ValueKind::Text,
            "The graphics card that the menu bar shows: busiest, or a card's PCI address, such as 0000:03:00.0. A card that is not connected counts as busiest.",
        ),
        Setting::new(
            "wallpaper",
            ValueKind::Switch,
            "The menu bar shows a menu for the animated wallpaper in use.",
        ),
        Setting::new(
            "tiling",
            ValueKind::Switch,
            "The menu bar shows how the domain arranges its windows, with a menu to change it.",
        ),
        Setting::new(
            "stage-manager",
            ValueKind::Switch,
            "The menu bar shows Stage Manager, with a menu to turn it on or off.",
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
        Setting::new(
            "recent-items",
            ValueKind::Number(0.0, 50.0),
            "How many recent apps, documents and servers each part of Recent Items shows.",
        ),
        Setting::new(
            "large-text",
            ValueKind::Switch,
            "The menu bar's text is large, as Accessibility › Display › Menu bar size: Large.",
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
            graphics: false,
            graphics_card: MenuBar::BUSIEST_CARD.to_owned(),
            wallpaper: true,
            tiling: false,
            stage_manager: false,
            haibara: true,
            clock_day_of_week: true,
            clock_date: true,
            clock_24_hour: false,
            clock_am_pm: true,
            recent_items: 10,
            large_text: false,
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
