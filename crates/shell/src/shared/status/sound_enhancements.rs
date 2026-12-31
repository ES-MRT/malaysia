use std::iter::once;
use std::sync::mpsc::channel;
use std::time::Duration;

use bk::interaction::use_interaction;
use bk::prelude::{ControlSize, SegmentedControl, SliderStyle, Switch};
use bk::style::text;
use bk::symbol::Symbol;
use bk::theme::{color, over_glass, resolved};
use config::{Change, EQUALIZER_BANDS, Enhancements, EqualizerPreset, Sound, subscribe};
use ctdesign::{BODY, CALLOUT, CAPTION, HEADLINE, MENU_POPOVER};
use design::{
    MENUBAR_SOUND_ENHANCEMENTS_FADER, MENUBAR_SOUND_ENHANCEMENTS_TONE_LABEL,
    MENUBAR_SOUND_ENHANCEMENTS_TONE_VALUE, MENUBAR_SOUND_ENHANCEMENTS_WIDTH,
    MENUBAR_STATUS_MENU_ICON, MENUBAR_STATUS_MENU_INSET, MENUBAR_STATUS_MENU_ROW, shell_palette,
};
use freya_core::prelude::*;
use futures_channel::mpsc::UnboundedSender;
use services::bus::Feed;
use services::equalizer::{Knob, decibels};
use services::sound;
use torin::prelude::{Alignment, Content, Direction, Gaps, Size};

use crate::localize::tr;
use crate::shared::base::apps::settings_pane;
use crate::shared::look::glass::use_mirror;
use crate::shared::look::glyph::Glyph;
use crate::shared::status::menu::{MenuRow, Row};

const SERVER_RETRY: Duration = Duration::from_secs(5);

pub(crate) fn watch(sender: UnboundedSender<Feed<Enhancements>>) {
    while sound::pactl(&["info"]).is_none() {
        std::thread::sleep(SERVER_RETRY);
    }
    if !sound::on_pipewire() {
        let _ = sender.unbounded_send(Feed::Missing);
        return;
    }
    let (changed, changes) = channel();
    subscribe(move |change| {
        if matches!(change, Change::Keys { domain, .. } if domain == "sound") {
            let _ = changed.send(());
        }
    });
    while sender
        .unbounded_send(Feed::Ready(Sound::load().enhancements))
        .is_ok()
        && changes.recv().is_ok()
    {}
}

fn preset_label(preset: EqualizerPreset) -> &'static str {
    match preset {
        EqualizerPreset::Flat => tr!("preset-flat"),
        EqualizerPreset::Bass => tr!("preset-bass"),
        EqualizerPreset::Voice => tr!("preset-voice"),
        EqualizerPreset::Cinema => tr!("preset-cinema"),
        EqualizerPreset::Night => tr!("preset-night"),
        EqualizerPreset::Custom => tr!("preset-custom"),
    }
}

pub(crate) fn state(settings: &Enhancements) -> &'static str {
    match settings.enabled {
        true => preset_label(settings.preset),
        false => tr!("off"),
    }
}

fn knob_label(knob: Knob) -> String {
    match knob {
        Knob::Bass => tr!("bass").to_owned(),
        Knob::Treble => tr!("treble").to_owned(),
        Knob::Preamp => tr!("equalizer-preamp").to_owned(),
        Knob::Band(band) => match EQUALIZER_BANDS[band] {
            hertz if hertz >= 1000.0 => {
                tr!("kilohertz", frequency = (hertz / 1000.0).to_string())
            }
            hertz => tr!("hertz", frequency = hertz.to_string()),
        },
        Knob::Boost => tr!("boost").to_owned(),
        Knob::Ambience => tr!("ambience").to_owned(),
        Knob::Clarity => tr!("clarity").to_owned(),
    }
}

