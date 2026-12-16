use bk::patterns::settings::Pane;
use bk::prelude::*;
use malaysia_config::{Displays, Offer, RefreshRate, offers};

use crate::controls::{BLUE, unavailable};
use crate::localize::tr;

const MILLIHERTZ: u32 = 1000;

pub fn pane() -> Pane {
    let stored = Displays::load();
    let offered = offers();
    let form = match offered.is_empty() {
        true => unavailable(tr!("displays-unavailable")),
        false => offered
            .into_iter()
            .fold(Form::new(), |form, (display, offer)| {
                let choices = choices(&offer);
                let chosen = stored
                    .refresh
                    .get(&display)
                    .and_then(|rate| choices.iter().position(|(known, _)| known == rate))
                    .unwrap_or_default();
                let scale = stored
                    .scale
                    .get(&display)
                    .copied()
                    .unwrap_or(offer.automatic_scale);
                let scales: Vec<f64> = offer.scales.iter().rev().copied().collect();
                form.section(
                    Section::titled(display.clone())
                        .row(Row::new(tr!("display-scale")).control(ScaleChoice {
                            display: display.clone(),
                            labels: scale_labels(&offer, &scales),
                            chosen: closest_position(&scales, scale),
                            scales,
                        }))
                        .row(Row::new(tr!("refresh-rate")).control(RefreshChoice {
                            display,
                            choices,
                            chosen,
                        })),
                )
            }),
    };
    Pane::new("displays", tr!("displays"), Symbol::SunMaxFill, BLUE, form)
}

fn choices(offer: &Offer) -> Vec<(RefreshRate, String)> {
    let fastest = offer
        .rates
        .first()
        .map_or(0, |rate| rate.div_ceil(MILLIHERTZ));
    let variable = offer.variable.then(|| {
        let label = match offer.variable_minimum {
            Some(minimum) => tr!(
                "refresh-variable-range",
                minimum = minimum,
                maximum = fastest
            ),
            None => tr!("refresh-variable").to_owned(),
        };
        (RefreshRate::Variable, label)
    });
    variable
        .into_iter()
        .chain(offer.rates.iter().map(|rate| {
            (
                RefreshRate::Millihertz(*rate),
                tr!("refresh-hertz", rate = hertz(*rate)),
            )
        }))
        .collect()
}

fn closest_position(scales: &[f64], scale: f64) -> usize {
    (0..scales.len())
        .min_by(|&a, &b| {
            (scales[a] - scale)
                .abs()
                .total_cmp(&(scales[b] - scale).abs())
        })
        .unwrap_or_default()
}

fn scale_labels(offer: &Offer, scales: &[f64]) -> Vec<String> {
    let last = scales.len().saturating_sub(1);
    scales
        .iter()
        .enumerate()
        .map(|(position, &scale)| {
            let width = (f64::from(offer.width) / scale).round() as i64;
            let height = (f64::from(offer.height) / scale).round() as i64;
            let size = tr!("scale-looks-like", width = width, height = height);
            let size = match position {
                0 if last > 0 => tr!("scale-larger-text", size = size),
                position if position == last && last > 0 => tr!("scale-more-space", size = size),
                _ => size,
            };
            match scale == offer.automatic_scale {
                true => tr!("scale-default", size = size),
                false => size,
            }
        })
        .collect()
}

fn hertz(millihertz: u32) -> String {
    format!("{:.2}", f64::from(millihertz) / f64::from(MILLIHERTZ))
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

#[derive(PartialEq)]
struct RefreshChoice {
    display: String,
    choices: Vec<(RefreshRate, String)>,
    chosen: usize,
}

impl Component for RefreshChoice {
    fn render(&self) -> impl IntoElement {
        let selection = use_state(|| self.chosen);
        let mut stored = use_state(|| self.chosen);
        let display = self.display.clone();
        let rates: Vec<RefreshRate> = self.choices.iter().map(|(rate, _)| *rate).collect();
        use_side_effect(move || {
            let chosen = *selection.read();
            if chosen != *stored.peek() {
                stored.set(chosen);
                if let Err(error) = Displays::store_refresh(&display, rates[chosen]) {
                    eprintln!("the refresh rate was not saved: {error}");
                }
            }
        });
        self.choices.iter().fold(
            PopUpButton::new(tr!("refresh-rate"), selection),
            |popup, (_, label)| popup.item(label.clone()),
        )
    }
}

#[derive(PartialEq)]
struct ScaleChoice {
    display: String,
    labels: Vec<String>,
    scales: Vec<f64>,
    chosen: usize,
}

impl Component for ScaleChoice {
    fn render(&self) -> impl IntoElement {
        let selection = use_state(|| self.chosen);
        let mut stored = use_state(|| self.chosen);
        let display = self.display.clone();
        let scales = self.scales.clone();
        use_side_effect(move || {
            let chosen = *selection.read();
            if chosen != *stored.peek() {
                stored.set(chosen);
                if let Err(error) = Displays::store_scale(&display, scales[chosen]) {
                    eprintln!("the scale was not saved: {error}");
                }
            }
        });
        self.labels.iter().fold(
            PopUpButton::new(tr!("display-scale"), selection),
            |popup, label| popup.item(label.clone()),
        )
    }
}
