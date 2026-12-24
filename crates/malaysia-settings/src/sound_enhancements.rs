use std::borrow::Cow;
use std::path::PathBuf;

use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use ctdesign::HAIRLINE;
use cursetools::apps::{generic_icon, themed_icon};
use cursetools::bus::{Feed, Live, run_in_background, use_live};
use cursetools::equalizer::{Knob, decibels};
use cursetools::sound::{self, Devices, Output, Playing};
use malaysia_config::{
    EQUALIZER_BANDS, EQUALIZER_GAIN, Enhancements, EqualizerPreset, Sound, domain_path,
};
use malaysia_design::{
    SETTINGS_APP_OUTPUT_MENU, SETTINGS_APP_VOLUME_SLIDER, SETTINGS_EQUALIZER_BAND,
    SETTINGS_EQUALIZER_DASH, SETTINGS_EQUALIZER_FADER, SETTINGS_EQUALIZER_SCALE,
    SETTINGS_EQUALIZER_VALUE,
};

use torin::prelude::Position;

use crate::apps::{ListedApp, app_row};
use crate::controls::{PINK, embedded, pane_form, saved, trailing, unavailable, use_synced};
use crate::localize::tr;
use crate::sound::{off_the_ui_thread, type_label};

pub const ID: &str = "sound-enhancements";
const LARGEST_IMPORT: u64 = 64 * 1024;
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
        tr!("volume-per-app"),
    ]
    .into_iter()
    .chain(Enhancements::surround_responses().map(|_| tr!("surround")))
    .fold(
        Pane::new(
            ID,
            tr!("sound-enhancements"),
            Symbol::Waveform,
            PINK,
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
struct AppVolume {
    app: Playing,
    outputs: Vec<Output>,
}

impl Component for AppVolume {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.app.app)
    }

    fn render(&self) -> impl IntoElement {
        let streams = self.app.streams.clone();
        let level = use_synced(self.app.level, move |level: f32| {
            sound::set_stream_volume(streams.clone(), level);
            Ok(())
        });
        let streams = self.app.streams.clone();
        let names: Vec<String> = self
            .outputs
            .iter()
            .map(|output| output.name.clone())
            .collect();
        let chosen = names
            .iter()
            .position(|name| *name == self.app.output)
            .unwrap_or_default();
        let output = use_synced(chosen, move |chosen: usize| {
            let (streams, name) = (streams.clone(), names[chosen].clone());
            off_the_ui_thread(move || sound::move_streams(&streams, &name))
        });
        let volume = Slider::new(self.app.app.clone(), level).style(|style| SliderStyle {
            width: SETTINGS_APP_VOLUME_SLIDER,
            ..style
        });
        let outputs = self.outputs.iter().fold(
            PopUpButton::new(tr!("app-output"), output),
            |popup, output| popup.item(output.label.clone()),
        );
        let outputs = HStack::new()
            .width(Size::px(SETTINGS_APP_OUTPUT_MENU))
            .main_align(Alignment::End)
            .child(outputs);
        trailing(vec![volume.into_element(), outputs.into_element()])
    }
}

#[derive(PartialEq)]
struct Import {
    settings: Enhancements,
    refused: State<Option<Enhancements>>,
}

impl Component for Import {
    fn render(&self) -> impl IntoElement {
        let mut choosing = use_state(|| false);
        let (settings, mut refused) = (self.settings.clone(), self.refused);
        rect()
            .child(
                Button::new(tr!("equalizer-import"))
                    .style(ButtonStyle::link)
                    .on_press(move |_| choosing.set(true)),
            )
            .file_importer(
                choosing,
                vec![ContentType::extension("txt")],
                false,
                move |files: Vec<PathBuf>| {
                    let imported = files
                        .first()
                        .filter(|file| {
                            std::fs::metadata(file).is_ok_and(|file| file.len() <= LARGEST_IMPORT)
                        })
                        .and_then(|file| std::fs::read_to_string(file).ok())
                        .and_then(|text| settings.with_imported(&text));
                    let refusal = imported.is_none_or(|imported| kept(imported).is_err());
                    refused.set(refusal.then(|| settings.clone()));
                },
            )
    }
}

