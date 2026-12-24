use std::borrow::Cow;

use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use ctdesign::HAIRLINE;
use cursetools::bus::{Feed, Live, run_in_background};
use cursetools::equalizer::{Knob, decibels};
use cursetools::sound::{self, Devices};
use malaysia_config::{
    EQUALIZER_BANDS, EQUALIZER_GAIN, Enhancements, EqualizerPreset, Sound, domain_path,
};
use malaysia_design::{
    SETTINGS_EQUALIZER_BAND, SETTINGS_EQUALIZER_DASH, SETTINGS_EQUALIZER_FADER,
    SETTINGS_EQUALIZER_SCALE, SETTINGS_EQUALIZER_VALUE,
};

use torin::prelude::Position;

use crate::controls::{RED, embedded, pane_form, saved, unavailable, use_synced};
use crate::localize::tr;
use crate::sound::type_label;

pub const ID: &str = "sound-enhancements";
const ZERO_LINE_DASHES: usize = 160;

pub fn page(devices: Live<Devices>) -> Pane {
    [
        tr!("equalizer"),
        tr!("equalizer-preset"),
        tr!("bass"),
        tr!("treble"),
        tr!("boost"),
        tr!("ambience"),
        tr!("clarity"),
        tr!("night-mode"),
    ]
    .into_iter()
    .fold(
        Pane::new(
            ID,
            tr!("sound-enhancements"),
            Symbol::Waveform,
            RED,
            pane_form(SoundEnhancements { devices }),
        ),
        Pane::topic,
    )
}

pub fn preset_label(preset: EqualizerPreset) -> &'static str {
    match preset {
        EqualizerPreset::Flat => tr!("preset-flat"),
        EqualizerPreset::Bass => tr!("preset-bass"),
        EqualizerPreset::Voice => tr!("preset-voice"),
        EqualizerPreset::Cinema => tr!("preset-cinema"),
        EqualizerPreset::Night => tr!("preset-night"),
        EqualizerPreset::Custom => tr!("preset-custom"),
    }
}

fn kept(settings: Enhancements) -> std::io::Result<()> {
    saved("sound enhancements", settings.store())
}

fn caption(text: impl Into<Cow<'static, str>>) -> Text {
    Text::new(text)
        .font(CAPTION)
        .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
}

fn knob_label(knob: Knob) -> String {
    match knob {
        Knob::Bass => tr!("bass").to_owned(),
        Knob::Treble => tr!("treble").to_owned(),
        Knob::Preamp => tr!("equalizer-preamp").to_owned(),
        Knob::Boost => tr!("boost").to_owned(),
        Knob::Ambience => tr!("ambience").to_owned(),
        Knob::Clarity => tr!("clarity").to_owned(),
        Knob::Band(band) => match EQUALIZER_BANDS[band] {
            hertz if hertz >= 1000.0 => {
                tr!("kilohertz", frequency = (hertz / 1000.0).to_string())
            }
            hertz => tr!("hertz", frequency = hertz.to_string()),
        },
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
        knob => knob_label(knob),
    }
}

#[derive(PartialEq)]
struct Gain {
    knob: Knob,
    settings: Enhancements,
}

impl Component for Gain {
    fn render(&self) -> impl IntoElement {
        let (knob, settings) = (self.knob, self.settings.clone());
        let step = use_synced(knob.step(knob.gain(&settings)), move |step: f32| {
            kept(knob.moved(&settings, knob.at(step)))
        });
        let gain = knob.at(*step.read());
        let upright = matches!(knob, Knob::Preamp | Knob::Band(_));
        let slider = match upright {
            true => knob.fader(knob_label(knob), step, SETTINGS_EQUALIZER_FADER),
            false => knob
                .slider(knob_label(knob), step)
                .style(|style| SliderStyle {
                    width: style.width - SETTINGS_EQUALIZER_VALUE - SPACE_2,
                    ..style
                }),
        };
        let slider = knob.use_rest_on_double_click(step, slider);
        match upright {
            true => VStack::new()
                .width(match knob {
                    Knob::Band(_) => Size::px(SETTINGS_EQUALIZER_BAND),
                    _ => Size::auto(),
                })
                .spacing(SPACE_2)
                .cross_align(Alignment::Center)
                .child(slider)
                .child(caption(knob_caption(knob)))
                .into_element(),
            false => HStack::new()
                .spacing(SPACE_2)
                .cross_align(Alignment::Center)
                .child(slider)
                .child(
                    rect()
                        .width(Size::px(SETTINGS_EQUALIZER_VALUE))
                        .cross_align(Alignment::End)
                        .child(Text::new(match knob.in_percent() {
                            true => tr!("percent", value = gain.to_string()),
                            false => tr!("decibels", gain = decibels(gain)),
                        })),
                )
                .into_element(),
        }
    }
}

fn scale() -> impl IntoElement {
    let (low, high) = (*EQUALIZER_GAIN.start(), *EQUALIZER_GAIN.end());
    VStack::new()
        .width(Size::px(SETTINGS_EQUALIZER_SCALE))
        .spacing(SPACE_2)
        .cross_align(Alignment::End)
        .child(
            VStack::new()
                .height(Size::px(SETTINGS_EQUALIZER_FADER))
                .main_align(Alignment::SpaceBetween)
                .cross_align(Alignment::End)
                .children([high, 0.0, low].map(|gain| caption(decibels(gain)).into_element())),
        )
        .child(caption(tr!("decibels-unit")))
}

