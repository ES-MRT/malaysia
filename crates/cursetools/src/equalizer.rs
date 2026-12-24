use bk::prelude::*;
use malaysia_config::{EQUALIZER_GAIN, Enhancements};

#[derive(Clone, Copy, PartialEq)]
pub enum Knob {
    Bass,
    Treble,
    Preamp,
    Band(usize),
}

impl Knob {
    pub fn gain(self, settings: &Enhancements) -> f32 {
        match self {
            Knob::Bass => settings.bass,
            Knob::Treble => settings.treble,
            Knob::Preamp => settings.preamp_gain(),
            Knob::Band(band) => settings.band_gains()[band],
        }
    }

    pub fn moved(self, settings: &Enhancements, gain: f32) -> Enhancements {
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
}

pub fn decibels(gain: f32) -> String {
    match gain == 0.0 {
        true => "0".to_owned(),
        false => format!("{gain:+}").replace('-', "−"),
    }
}

pub fn gain_slider(label: impl Into<String>, step: State<f32>) -> Slider {
    let steps = (EQUALIZER_GAIN.end() - EQUALIZER_GAIN.start()) as usize + 1;
    Slider::stepped(label.into(), steps, step).number_of_tick_marks(0)
}

pub fn fader(label: impl Into<String>, step: State<f32>, length: f32) -> Slider {
    gain_slider(label, step).style(move |style| SliderStyle {
        axis: Axis::Vertical,
        width: length,
        fill: style.track.clone(),
        ..style
    })
}

pub fn use_zero_on_double_click(mut step: State<f32>, slider: Slider) -> Rect {
    let mut returning = use_state(|| false);
    rect()
        .on_mouse_down(move |event: Event<MouseEventData>| {
            if EventsCombos::<()>::pressed(event.global_location).is_double() {
                returning.set(true);
            }
        })
        .on_global_pointer_up(move |_| {
            if returning() {
                returning.set(false);
                step.set(-EQUALIZER_GAIN.start());
            }
        })
        .child(slider)
}
