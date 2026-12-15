use bk::patterns::settings::Pane;
use bk::prelude::*;
use malaysia_config::{MenuBar, Shown, UserShown};

use crate::controls::{GRAY, StoredChoice, StoredSwitch};
use crate::localize::tr;

const DOMAIN: &str = "menubar";

pub fn pane(battery: bool) -> Pane {
    let shown = MenuBar::load();
    let switch = |key: &'static str, label: &'static str, on: bool| {
        Row::new(label).control(StoredSwitch {
            domain: DOMAIN,
            key,
            label,
            on,
        })
    };
    let when = |key: &'static str, label: &'static str, value: Shown| {
        Row::new(label).control(StoredChoice {
            domain: DOMAIN,
            key,
            label,
            choices: Shown::ALL
                .iter()
                .map(|choice| choice.key())
                .zip([
                    tr!("show-when-active"),
                    tr!("always-show"),
                    tr!("dont-show"),
                ])
                .collect(),
            chosen: Shown::ALL
                .iter()
                .position(|choice| *choice == value)
                .unwrap_or_default(),
        })
    };
    let mut controls = Section::titled(tr!("menu-bar-controls"))
        .row(switch("spotlight", tr!("spotlight"), shown.spotlight))
        .row(switch("wifi", tr!("wifi"), shown.wifi))
        .row(switch("bluetooth", tr!("bluetooth"), shown.bluetooth));
    if battery {
        controls = controls
            .row(switch("battery", tr!("battery"), shown.battery))
            .row(switch(
                "battery-percentage",
                tr!("show-percentage"),
                shown.battery_percentage,
            ));
    }
    let controls = controls
        .row(when("focus", tr!("focus"), shown.focus))
        .row(when("display", tr!("display"), shown.display))
        .row(when("sound", tr!("sound"), shown.sound))
        .row(when("now-playing", tr!("now-playing"), shown.now_playing))
        .row(switch(
            "keyboard-brightness",
            tr!("keyboard-brightness"),
            shown.keyboard_brightness,
        ))
        .row(switch(
            "fast-user-switching",
            tr!("fast-user-switching"),
            shown.fast_user_switching,
        ))
        .row(
            Row::new(tr!("show-fast-user-switching-as")).control(StoredChoice {
                domain: DOMAIN,
                key: "fast-user-switching-shows",
                label: tr!("show-fast-user-switching-as"),
                choices: UserShown::ALL
                    .iter()
                    .map(|choice| choice.key())
                    .zip([tr!("full-name"), tr!("account-name"), tr!("icon")])
                    .collect(),
                chosen: UserShown::ALL
                    .iter()
                    .position(|choice| *choice == shown.fast_user_switching_shows)
                    .unwrap_or_default(),
            }),
        )
        .row(switch("vpn", tr!("vpn"), shown.vpn));
    let clock = Section::titled(tr!("clock-options"))
        .row(switch(
            "clock-day-of-week",
            tr!("show-day-of-week"),
            shown.clock_day_of_week,
        ))
        .row(switch("clock-date", tr!("show-date"), shown.clock_date))
        .row(switch(
            "clock-24-hour",
            tr!("use-24-hour-clock"),
            shown.clock_24_hour,
        ))
        .row(switch("clock-am-pm", tr!("show-am-pm"), shown.clock_am_pm));
    let form = Form::new().section(controls).section(clock);
    Pane::new(
        "menubar",
        tr!("menu-bar"),
        Symbol::MenubarDockRectangle,
        GRAY,
        form,
    )
}