fn zero_line() -> impl IntoElement {
    rect()
        .position(
            Position::new_absolute()
                .left(SETTINGS_EQUALIZER_SCALE + SPACE_2)
                .top((SETTINGS_EQUALIZER_FADER - HAIRLINE) / 2.0),
        )
        .width(Size::fill())
        .overflow(Overflow::Clip)
        .child(
            HStack::new()
                .spacing(SETTINGS_EQUALIZER_DASH)
                .children((0..ZERO_LINE_DASHES).map(|_| {
                    rect()
                        .width(Size::px(SETTINGS_EQUALIZER_DASH))
                        .height(Size::px(HAIRLINE))
                        .background_style(ShapeStyle::Role(Role::Separator))
                        .into_element()
                })),
        )
}

#[derive(PartialEq)]
struct SoundEnhancements {
    devices: Live<Devices>,
}

impl Component for SoundEnhancements {
    fn render(&self) -> impl IntoElement {
        let live = self.devices;
        use_hook(move || live.start(sound::watch_devices));
        let mut on_pipewire = use_state(|| None::<bool>);
        use_hook(|| {
            run_in_background(sound::on_pipewire, move |found| {
                on_pipewire.set(Some(found))
            })
        });
        let settings = use_watched(|| vec![domain_path("sound")], || Sound::load().enhancements);
        let settings = settings.read().clone();
        let stored = settings.clone();
        let enabled = use_synced(settings.enabled, move |enabled| {
            kept(Enhancements {
                enabled,
                ..stored.clone()
            })
        });
        let stored = settings.clone();
        let preset = use_synced(
            EqualizerPreset::NAMED
                .iter()
                .position(|preset| *preset == settings.preset)
                .unwrap_or(EqualizerPreset::NAMED.len()),
            move |chosen: usize| match EqualizerPreset::NAMED.get(chosen) {
                Some(preset) => kept(stored.with_preset(*preset)),
                None => Ok(()),
            },
        );
        let stored = settings.clone();
        let night = use_synced(settings.night, move |night| {
            kept(Enhancements {
                night,
                ..stored.clone()
            })
        });
        let output = match (live.feed.read().clone(), on_pipewire()) {
            (Feed::Loading, _) | (_, None) => return rect().into_element(),
            (Feed::Missing, _) => return unavailable(tr!("sound-unavailable")).into_element(),
            (_, Some(false)) => {
                return unavailable(tr!("sound-enhancements-unavailable")).into_element();
            }
            (Feed::Ready(devices), _) => devices
                .outputs
                .into_iter()
                .find(|output| output.current)
                .map(|output| {
                    tr!(
                        "device-and-type",
                        device = output.label,
                        kind = type_label(output.device_type)
                    )
                }),
        };
        let gain = |knob| Gain {
            knob,
            settings: settings.clone(),
        };
        let enhance = Row::toggle(tr!("enhance-sound"), enabled).symbol(Symbol::Waveform, RED);
        let presets = EqualizerPreset::NAMED
            .into_iter()
            .fold(
                SegmentedControl::new(tr!("equalizer-preset"), preset),
                |control, preset| control.segment(preset_label(preset)),
            )
            .style(|style| SegmentedControlStyle {
                equal_segments: false,
                ..style
            });
        let main = Section::new()
            .row(match output {
                Some(output) => enhance.detail(output),
                None => enhance,
            })
            .row(Row::new(tr!("equalizer-preset")).control(presets));
        let tone = Section::titled(tr!("tone"))
            .row(Row::new(tr!("bass")).control(gain(Knob::Bass)))
            .row(Row::new(tr!("treble")).control(gain(Knob::Treble)))
            .row(Row::new(tr!("boost")).control(gain(Knob::Boost)));
        let effects = Section::titled(tr!("effects"))
            .row(Row::new(tr!("ambience")).control(gain(Knob::Ambience)))
            .row(Row::new(tr!("clarity")).control(gain(Knob::Clarity)))
            .row(Row::toggle(tr!("night-mode"), night).detail(tr!("night-mode-detail")));
        let faders = HStack::new()
            .width(Size::fill())
            .main_align(Alignment::SpaceBetween)
            .child(scale())
            .child(gain(Knob::Preamp))
            .children((0..EQUALIZER_BANDS.len()).map(|band| gain(Knob::Band(band)).into_element()));
        let reset = Button::new(tr!("equalizer-reset"))
            .style(ButtonStyle::link)
            .on_press(move |_| {
                let _ = kept(Enhancements {
                    preset: EqualizerPreset::Flat,
                    ..settings.clone()
                });
            });
        let equalizer = Section::titled(tr!("equalizer"))
            .illustration(
                rect()
                    .width(Size::fill())
                    .padding(SPACE_3)
                    .child(zero_line())
                    .child(faders),
            )
            .row(Row::new("").control(reset));
        embedded(
            Form::new()
                .section(main)
                .section(tone)
                .section(equalizer)
                .section(effects),
        )
        .into_element()
    }
}