fn knob_caption(knob: Knob) -> String {
    match knob {
        Knob::Band(band) => match EQUALIZER_BANDS[band] {
            hertz if hertz >= 1000.0 => {
                tr!("kilohertz-short", frequency = (hertz / 1000.0).to_string())
            }
            hertz => hertz.to_string(),
        },
        _ => tr!("equalizer-preamp-short").to_owned(),
    }
}

fn last_rows() -> [Row; 2] {
    [
        Row::Separator,
        Row::action(tr!("sound-enhancements-settings"), || {
            settings_pane("sound-enhancements")
        }),
    ]
}

pub(crate) fn page_size() -> (f32, f32) {
    let last_rows: f32 = last_rows().iter().map(Row::height).sum();
    (
        MENUBAR_SOUND_ENHANCEMENTS_WIDTH,
        4.0 * MENU_POPOVER.item_height
            + 5.0 * MENUBAR_STATUS_MENU_ROW
            + MENUBAR_SOUND_ENHANCEMENTS_FADER
            + last_rows,
    )
}

fn kept(change: impl FnOnce(&mut Enhancements)) {
    let mut settings = Sound::load().enhancements;
    change(&mut settings);
    if let Err(error) = settings.store() {
        eprintln!("sound enhancements were not saved: {error}");
    }
}

fn row(height: f32) -> Rect {
    rect()
        .width(Size::fill())
        .height(Size::px(height))
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .padding(Gaps::new_symmetric(0.0, MENUBAR_STATUS_MENU_INSET))
}

#[derive(PartialEq)]
struct Gain {
    knob: Knob,
    gain: f32,
}

impl Component for Gain {
    fn render(&self) -> impl IntoElement {
        let knob = self.knob;
        let step = use_mirror(
            knob.step(self.gain),
            Callback::new(move |step: f32| {
                kept(|settings| *settings = knob.moved(settings, knob.at(step)))
            }),
        );
        let gain = knob.at(*step.read());
        let menu = over_glass(resolved().menu);
        let upright = matches!(knob, Knob::Preamp | Knob::Band(_));
        let slider = match upright {
            true => knob.fader(knob_label(knob), step, MENUBAR_SOUND_ENHANCEMENTS_FADER),
            false => knob
                .slider(knob_label(knob), step)
                .style(|style| SliderStyle {
                    width: MENUBAR_SOUND_ENHANCEMENTS_WIDTH
                        - 2.0 * (MENUBAR_STATUS_MENU_INSET + MENU_POPOVER.padding)
                        - MENUBAR_SOUND_ENHANCEMENTS_TONE_LABEL
                        - MENUBAR_SOUND_ENHANCEMENTS_TONE_VALUE,
                    ..style
                }),
        };
        let slider = knob.use_rest_on_double_click(step, slider);
        match upright {
            true => rect()
                .width(Size::flex(1.0))
                .cross_align(Alignment::Center)
                .child(slider)
                .child(text(knob_caption(knob), CAPTION, menu.shortcut_color)),
            false => row(MENUBAR_STATUS_MENU_ROW)
                .spacing(MENU_POPOVER.padding)
                .child(
                    rect()
                        .width(Size::px(MENUBAR_SOUND_ENHANCEMENTS_TONE_LABEL))
                        .child(text(knob_label(knob), BODY, menu.fg)),
                )
                .child(slider)
                .child(
                    rect()
                        .width(Size::px(MENUBAR_SOUND_ENHANCEMENTS_TONE_VALUE))
                        .cross_align(Alignment::End)
                        .child(text(
                            match knob.in_percent() {
                                true => tr!("percent", value = gain.to_string()),
                                false => tr!("decibels", gain = decibels(gain)),
                            },
                            BODY,
                            menu.shortcut_color,
                        )),
                ),
        }
    }
}

#[derive(PartialEq)]
struct Back(Callback<(), ()>);

