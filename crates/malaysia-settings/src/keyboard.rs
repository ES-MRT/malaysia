use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use cursetools::backlight;
use malaysia_config::{Keyboard, ModifierKey, domain_path, unset};

use crate::controls::{GRAY, StoredChoice, done_sheet, keep, saved, slider_pair, use_synced};
use crate::input_sources::InputSources;
use crate::localize::tr;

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
    let repeating = use_watched(
        || vec![domain_path(DOMAIN)],
        || {
            let settings = Keyboard::load();
            (settings.repeat_rate, settings.repeat_delay)
        },
    );
    let (rate, delay) = *repeating.read();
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
    let form = Form::new()
        .section(Section::new().illustration(sliders))
        .section(keys.row(Row::new(tr!("modifier-keys")).control(ModifierKeys)))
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
        let actions = [
            tr!("action-caps-lock"),
            tr!("action-control"),
            tr!("action-option"),
            tr!("action-command"),
            tr!("action-escape"),
            tr!("action-none"),
        ];
        let titles = [
            tr!("caps-lock-key"),
            tr!("control-key"),
            tr!("option-key"),
            tr!("command-key"),
        ];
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
