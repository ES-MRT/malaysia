use std::ops::RangeInclusive;

use bk::prelude::*;
use malaysia_config::{BOOST, EFFECT_AMOUNT, EQUALIZER_GAIN, Enhancements};

const PERCENT_STEP: f32 = 5.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Knob {
    Bass,
    Treble,
    Preamp,
    Band(usize),
    Boost,
    Ambience,
    Clarity,
}

impl Knob {
    pub fn in_percent(self) -> bool {
        matches!(self, Knob::Boost | Knob::Ambience | Knob::Clarity)
    }

    fn range(self) -> RangeInclusive<f32> {
        match self {
            Knob::Boost => BOOST,
            Knob::Ambience | Knob::Clarity => EFFECT_AMOUNT,
            _ => EQUALIZER_GAIN,
        }
    }

    fn step_size(self) -> f32 {
        match self.in_percent() {
            true => PERCENT_STEP,
            false => 1.0,
        }
    }

    fn rest(self) -> f32 {
        match self {
            Knob::Boost => 100.0,
            _ => 0.0,
        }
    }

    pub fn step(self, gain: f32) -> f32 {
        (gain - self.range().start()) / self.step_size()
    }

    pub fn at(self, step: f32) -> f32 {
        self.range().start() + step * self.step_size()
    }

    pub fn gain(self, settings: &Enhancements) -> f32 {
        match self {
            Knob::Bass => settings.bass,
            Knob::Treble => settings.treble,
            Knob::Preamp => settings.preamp_gain(),
            Knob::Band(band) => settings.band_gains()[band],
            Knob::Boost => settings.boost,
            Knob::Ambience => settings.ambience,
            Knob::Clarity => settings.clarity,
        }
    }

    pub fn moved(self, settings: &Enhancements, gain: f32) -> Enhancements {
        let mut moved = settings.clone();
        match self {
            Knob::Bass => moved.bass = gain,
            Knob::Treble => moved.treble = gain,
            Knob::Preamp => return settings.with_preamp(gain),
            Knob::Band(band) => return settings.with_band(band, gain),
            Knob::Boost => moved.boost = gain,
            Knob::Ambience => moved.ambience = gain,
            Knob::Clarity => moved.clarity = gain,
        }
        moved
    }

    pub fn slider(self, label: impl Into<String>, step: State<f32>) -> Slider {
        let steps = self.step(*self.range().end()) as usize + 1;
        Slider::stepped(label.into(), steps, step).number_of_tick_marks(0)
    }

    pub fn fader(self, label: impl Into<String>, step: State<f32>, length: f32) -> Slider {
        self.slider(label, step).style(move |style| SliderStyle {
            axis: Axis::Vertical,
            width: length,
            fill: style.track.clone(),
            ..style
        })
    }

    pub fn use_rest_on_double_click(self, mut step: State<f32>, slider: Slider) -> Rect {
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
                    step.set(self.step(self.rest()));
                }
            })
            .child(slider)
    }
}

pub fn decibels(gain: f32) -> String {
    match gain == 0.0 {
        true => "0".to_owned(),
        false => format!("{gain:+}").replace('-', "−"),
    }
}
