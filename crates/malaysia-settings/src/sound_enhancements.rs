use std::borrow::Cow;

use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use ctdesign::HAIRLINE;
use cursetools::bus::{Feed, Live, run_in_background};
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

fn decibels(gain: f32) -> String {
    match gain == 0.0 {
        true => "0".to_owned(),
        false => format!("{gain:+}").replace('-', "−"),
    }
}

fn caption(text: impl Into<Cow<'static, str>>) -> Text {
    Text::new(text)
        .font(CAPTION)
        .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
}

#[derive(Clone, Copy, PartialEq)]
enum Knob {
    Bass,
    Treble,
    Preamp,
    Band(usize),
}

impl Knob {
    fn gain(self, settings: &Enhancements) -> f32 {
        match self {
            Knob::Bass => settings.bass,
            Knob::Treble => settings.treble,
            Knob::Preamp => settings.preamp_gain(),
            Knob::Band(band) => settings.band_gains()[band],
        }
    }

    fn moved(self, settings: &Enhancements, gain: f32) -> Enhancements {
        match self {
            Knob::Bass => Enhancements {
                bass: gain,
                ..settings.clone()
            },
            Knob::Treble => Enhancements {
                treble: gain,
                ..settings.clone()
            },
            Knob::Preamp => settings.with_preamp(gain),
            Knob::Band(band) => settings.with_band(band, gain),
        }
    }

    fn label(self) -> String {
        match self {
            Knob::Bass => tr!("bass").to_owned(),
            Knob::Treble => tr!("treble").to_owned(),
            Knob::Preamp => tr!("equalizer-preamp").to_owned(),
            Knob::Band(band) => match EQUALIZER_BANDS[band] {
                hertz if hertz >= 1000.0 => {
                    tr!("kilohertz", frequency = (hertz / 1000.0).to_string())
                }
                hertz => tr!("hertz", frequency = hertz.to_string()),
            },
        }
    }

    fn caption(self) -> String {
        match self {
            Knob::Band(band) => match EQUALIZER_BANDS[band] {
                hertz if hertz >= 1000.0 => {
                    tr!("kilohertz-short", frequency = (hertz / 1000.0).to_string())
                }
                hertz => hertz.to_string(),
            },
            knob => knob.label(),
        }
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
        let (low, high) = (*EQUALIZER_GAIN.start(), *EQUALIZER_GAIN.end());
        let mut step = use_synced(knob.gain(&settings) - low, move |step: f32| {
            kept(knob.moved(&settings, step + low))
        });
        let mut returning = use_state(|| false);
        let gain = *step.read() + low;
        let fader = matches!(knob, Knob::Preamp | Knob::Band(_));
        let slider = Slider::stepped(knob.label(), (high - low) as usize + 1, step)
            .number_of_tick_marks(0)
            .style(move |style| match fader {
                true => SliderStyle {
                    axis: Axis::Vertical,
                    width: SETTINGS_EQUALIZER_FADER,
                    fill: style.track.clone(),
                    ..style
                },
                false => SliderStyle {
                    width: style.width - SETTINGS_EQUALIZER_VALUE - SPACE_2,
                    ..style
                },
            });
        let slider = rect()
            .on_mouse_down(move |event: Event<MouseEventData>| {
                if EventsCombos::<()>::pressed(event.global_location).is_double() {
                    returning.set(true);
                }
            })
            .on_global_pointer_up(move |_| {
                if returning() {
                    returning.set(false);
                    step.set(-low);
                }
            })
            .child(slider);
        match fader {
            true => VStack::new()
                .width(match knob {
                    Knob::Band(_) => Size::px(SETTINGS_EQUALIZER_BAND),
                    _ => Size::auto(),
                })
                .spacing(SPACE_2)
                .cross_align(Alignment::Center)
                .child(slider)
                .child(caption(knob.caption()))
                .into_element(),
            false => HStack::new()
                .spacing(SPACE_2)
                .cross_align(Alignment::Center)
                .child(slider)
                .child(
                    rect()
                        .width(Size::px(SETTINGS_EQUALIZER_VALUE))
                        .cross_align(Alignment::End)
                        .child(Text::new(tr!("decibels", gain = decibels(gain)))),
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
                Some(preset) => kept(Enhancements {
                    preset: *preset,
                    ..stored.clone()
                }),
                None => Ok(()),
            },
        );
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
            .row(Row::new(tr!("treble")).control(gain(Knob::Treble)));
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
        embedded(Form::new().section(main).section(tone).section(equalizer)).into_element()
    }
}
