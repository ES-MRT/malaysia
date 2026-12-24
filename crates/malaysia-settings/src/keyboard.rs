use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use cursetools::backlight;
use malaysia_config::{
    KeyLabels, Keyboard, ModifierKey, apple_keyboard, domain_path, input_devices,
    kernel_sends_function_keys_first, unset,
};

use crate::controls::{
    GRAY, StoredChoice, StoredSwitch, done_sheet, keep, saved, slider_pair, use_synced,
};
use crate::input_sources::InputSources;
use crate::localize::tr;
use crate::shortcuts::Shortcuts;

const DOMAIN: &str = "keyboard";
const RATES: [u16; 8] = [0, 2, 5, 8, 11, 16, 25, 33];
const DELAYS: [u16; 6] = [1800, 1410, 1020, 525, 375, 200];
const MODIFIERS: [&str; 4] = ["caps-lock-key", "control-key", "option-key", "command-key"];

fn nearest(steps: &[u16], value: u16) -> f32 {
    steps
        .iter()
        .enumerate()
        .min_by_key(|(_, step)| step.abs_diff(value))
        .map_or(0.0, |(index, _)| index as f32)
}

pub fn pane() -> Pane {
    let settings = use_watched(|| vec![domain_path(DOMAIN)], Keyboard::load);
    let settings = settings.read().clone();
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
    let keys = match light {
        Some(_) => Section::new().row(
            Row::new(tr!("keyboard-brightness"))
                .control(Slider::new(tr!("keyboard-brightness"), level)),
        ),
        None => Section::new(),
    };
    let swaps_function_keys = use_hook(|| {
        kernel_sends_function_keys_first().is_some()
            && apple_keyboard(&input_devices(), None) == Some(true)
    });
    let function_keys = swaps_function_keys.then(|| {
        Section::new()
            .row(
                Row::new(tr!("standard-function-keys")).control(StoredSwitch {
                    domain: DOMAIN,
                    key: "standard-function-keys",
                    label: tr!("standard-function-keys"),
                    on: settings.standard_function_keys,
                }),
            )
            .footer(tr!("standard-function-keys-footer"))
    });
    let labels = [
        tr!("key-labels-automatic"),
        tr!("key-labels-mac"),
        tr!("key-labels-generic"),
    ];
    let shortcuts = Section::new()
        .row(Row::new(tr!("keyboard-shortcuts")).control(Shortcuts))
        .row(
            Row::new(tr!("key-labels")).control(StoredChoice {
                domain: DOMAIN,
                key: "key-labels",
                label: tr!("key-labels"),
                choices: KeyLabels::KEYS.iter().copied().zip(labels).collect(),
                chosen: KeyLabels::ALL
                    .iter()
                    .position(|each| *each == settings.key_labels)
                    .unwrap_or_default(),
            }),
        );
    let form = Form::new()
        .section(Section::new().illustration(sliders))
        .section(keys.row(Row::new(tr!("modifier-keys")).control(ModifierKeys)));
    let form = function_keys
        .into_iter()
        .fold(form, Form::section)
        .section(shortcuts)
        .section(
            Section::titled(tr!("text-input"))
                .row(Row::new(tr!("input-sources")).control(InputSources)),
        );
    Pane::new("keyboard", tr!("keyboard"), Symbol::Keyboard, GRAY, form)
        .topic(tr!("key-repeat-rate"))
        .topic(tr!("delay-until-repeat"))
}

#[derive(PartialEq)]
struct ModifierKeys;

impl Component for ModifierKeys {
    fn render(&self) -> impl IntoElement {
        let mut open = use_state(|| false);
        rect()
            .child(Button::new(tr!("edit-modifier-keys")).on_press(move |_| open.set(true)))
            .sheet(open, move || ModifierSheet { open }.into_element())
    }
}

#[derive(PartialEq)]
struct ModifierSheet {
    open: State<bool>,
}

impl Component for ModifierSheet {
    fn render(&self) -> impl IntoElement {
        let modifiers = use_watched(
            || vec![domain_path(DOMAIN)],
            || Keyboard::load().modifiers(),
        );
        let (actions, titles) = match bk::theme::resolved().mac_key_labels {
            true => (
                [
                    tr!("action-caps-lock"),
                    tr!("action-control"),
                    tr!("action-option"),
                    tr!("action-command"),
                    tr!("action-escape"),
                    tr!("action-none"),
                ],
                [
                    tr!("caps-lock-key"),
                    tr!("control-key"),
                    tr!("option-key"),
                    tr!("command-key"),
                ],
            ),
            false => (
                [
                    tr!("action-caps-lock-generic"),
                    tr!("action-control-generic"),
                    tr!("action-alt"),
                    tr!("action-super"),
                    tr!("action-escape-generic"),
                    tr!("action-none"),
                ],
                [
                    tr!("caps-lock-key-generic"),
                    tr!("control-key-generic"),
                    tr!("alt-key"),
                    tr!("super-key"),
                ],
            ),
        };
        let rows = MODIFIERS
            .into_iter()
            .zip(titles)
            .zip(*modifiers.read())
            .fold(Section::new(), |section, ((key, title), action)| {
                section.row(
                    Row::new(title).control(StoredChoice {
                        domain: DOMAIN,
                        key,
                        label: title,
                        choices: ModifierKey::KEYS.iter().copied().zip(actions).collect(),
                        chosen: ModifierKey::ALL
                            .iter()
                            .position(|each| *each == action)
                            .unwrap_or_default(),
                    }),
                )
            })
            .footer(tr!("modifier-keys-footer"));
        let restore = Section::new().row(Row::button(tr!("restore-defaults"), |_| {
            for key in MODIFIERS {
                let _ = saved(key, unset(DOMAIN, key));
            }
        }));
        done_sheet(Form::new().section(rows).section(restore), self.open)
    }
}
