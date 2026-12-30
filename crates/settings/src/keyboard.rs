use bk::app::use_watched;
use bk::patterns::settings::{PageLink, Pane};
use bk::prelude::*;
use config::{
    BACKLIGHT_OFF_AFTER, GlobeKeyAction, Keyboard, TOUCH_BAR_PRESS_GLOBE_KEY, TOUCH_BAR_SHOWS,
    domain_path,
};
use services::backlight;

use crate::controls::{
    GRAY, StoredChoice, StoredSwitch, before_help, choice_popup, done_sheet, keep, sheet_button,
    slider_pair, trailing, use_synced,
};
use crate::dictation;
use crate::input_sources::InputSources;
use crate::keyboard_setup::KeyboardSetup;
use crate::localize::tr;
use crate::shortcuts::Shortcuts;
use crate::text_substitutions::TextSubstitutions;

pub const DOMAIN: &str = "keyboard";
const BLUETOOTH: &str = "bluetooth";
const RATES: [u16; 8] = [0, 2, 5, 8, 11, 16, 25, 33];
const DELAYS: [u16; 6] = [1800, 1410, 1020, 525, 375, 200];
const TOUCH_BAR_DRIVERS: [&str; 2] = [
    "/sys/bus/hid/drivers/hid-appletb-kbd",
    "/sys/bus/usb/drivers/appletbdrm",
];

fn nearest(steps: &[u16], value: u16) -> f32 {
    steps
        .iter()
        .enumerate()
        .min_by_key(|(_, step)| step.abs_diff(value))
        .map_or(0.0, |(index, _)| index as f32)
}

pub fn use_keyboard() -> Keyboard {
    let settings = use_watched(|| vec![domain_path(DOMAIN)], Keyboard::load);
    settings.read().clone()
}

pub fn chosen(keys: &[&str], value: &str) -> usize {
    keys.iter()
        .position(|key| *key == value)
        .unwrap_or_default()
}

fn has_touch_bar() -> bool {
    TOUCH_BAR_DRIVERS
        .iter()
        .filter_map(|driver| std::fs::read_dir(driver).ok())
        .flatten()
        .flatten()
        .any(|bound| bound.file_name().to_string_lossy().contains(':'))
}

pub fn pane() -> Pane {
    let settings = use_keyboard();
    let (rate, delay) = (settings.repeat_rate, settings.repeat_delay);
    let rate = use_synced(nearest(&RATES, rate), |step: f32| {
        keep(DOMAIN, "repeat-rate", i64::from(RATES[step as usize]))
    });
    let delay = use_synced(nearest(&DELAYS, delay), |step: f32| {
        keep(DOMAIN, "repeat-delay", i64::from(DELAYS[step as usize]))
    });
    let sliders = slider_pair(
        (
            tr!("key-repeat-rate"),
            Slider::stepped(tr!("key-repeat-rate"), RATES.len(), rate)
                .labels(&[tr!("key-repeat-off-slow"), tr!("speed-fast")]),
        ),
        (
            tr!("delay-until-repeat"),
            Slider::stepped(tr!("delay-until-repeat"), DELAYS.len(), delay)
                .labels(&[tr!("delay-long"), tr!("delay-short")]),
        ),
    );
    let form = Form::new()
        .section(Section::new().illustration(sliders))
        .section(backlight_section(&settings));
    let touch_bar = use_hook(has_touch_bar);
    let globe_labels = [
        tr!("globe-change-input-source"),
        tr!("globe-show-emoji"),
        tr!("globe-start-dictation"),
        tr!("globe-do-nothing"),
    ];
    let buttons = touch_bar
        .then(|| TouchBar.into_element())
        .into_iter()
        .chain([Shortcuts.into_element()])
        .collect();
    let keys = Section::new()
        .row(
            Row::new(tr!("press-globe-key")).control(StoredChoice {
                domain: DOMAIN,
                key: "press-globe-key",
                label: tr!("press-globe-key"),
                choices: GlobeKeyAction::KEYS
                    .iter()
                    .copied()
                    .zip(globe_labels)
                    .collect(),
                chosen: GlobeKeyAction::ALL
                    .iter()
                    .position(|each| *each == settings.press_globe_key)
                    .unwrap_or_default(),
            }),
        )
        .row(
            Row::new(tr!("keyboard-navigation"))
                .detail(tr!("keyboard-navigation-detail"))
                .control(StoredSwitch {
                    domain: DOMAIN,
                    key: "keyboard-navigation",
                    label: tr!("keyboard-navigation"),
                    on: settings.keyboard_navigation,
                }),
        )
        .row(Row::new("").control(trailing(buttons)));
    let text_input = Section::titled(tr!("text-input"))
        .row(Row::new(tr!("input-sources")).control(InputSources))
        .row(Row::new("").control(TextSubstitutions));
    let link = PageLink::current();
    let bottom = trailing(vec![
        KeyboardSetup.into_element(),
        Button::new(tr!("set-up-keyboard"))
            .on_press(move |_| {
                if let Some(link) = link {
                    link.open(BLUETOOTH);
                }
            })
            .into_element(),
    ]);
    let form = form
        .section(keys)
        .section(text_input)
        .section(dictation::section(&settings))
        .section(before_help(bottom));
    Pane::new("keyboard", tr!("keyboard"), Symbol::Keyboard, GRAY, form)
        .topic(tr!("key-repeat-rate"))
        .topic(tr!("delay-until-repeat"))
        .topic(tr!("text-input"))
        .topic(tr!("dictation"))
}

