use std::collections::BTreeMap;

use bk::choices::ChoiceCards;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use ctdesign::SETTINGS;
use malaysia_config::{Displays, Offer, RefreshRate, offers};

use crate::arrange::{DisplayStrip, Screen};
use crate::controls::{BLUE, unavailable};
use crate::localize::tr;

const MILLIHERTZ: u32 = 1000;
const THUMBNAILS: usize = 5;

pub fn pane() -> Pane {
    let stored = Displays::load();
    let offered = offers();
    let form = match offered.is_empty() {
        true => unavailable(tr!("displays-unavailable")),
        false => offered.iter().fold(
            Form::new().section(Section::new().header(DisplayStrip {
                screens: screens(&stored, &offered),
            })),
            |form, (display, offer)| {
                let choices = choices(offer);
                let chosen = stored
                    .refresh_of(&offer.identity, display)
                    .and_then(|rate| choices.iter().position(|(known, _)| *known == rate))
                    .unwrap_or_default();
                let scale = stored
                    .scale_of(&offer.identity, display)
                    .unwrap_or(offer.automatic_scale);
                let scales: Vec<f64> = offer.scales.iter().rev().copied().collect();
                let size = stored
                    .mode_of(&offer.identity, display)
                    .unwrap_or((offer.width, offer.height));
                form.section(
                    Section::titled(display.clone())
                        .row(
                            Row::new(tr!("display-scale"))
                                .stacked()
                                .control(Resolution {
                                    display: offer.identity.clone(),
                                    labels: scale_labels(offer, &scales),
                                    captions: scale_captions(offer, &scales),
                                    chosen: closest_position(&scales, scale),
                                    automatic: closest_position(&scales, offer.automatic_scale),
                                    aspect: offer.width as f32 / offer.height.max(1) as f32,
                                    scales,
                                    sizes: offer.sizes.clone(),
                                    size: offer
                                        .sizes
                                        .iter()
                                        .position(|known| *known == size)
                                        .unwrap_or_default(),
                                }),
                        )
                        .row(Row::new(tr!("refresh-rate")).control(RefreshChoice {
                            display: offer.identity.clone(),
                            choices,
                            chosen,
                        })),
                )
            },
        ),
    };
    Pane::new("displays", tr!("displays"), Symbol::SunMaxFill, BLUE, form)
}