impl Component for Back {
    fn render(&self) -> impl IntoElement {
        let interaction = use_interaction();
        use_hook(move || interaction.request_focus());
        let back = self.0.clone();
        let side = MENUBAR_STATUS_MENU_ICON;
        let button = interaction
            .attach(rect(), true)
            .width(Size::px(side))
            .height(Size::px(side))
            .corner_radius(side / 2.0)
            .background(color(match interaction.hovered() {
                true => shell_palette(&resolved()).tile,
                false => ctdesign::Rgba::TRANSPARENT,
            }))
            .center()
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(tr!("back-to-sound"))
            .on_press(move |_| back.call(()))
            .child(
                Glyph::Symbol(Symbol::ChevronLeft).image(over_glass(resolved().menu).fg, CALLOUT),
            );
        interaction.focus_ring(button, side / 2.0)
    }
}

#[derive(PartialEq)]
pub(crate) struct Page {
    pub(crate) settings: Enhancements,
    pub(crate) output: String,
    pub(crate) back: Callback<(), ()>,
}

impl Component for Page {
    fn render(&self) -> impl IntoElement {
        let settings = &self.settings;
        let enabled = use_mirror(
            settings.enabled,
            Callback::new(|enabled| kept(|settings| settings.enabled = enabled)),
        );
        let preset = use_mirror(
            EqualizerPreset::NAMED
                .iter()
                .position(|preset| *preset == settings.preset)
                .unwrap_or(EqualizerPreset::NAMED.len()),
            Callback::new(|chosen: usize| {
                if let Some(preset) = EqualizerPreset::NAMED.get(chosen) {
                    kept(|settings| *settings = settings.with_preset(*preset));
                }
            }),
        );
        let night = use_mirror(
            settings.night,
            Callback::new(|night| kept(|settings| settings.night = night)),
        );
        let menu = over_glass(resolved().menu);
        let gain = |knob: Knob| {
            Gain {
                knob,
                gain: knob.gain(settings),
            }
            .into_element()
        };
        let menu_row = |row| {
            MenuRow {
                row,
                stays_open: false,
            }
            .into_element()
        };
        let presets = EqualizerPreset::NAMED
            .into_iter()
            .fold(
                SegmentedControl::new(tr!("equalizer-preset"), preset),
                |control, preset| control.segment(preset_label(preset)),
            )
            .size(ControlSize::Small);
        rect()
            .width(Size::px(MENUBAR_SOUND_ENHANCEMENTS_WIDTH))
            .child(
                row(2.0 * MENU_POPOVER.item_height)
                    .spacing(MENU_POPOVER.padding)
                    .child(Back(self.back.clone()))
                    .child(
                        rect()
                            .child(text(tr!("sound-enhancements"), HEADLINE, menu.fg))
                            .child(text(self.output.clone(), CAPTION, menu.shortcut_color)),
                    )
                    .child(rect().width(Size::flex(1.0)))
                    .child(
                        Switch::new(tr!("sound-enhancements"), enabled).size(ControlSize::Small),
                    ),
            )
            .child(
                row(MENUBAR_STATUS_MENU_ROW)
                    .main_align(Alignment::Center)
                    .child(presets),
            )
            .child(gain(Knob::Bass))
            .child(gain(Knob::Treble))
            .child(gain(Knob::Boost))
            .child(
                row(MENUBAR_STATUS_MENU_ROW)
                    .child(text(tr!("night-mode"), BODY, menu.fg))
                    .child(rect().width(Size::flex(1.0)))
                    .child(Switch::new(tr!("night-mode"), night).size(ControlSize::Small)),
            )
            .child(menu_row(Row::Header(tr!("equalizer").to_owned())))
            .child(
                row(MENUBAR_SOUND_ENHANCEMENTS_FADER + MENU_POPOVER.item_height).children(
                    once(Knob::Preamp)
                        .chain((0..EQUALIZER_BANDS.len()).map(Knob::Band))
                        .map(gain),
                ),
            )
            .children(last_rows().map(menu_row))
    }
}
