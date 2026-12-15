use bk::patterns::settings::Pane;
use bk::prelude::*;
use malaysia_config::{Displays, Offer, RefreshRate, offers};

use crate::controls::{BLUE, unavailable};
use crate::localize::tr;

const MILLIHERTZ: u32 = 1000;

pub fn pane() -> Pane {
    let stored = Displays::load().refresh;
    let offered = offers();
    let form = match offered.is_empty() {
        true => unavailable(tr!("displays-unavailable")),
        false => offered
            .into_iter()
            .fold(Form::new(), |form, (display, offer)| {
                let choices = choices(&offer);
                let chosen = stored
                    .get(&display)
                    .and_then(|rate| choices.iter().position(|(known, _)| known == rate))
                    .unwrap_or_default();
                form.section(Section::titled(display.clone()).row(
                    Row::new(tr!("refresh-rate")).control(RefreshChoice {
                        display,
                        choices,
                        chosen,
                    }),
                ))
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