fn screens(stored: &Displays, offered: &BTreeMap<String, Offer>) -> Vec<Screen> {
    let mut screens: Vec<Screen> = offered
        .iter()
        .map(|(display, offer)| {
            let scale = stored
                .scale_of(&offer.identity, display)
                .unwrap_or(offer.automatic_scale);
            let logical = |length: i32| (f64::from(length) / scale).round() as i32;
            Screen {
                name: display.clone(),
                identity: offer.identity.clone(),
                size: (logical(offer.width), logical(offer.height)),
                at: offer.at,
                main: offer.main,
            }
        })
        .collect();
    screens.sort_by_key(|screen| screen.at);
    screens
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

fn scale_captions(offer: &Offer, scales: &[f64]) -> Vec<String> {
    let last = scales.len().saturating_sub(1);
    (0..scales.len())
        .map(|position| match position {
            _ if scales[position] == offer.automatic_scale => {
                tr!("scale-caption-default").to_owned()
            }
            0 if last > 0 => tr!("scale-caption-larger-text").to_owned(),
            position if position == last && last > 0 => tr!("scale-caption-more-space").to_owned(),
            _ => String::new(),
        })
        .collect()
}

fn thumbnail_positions(count: usize, automatic: usize) -> Vec<usize> {
    if count <= THUMBNAILS {
        return (0..count).collect();
    }
    let mut positions: Vec<usize> = (0..THUMBNAILS)
        .map(|step| step * (count - 1) / (THUMBNAILS - 1))
        .collect();
    let nearest = (0..THUMBNAILS)
        .min_by_key(|&step| positions[step].abs_diff(automatic))
        .unwrap_or_default();
    positions[nearest] = automatic;
    positions
}

fn use_saved(chosen: usize, save: impl Fn(usize) + 'static) -> State<usize> {
    let selection = use_state(|| chosen);
    let mut stored = use_state(|| chosen);
    use_side_effect(move || {
        let chosen = *selection.read();
        if chosen != *stored.peek() {
            stored.set(chosen);
            save(chosen);
        }
    });
    selection
}

fn report(what: &str, result: std::io::Result<()>) {
    if let Err(error) = result {
        eprintln!("{what} was not saved: {error}");
    }
}

#[derive(PartialEq)]
struct RefreshChoice {
    display: String,
    choices: Vec<(RefreshRate, String)>,
    chosen: usize,
}

impl Component for RefreshChoice {
    fn render(&self) -> impl IntoElement {
        let display = self.display.clone();
        let rates: Vec<RefreshRate> = self.choices.iter().map(|(rate, _)| *rate).collect();
        let selection = use_saved(self.chosen, move |chosen| {
            report(
                "the refresh rate",
                Displays::store_refresh(&display, rates[chosen]),
            );
        });
        self.choices.iter().fold(
            PopUpButton::new(tr!("refresh-rate"), selection),
            |popup, (_, label)| popup.item(label.clone()),
        )
    }
}

#[derive(PartialEq)]
struct Resolution {
    display: String,
    labels: Vec<String>,
    captions: Vec<String>,
    scales: Vec<f64>,
    chosen: usize,
    automatic: usize,
    aspect: f32,
    sizes: Vec<(i32, i32)>,
    size: usize,
}

impl Component for Resolution {
    fn render(&self) -> impl IntoElement {
        let current = use_state(|| self.chosen);
        let all = use_state(|| false);
        let picker = |cards: bool, shown: Vec<usize>| ScalePicker {
            display: self.display.clone(),
            scales: self.scales.clone(),
            labels: self.labels.clone(),
            captions: self.captions.clone(),
            aspect: self.aspect,
            shown,
            cards,
            current,
        };
        let body = match *all.read() {
            false => {
                picker(true, thumbnail_positions(self.scales.len(), self.automatic)).into_element()
            }
            true => VStack::new()
                .spacing(SETTINGS.card_gap as f32)
                .child(picker(false, (0..self.scales.len()).collect()))
                .child(ModeChoice {
                    display: self.display.clone(),
                    sizes: self.sizes.clone(),
                    chosen: self.size,
                })
                .into_element(),
        };
        VStack::new()
            .spacing(SETTINGS.card_gap as f32)
            .child(body)
            .child(
                HStack::new()
                    .spacing(SETTINGS.card_gap as f32)
                    .cross_align(Alignment::Center)
                    .child(Switch::new(tr!("show-all-resolutions"), all).size(ControlSize::Mini))
                    .child(Text::new(tr!("show-all-resolutions"))),
            )
    }
}

#[derive(PartialEq)]
struct ScalePicker {
    display: String,
    scales: Vec<f64>,
    labels: Vec<String>,
    captions: Vec<String>,
    aspect: f32,
    shown: Vec<usize>,
    cards: bool,
    current: State<usize>,
}

impl Component for ScalePicker {
    fn render(&self) -> impl IntoElement {
        let current = self.current;
        let shown = self.shown.clone();
        let start = shown
            .iter()
            .position(|position| *position == *current.peek())
            .unwrap_or_default();
        let display = self.display.clone();
        let scales = self.scales.clone();
        let selection = use_saved(start, move |index| {
            let mut current = current;
            current.set(shown[index]);
            report(
                "the scale",
                Displays::store_scale(&display, scales[shown[index]]),
            );
        });
        let largest = self.scales.first().copied().unwrap_or(1.0);
        match self.cards {
            true => self
                .shown
                .iter()
                .fold(
                    ChoiceCards::new(tr!("display-scale"), selection),
                    |cards, &position| {
                        let fraction = (self.scales[position] / largest) as f32 / 2.0;
                        cards.option(
                            self.captions[position].clone(),
                            preview(self.aspect, fraction),
                        )
                    },
                )
                .into_element(),
            false => self
                .shown
                .iter()
                .fold(
                    PopUpButton::new(tr!("display-scale"), selection),
                    |popup, &position| popup.item(self.labels[position].clone()),
                )
                .into_element(),
        }
    }
}

fn preview(aspect: f32, fraction: f32) -> Rect {
    let width = SETTINGS.card_width as f32;
    let height = width / aspect;
    rect()
        .width(Size::px(width))
        .height(Size::px(height))
        .corner_radius(SETTINGS.card_radius as f32)
        .main_align(Alignment::Center)
        .cross_align(Alignment::Center)
        .background_style(ShapeStyle::Role(Role::SelectedContent))
        .child(
            rect()
                .width(Size::px(width * fraction))
                .height(Size::px(height * fraction))
                .corner_radius(SETTINGS.card_radius as f32 * fraction)
                .background_style(ShapeStyle::Role(Role::WindowBackground)),
        )
}

#[derive(PartialEq)]
struct ModeChoice {
    display: String,
    sizes: Vec<(i32, i32)>,
    chosen: usize,
}

impl Component for ModeChoice {
    fn render(&self) -> impl IntoElement {
        let display = self.display.clone();
        let sizes = self.sizes.clone();
        let selection = use_saved(self.chosen, move |chosen| {
            report(
                "the resolution",
                Displays::store_mode(&display, sizes[chosen]),
            );
        });
        self.sizes.iter().fold(
            PopUpButton::new(tr!("display-mode"), selection),
            |popup, (width, height)| {
                popup.item(tr!("display-mode-size", width = width, height = height))
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_thumbnails_spread_from_larger_text_to_more_space_and_always_show_the_default() {
        assert_eq!(thumbnail_positions(3, 1), [0, 1, 2]);
        assert_eq!(thumbnail_positions(9, 2), [0, 2, 4, 6, 8]);
        assert_eq!(thumbnail_positions(9, 3), [0, 3, 4, 6, 8]);
    }
}
