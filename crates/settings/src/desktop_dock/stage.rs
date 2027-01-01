use bk::app::use_watched;
use bk::prelude::*;
use config::{AppWindows, StageManager, WallpaperClick};

use super::{choice, switch};
use crate::controls::{ask_shell, saved, use_synced};
use crate::localize::tr;

const DOMAIN: &str = StageManager::DOMAIN;

pub fn section() -> Section {
    let stage = use_watched(|| vec![config::domain_path(DOMAIN)], StageManager::load);
    let stage = *stage.read();
    Section::titled(tr!("stage-and-desktop"))
        .row(
            choice(
                DOMAIN,
                "wallpaper-click",
                tr!("stage-wallpaper-click"),
                stage.wallpaper_click,
                vec![
                    (
                        WallpaperClick::Always,
                        "always",
                        tr!("stage-wallpaper-click-always"),
                    ),
                    (
                        WallpaperClick::OnlyInStageManager,
                        "only-in-stage-manager",
                        tr!("stage-wallpaper-click-only-in-stage"),
                    ),
                ],
            )
            .detail(tr!("stage-wallpaper-click-detail")),
        )
        .row(
            Row::new(tr!("stage-manager"))
                .detail(tr!("stage-manager-detail"))
                .control(StageSwitch { on: stage.enabled }),
        )
        .row(switch(
            DOMAIN,
            "recent-apps",
            tr!("stage-recent-apps"),
            stage.recent_apps,
        ))
        .row(switch(
            DOMAIN,
            "desktop-items",
            tr!("stage-desktop-items"),
            stage.desktop_items,
        ))
        .row(switch(
            DOMAIN,
            "widgets",
            tr!("stage-widgets"),
            stage.widgets,
        ))
        .row(choice(
            DOMAIN,
            "app-windows",
            tr!("stage-app-windows"),
            stage.app_windows,
            vec![
                (
                    AppWindows::AllAtOnce,
                    "all-at-once",
                    tr!("stage-app-windows-all"),
                ),
                (
                    AppWindows::OneAtATime,
                    "one-at-a-time",
                    tr!("stage-app-windows-one"),
                ),
            ],
        ))
}

#[derive(PartialEq)]
struct StageSwitch {
    on: bool,
}

impl Component for StageSwitch {
    fn render(&self) -> impl IntoElement {
        let shown = use_synced(self.on, |on| {
            if on && StageManager::load().asks_first() {
                ask_shell(&["stage-manager"]);
                return Err(std::io::ErrorKind::Interrupted.into());
            }
            saved("enabled", StageManager::store_enabled(on))
        });
        Switch::new(tr!("stage-manager"), shown).size(ControlSize::Mini)
    }
}