fn backlight_section(settings: &Keyboard) -> Section {
    let light = use_hook(backlight::keyboard);
    let level = light
        .as_ref()
        .map_or(0.0, |light| light.level as f32 / light.max as f32);
    let level = use_synced(level, {
        let light = light.clone();
        move |level: f32| {
            if let Some(light) = &light {
                let level = (level * light.max as f32).round() as u32;
                backlight::set(light.subsystem, light.name.clone(), level);
            }
            Ok(())
        }
    });
    let labels = [
        tr!("backlight-off-never"),
        tr!("backlight-off-5-seconds"),
        tr!("backlight-off-10-seconds"),
        tr!("backlight-off-30-seconds"),
        tr!("backlight-off-1-minute"),
        tr!("backlight-off-5-minutes"),
    ];
    let off_after = choice_popup(
        tr!("backlight-off-after"),
        BACKLIGHT_OFF_AFTER
            .into_iter()
            .zip(labels)
            .collect::<Vec<_>>(),
        settings.turn_backlight_off_after,
        |seconds| keep(DOMAIN, "turn-backlight-off-after", i64::from(seconds)),
    );
    match light {
        Some(_) => Section::new()
            .row(
                Row::new(tr!("backlight-in-low-light")).control(StoredSwitch {
                    domain: DOMAIN,
                    key: "adjust-backlight-in-low-light",
                    label: tr!("backlight-in-low-light"),
                    on: settings.adjust_backlight_in_low_light,
                }),
            )
            .row(
                Row::new(tr!("keyboard-brightness"))
                    .control(Slider::new(tr!("keyboard-brightness"), level)),
            )
            .row(Row::new(tr!("backlight-off-after")).control(off_after)),
        None => Section::new(),
    }
}

#[derive(PartialEq)]
struct TouchBar;

impl Component for TouchBar {
    fn render(&self) -> impl IntoElement {
        sheet_button(tr!("touch-bar-settings"), |open| {
            TouchBarSheet { open }.into_element()
        })
    }
}

#[derive(PartialEq)]
struct TouchBarSheet {
    open: State<bool>,
}

impl Component for TouchBarSheet {
    fn render(&self) -> impl IntoElement {
        let settings = use_keyboard();
        let shows = [
            tr!("touch-bar-app-controls"),
            tr!("touch-bar-expanded-control-strip"),
            tr!("touch-bar-function-keys"),
            tr!("touch-bar-quick-actions"),
            tr!("touch-bar-spaces"),
        ];
        let globe = [
            tr!("touch-bar-show-expanded-control-strip"),
            tr!("touch-bar-show-app-controls"),
            tr!("touch-bar-show-function-keys"),
            tr!("touch-bar-show-quick-actions"),
            tr!("touch-bar-show-spaces"),
            tr!("globe-change-input-source"),
            tr!("globe-show-emoji"),
            tr!("globe-start-dictation"),
            tr!("globe-do-nothing"),
        ];
        let rows = Section::new()
            .row(Row::new(tr!("touch-bar-shows")).control(StoredChoice {
                domain: DOMAIN,
                key: "touch-bar-shows",
                label: tr!("touch-bar-shows"),
                choices: TOUCH_BAR_SHOWS.iter().copied().zip(shows).collect(),
                chosen: chosen(TOUCH_BAR_SHOWS, &settings.touch_bar_shows),
            }))
            .row(Row::new(tr!("show-control-strip")).control(StoredSwitch {
                domain: DOMAIN,
                key: "show-control-strip",
                label: tr!("show-control-strip"),
                on: settings.show_control_strip,
            }))
            .row(
                Row::new(tr!("press-globe-key")).control(StoredChoice {
                    domain: DOMAIN,
                    key: "touch-bar-press-globe-key",
                    label: tr!("press-globe-key"),
                    choices: TOUCH_BAR_PRESS_GLOBE_KEY
                        .iter()
                        .copied()
                        .zip(globe)
                        .collect(),
                    chosen: chosen(
                        TOUCH_BAR_PRESS_GLOBE_KEY,
                        &settings.touch_bar_press_globe_key,
                    ),
                }),
            );
        done_sheet(Form::new().section(rows), self.open)
    }
}