fn per_app(apps: Vec<Playing>, outputs: &[Output]) -> Section {
    let section = Section::titled(tr!("volume-per-app")).footer(tr!("volume-per-app-detail"));
    if apps.is_empty() {
        return section.row(Row::new(tr!("no-app-playing")));
    }
    apps.into_iter().fold(section, |section, app| {
        let listed = ListedApp {
            id: String::new(),
            name: app.app.clone(),
            icon: themed_icon(&app.icon).or_else(generic_icon),
            file: PathBuf::new(),
        };
        section.row(app_row(&listed).control(AppVolume {
            app,
            outputs: outputs.to_vec(),
        }))
    })
}

#[derive(PartialEq)]
struct SoundEnhancements {
    devices: Live<Devices>,
}

impl Component for SoundEnhancements {
    fn render(&self) -> impl IntoElement {
        let live = self.devices;
        use_hook(move || live.start(sound::watch_devices));
        let playing = use_live::<Vec<Playing>>();
        use_hook(move || playing.start(sound::watch_playing));
        let refused = use_state(|| None::<Enhancements>);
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
        let stored = settings.clone();
        let surround = use_synced(settings.surround, move |surround| {
            kept(Enhancements {
                surround,
                ..stored.clone()
            })
        });
        let surround_installed = use_hook(|| Enhancements::surround_responses().is_some());
        let outputs = match (live.feed.read().clone(), on_pipewire()) {
            (Feed::Loading, _) | (_, None) => return rect().into_element(),
            (Feed::Missing, _) => return unavailable(tr!("sound-unavailable")).into_element(),
            (_, Some(false)) => {
                return unavailable(tr!("sound-enhancements-unavailable")).into_element();
            }
            (Feed::Ready(devices), _) => devices.outputs,
        };
        let output = outputs.iter().find(|output| output.current).map(|output| {
            tr!(
                "device-and-type",
                device = output.label.clone(),
                kind = type_label(output.device_type)
            )
        });
        let apps = match playing.feed.read().clone() {
            Feed::Ready(apps) => apps,
            _ => Vec::new(),
        };
        let gain = |knob| Gain {
            knob,
            settings: settings.clone(),
        };
        let enhance = Row::toggle(tr!("enhance-sound"), enabled).symbol(Symbol::Waveform, PINK);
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
        let effects = Section::titled(tr!("effects"));
        let effects = match surround_installed {
            true => {
                effects.row(Row::toggle(tr!("surround"), surround).detail(tr!("surround-detail")))
            }
            false => effects,
        }
        .row(Row::new(tr!("ambience")).control(gain(Knob::Ambience)))
        .row(Row::new(tr!("clarity")).control(gain(Knob::Clarity)))
        .row(Row::toggle(tr!("night-mode"), night).detail(tr!("night-mode-detail")));
        let faders = HStack::new()
            .width(Size::fill())
            .main_align(Alignment::SpaceBetween)
            .child(scale())
            .child(gain(Knob::Preamp))
            .children((0..EQUALIZER_BANDS.len()).map(|band| gain(Knob::Band(band)).into_element()));
        let import = Import {
            settings: settings.clone(),
            refused,
        };
        let unchanged_since_refused = refused.read().as_ref() == Some(&settings);
        let imported = match (unchanged_since_refused, settings.filters_off_the_bands()) {
            (true, _) => Some(tr!("equalizer-import-refused").to_owned()),
            (false, 0) => None,
            (false, filters) => Some(tr!("equalizer-imported", count = filters)),
        };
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
            .row(Row::new("").control(trailing(vec![import.into_element(), reset.into_element()])));
        let equalizer = match imported {
            Some(imported) => equalizer.footer(imported),
            None => equalizer,
        };
        embedded(
            Form::new()
                .section(main)
                .section(tone)
                .section(equalizer)
                .section(effects)
                .section(per_app(apps, &outputs)),
        )
        .into_element()
    }
}
