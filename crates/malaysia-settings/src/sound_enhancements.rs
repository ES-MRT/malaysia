use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use cursetools::bus::{Feed, Live, run_in_background};
use cursetools::sound::{self, Devices};
use malaysia_config::{
    EQUALIZER_BANDS, EQUALIZER_GAIN, Enhancements, EqualizerPreset, Sound, domain_path,
};
use malaysia_design::{
    SETTINGS_EQUALIZER_BAND, SETTINGS_EQUALIZER_FADER, SETTINGS_EQUALIZER_VALUE,
};

use crate::controls::{RED, embedded, pane_form, saved, unavailable, use_synced};
use crate::localize::tr;

pub const ID: &str = "sound-enhancements";
const STEPS_PER_DECIBEL: f32 = 2.0;
const SCALE_MARKS: usize = 3;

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
            Symbol::SlidersVertical,
            RED,
            pane_form(SoundEnhancements { devices }),
        ),
        Pane::topic,
    )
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
            Knob::Preamp => settings.preamp,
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
            Knob::Preamp => Enhancements {
                preamp: gain,
                ..settings.clone()
            },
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
        let mut step = use_synced(
            (knob.gain(&settings) - low) * STEPS_PER_DECIBEL,
            move |step: f32| kept(knob.moved(&settings, step / STEPS_PER_DECIBEL + low)),
        );
        let mut returning = use_state(|| false);
        let gain = *step.read() / STEPS_PER_DECIBEL + low;
        let fader = matches!(knob, Knob::Preamp | Knob::Band(_));
        let steps = ((high - low) * STEPS_PER_DECIBEL) as usize + 1;
        let slider = Slider::stepped(knob.label(), steps, step).number_of_tick_marks(SCALE_MARKS);
        let slider = match fader {
            true => slider.style(|style| SliderStyle {
                axis: Axis::Vertical,
                width: SETTINGS_EQUALIZER_FADER,
                ..style
            }),
            false => slider.style(|style| SliderStyle {
                width: style.width - SETTINGS_EQUALIZER_VALUE - SPACE_2,
                ..style
            }),
        };
        let slider = rect()
            .on_mouse_down(move |event: Event<MouseEventData>| {
                if EventsCombos::<()>::pressed(event.global_location).is_double() {
                    returning.set(true);
                }
            })
            .on_global_pointer_up(move |_| {
                if returning() {
                    returning.set(false);
                    step.set(-low * STEPS_PER_DECIBEL);
                }
            })
            .child(slider);
        let caption = |text: String| {
            Text::new(text)
                .font(CAPTION)
                .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
        };
        match fader {
            true => VStack::new()
                .width(match knob {
                    Knob::Band(_) => Size::px(SETTINGS_EQUALIZER_BAND),
                    _ => Size::auto(),
                })
                .spacing(SPACE_1)
                .cross_align(Alignment::Center)
                .child(caption(decibels(gain)))
                .child(slider)
                .child(caption(knob.caption()))
                .into_element(),
            false => HStack::new()
                .spacing(SPACE_2)
                .cross_align(Alignment::Center)
                .child(
                    rect()
                        .width(Size::px(SETTINGS_EQUALIZER_VALUE))
                        .cross_align(Alignment::End)
                        .child(caption(tr!("decibels", gain = decibels(gain)))),
                )
                .child(slider)
                .into_element(),
        }
    }
}

#[derive(PartialEq)]
struct Enabled {
    settings: Enhancements,
}

impl Component for Enabled {
    fn render(&self) -> impl IntoElement {
        let settings = self.settings.clone();
        let shown = use_synced(settings.enabled, move |enabled| {
            kept(Enhancements {
                enabled,
                ..settings.clone()
            })
        });
        Switch::new(tr!("sound-enhancements"), shown).size(ControlSize::Mini)
    }
}

#[derive(PartialEq)]
struct Preset {
    settings: Enhancements,
}

impl Component for Preset {
    fn render(&self) -> impl IntoElement {
        let settings = self.settings.clone();
        let chosen = EqualizerPreset::ALL
            .iter()
            .position(|preset| *preset == settings.preset)
            .unwrap_or_default();
        let selection = use_synced(chosen, move |chosen: usize| {
            kept(Enhancements {
                preset: EqualizerPreset::ALL[chosen],
                ..settings.clone()
            })
        });
        [
            tr!("preset-flat"),
            tr!("preset-bass"),
            tr!("preset-voice"),
            tr!("preset-cinema"),
            tr!("preset-custom"),
        ]
        .into_iter()
        .fold(
            PopUpButton::new(tr!("equalizer-preset"), selection),
            PopUpButton::item,
        )
    }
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
                .map(|output| output.label),
        };
        let gain = |knob| Gain {
            knob,
            settings: settings.clone(),
        };
        let enabled = Row::new(tr!("sound-enhancements")).control(Enabled {
            settings: settings.clone(),
        });
        let main = Section::new()
            .row(match output {
                Some(output) => enabled.detail(output),
                None => enabled,
            })
            .row(Row::new(tr!("equalizer-preset")).control(Preset {
                settings: settings.clone(),
            }));
        let tone = Section::titled(tr!("tone"))
            .row(Row::new(tr!("bass")).control(gain(Knob::Bass)))
            .row(Row::new(tr!("treble")).control(gain(Knob::Treble)));
        let reset = settings.clone();
        let faders = HStack::new()
            .spacing(SPACE_4)
            .child(gain(Knob::Preamp))
            .child(HStack::new().children(
                (0..EQUALIZER_BANDS.len()).map(|band| gain(Knob::Band(band)).into_element()),
            ));
        let equalizer = Section::titled(tr!("equalizer")).illustration(
            VStack::new()
                .width(Size::fill())
                .padding(SPACE_3)
                .spacing(SPACE_3)
                .cross_align(Alignment::Center)
                .child(faders)
                .child(
                    HStack::new()
                        .width(Size::fill())
                        .child(Spacer::new())
                        .child(Button::new(tr!("equalizer-reset")).on_press(move |_| {
                            let _ = kept(Enhancements {
                                enabled: reset.enabled,
                                ..Enhancements::default()
                            });
                        })),
                ),
        );
        embedded(Form::new().section(main).section(tone).section(equalizer)).into_element()
    }
}
