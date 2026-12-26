use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct OtherDesktops {
    pub firefox_traffic_lights: bool,
    pub firefox_global_menu: bool,
    pub own_themes: bool,
    pub icon_pack: String,
    pub gtk3_theme: String,
    pub qt_style: String,
    pub qt_palette: String,
    pub qt_icons: String,
}

impl OtherDesktops {
    pub const DOMAIN: &str = "other-desktops";

    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "firefox-traffic-lights",
            ValueKind::Switch,
            "Firefox's title-bar buttons are drawn as macOS traffic lights; Malaysia adds a stylesheet to each Firefox profile and takes it away when this is off.",
        ),
        Setting::new(
            "firefox-global-menu",
            ValueKind::Switch,
            "Firefox puts its menus in the menu bar; Malaysia turns on widget.gtk.global-menu.enabled and widget.gtk.global-menu.wayland.enabled in each Firefox profile and takes them away when this is off.",
        ),
        Setting::new(
            "own-themes",
            ValueKind::Switch,
            "GTK and Qt apps use the themes chosen below instead of Malaysia's tinted ones.",
        ),
        Setting::new(
            "icon-pack",
            ValueKind::Text,
            "The icon theme GTK and Qt apps share; empty gives GTK Adwaita and Qt Breeze.",
        ),
        Setting::new(
            "gtk3-theme",
            ValueKind::Text,
            "The GTK 3 theme while own-themes is on; empty is Adwaita.",
        ),
        Setting::new(
            "qt-style",
            ValueKind::Text,
            "The Qt style while own-themes is on; empty is Fusion.",
        ),
        Setting::new(
            "qt-palette",
            ValueKind::Text,
            "A color scheme file ([ColorScheme] with active_colors, inactive_colors and disabled_colors) for Qt while own-themes is on; empty is the style's palette.",
        ),
        Setting::new(
            "qt-icons",
            ValueKind::Text,
            "Qt's icon theme while own-themes is on and no icon-pack is shared; empty is Breeze.",
        ),
    ];

    pub fn load() -> OtherDesktops {
        crate::load(Self::DOMAIN)
    }
}
