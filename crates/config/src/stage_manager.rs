use std::io;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct StageManager {
    pub enabled: bool,
    pub welcomed: bool,
    pub recent_apps: bool,
    pub desktop_items: bool,
    pub widgets: bool,
    pub app_windows: AppWindows,
    pub wallpaper_click: WallpaperClick,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum AppWindows {
    #[default]
    AllAtOnce,
    OneAtATime,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum WallpaperClick {
    #[default]
    Always,
    OnlyInStageManager,
}

impl Default for StageManager {
    fn default() -> StageManager {
        StageManager {
            enabled: false,
            welcomed: false,
            recent_apps: true,
            desktop_items: false,
            widgets: true,
            app_windows: AppWindows::default(),
            wallpaper_click: WallpaperClick::default(),
        }
    }
}

impl StageManager {
    pub const DOMAIN: &str = "stage-manager";

    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "enabled",
            ValueKind::Switch,
            "The windows in use are at the centre and the other recent ones wait in a strip at a side.",
        ),
        Setting::new(
            "welcomed",
            ValueKind::Switch,
            "Stage Manager was turned on once; while it is off, turning it on opens the window that explains it.",
        ),
        Setting::new(
            "recent-apps",
            ValueKind::Switch,
            "The strip is in sight while no window covers it; off, it only comes out with the pointer at the edge.",
        ),
        Setting::new(
            "desktop-items",
            ValueKind::Switch,
            "The items on the desktop are in sight behind the windows of the stage.",
        ),
        Setting::new(
            "widgets",
            ValueKind::Switch,
            "The widgets on the desktop are in sight behind the windows of the stage.",
        ),
        Setting::new(
            "app-windows",
            ValueKind::Choice(&["all-at-once", "one-at-a-time"]),
            "A click in the strip brings every window of an app, or the next one of them.",
        ),
        Setting::new(
            "wallpaper-click",
            ValueKind::Choice(&["always", "only-in-stage-manager"]),
            "When a click on the wallpaper moves the windows aside to show the desktop.",
        ),
    ];

    pub fn load() -> StageManager {
        crate::load(StageManager::DOMAIN)
    }

    pub fn asks_first(&self) -> bool {
        !self.enabled && !self.welcomed
    }

    pub fn store_enabled(enabled: bool) -> io::Result<()> {
        if enabled {
            crate::store(StageManager::DOMAIN, "welcomed", true)?;
        }
        crate::store(StageManager::DOMAIN, "enabled", enabled)
    }
}
