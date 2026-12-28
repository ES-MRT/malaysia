use bk::app::use_task;
use bk::choices::ChoiceCards;
use bk::prelude::*;
use config::{CLOCK_WEIGHTS, ClockTypeface, LockScreen};
use freya_engine::prelude::FontMgr;
use services::lock_clock::{Digits, large_numerals};
use services::marked_slider::{MarkedSlider, NO_CAPTION};

use crate::controls::{choice_popup, keep, use_synced};
use crate::localize::tr;
use crate::lock_fonts::{FontSheet, has_one_weight, own_digits, store_font};
use crate::lock_screen::{DOMAIN, use_settings};

const POPOVER: (f32, f32) = (468.0, 158.0);
const POPOVER_PADDING: f32 = 10.0;
const CARD_VEIL: f32 = 0.04;
const SEPARATOR_VEIL: f32 = 0.13;
const SAMPLE: (f32, f32) = (36.0, 36.0);
const SAMPLE_RADIUS: f32 = 4.0;
const SAMPLE_GAP: f32 = 37.0;
const SAMPLE_GAP_WITH_OWN: f32 = 26.0;
const SAMPLES_MARGIN: f32 = 4.0;
const SAMPLE_HEIGHT: f32 = 23.0;
const SAMPLE_TEXT: &str = "12";

#[derive(PartialEq)]
pub struct ClockButton;

impl Component for ClockButton {
    fn render(&self) -> impl IntoElement {
        let mut presented = use_state(|| false);
        rect()
            .child(
                Button::new(tr!("wallpaper-clock-appearance"))
                    .on_press(move |_| presented.set(true)),
            )
            .popover(presented, POPOVER, || ClockAppearance.into_element())
    }
}

fn name(typeface: ClockTypeface) -> &'static str {
    match typeface {
        ClockTypeface::Soft => tr!("clock-soft"),
        ClockTypeface::Rounded => tr!("clock-rounded"),
        ClockTypeface::Stencil => tr!("clock-stencil"),
        ClockTypeface::Serif => tr!("clock-serif"),
        ClockTypeface::Slab => tr!("clock-slab"),
        ClockTypeface::Rail => tr!("clock-rail"),
    }
}

fn veil(opacity: f32) -> ShapeStyle {
    ShapeStyle::Color(Rgba {
        a: opacity,
        ..Palette::current().label
    })
}

pub fn rows(section: Section, settings: &LockScreen, offers_own: bool) -> Section {
    let own_font = settings.shown_custom().clock_font;
    section
        .row(Row::new(tr!("clock-show-large")).control(ShowClock {
            shown: settings.show_large_clock,
        }))
        .child(Typefaces {
            chosen: settings.clock_typeface,
            weight: settings.clock_weight,
            own_font: own_font.clone(),
            offers_own,
            disabled: !settings.show_large_clock,
        })
        .row(Row::new(tr!("clock-weight")).control(Weight {
            weight: settings.clock_weight,
            typeface: settings.clock_typeface,
            own_font,
            disabled: !settings.show_large_clock,
        }))
}

#[derive(PartialEq)]
struct ShowClock {
    shown: bool,
}

impl Component for ShowClock {
    fn render(&self) -> impl IntoElement {
        choice_popup(
            tr!("clock-show-large"),
            [
                (true, tr!("clock-on-lock-screen")),
                (false, tr!("lock-never")),
            ],
            self.shown,
            |shown| keep(DOMAIN, "show-large-clock", shown),
        )
    }
}

#[derive(PartialEq)]
struct Typefaces {
    chosen: ClockTypeface,
    weight: f32,
    own_font: Option<String>,
    offers_own: bool,
    disabled: bool,
}

impl Typefaces {
    fn cards(&self, chosen: State<usize>) -> ChoiceCards {
        let gap = match self.offers_own {
            true => SAMPLE_GAP_WITH_OWN,
            false => SAMPLE_GAP,
        };
        let cards = ChoiceCards::new(tr!("clock-typeface"), chosen)
            .disabled(self.disabled)
            .style(move |style| ChoiceCardsStyle {
                card_size: SAMPLE,
                card_shape: Shape::RoundedRectangle {
                    radius: SAMPLE_RADIUS,
                    style: CornerStyle::Circular,
                },
                card_border: None,
                spacing: gap,
                caption_gap: 0.0,
                caption: StateValue::new(ShapeStyle::Color(Rgba::TRANSPARENT)),
                selected_caption: StateValue::new(ShapeStyle::Color(Rgba::TRANSPARENT)),
                caption_font: NO_CAPTION,
                selected_caption_font: NO_CAPTION,
                ..style
            });
        let label = Palette::current().label;
        let sample = |digits: Digits| {
            let drawn = large_numerals(SAMPLE_TEXT, &digits, SAMPLE_HEIGHT, label);
            rect().expanded().center().child(drawn)
        };
        let cards = ClockTypeface::ALL
            .into_iter()
            .fold(cards, |cards, typeface| {
                let digits = Digits {
                    own_font: None,
                    typeface,
                    weight: self.weight,
                    stretch: 1.0,
                };
                cards.option(name(typeface), sample(digits))
            });
        if !self.offers_own {
            return cards;
        }
        let own = match &self.own_font {
            Some(family) => sample(own_digits(family.clone(), self.weight)),
            None => rect()
                .expanded()
                .center()
                .child(Image::system(Symbol::Plus).font(BODY).color(label)),
        };
        cards.option(tr!("lock-font"), own)
    }
}

impl Component for Typefaces {
    fn render(&self) -> impl IntoElement {
        let open = use_state(|| false);
        let own_index = ClockTypeface::ALL.len();
        let typeface = ClockTypeface::ALL
            .iter()
            .position(|typeface| *typeface == self.chosen)
            .unwrap_or_default();
        let chosen = self.own_font.as_ref().map_or(typeface, |_| own_index);
        let chosen = use_synced(chosen, move |index: usize| {
            let Some(typeface) = ClockTypeface::ALL.get(index) else {
                let mut open = open;
                open.set(true);
                return Err(std::io::ErrorKind::NotFound.into());
            };
            store_font(None)?;
            keep(DOMAIN, "clock-typeface", typeface.key())
        });
        let own_font = self.own_font.clone().filter(|_| self.offers_own);
        let change = own_font.map(|family| {
            HStack::new()
                .width(Size::fill())
                .padding((SAMPLES_MARGIN, SPACE_3))
                .cross_align(Alignment::Center)
                .spacing(SPACE_2)
                .child(Text::new(tr!("lock-font")))
                .child(Spacer::new())
                .child(Text::new(family).foreground_style(ShapeStyle::Role(Role::SecondaryLabel)))
                .child(
                    Button::new(tr!("lock-font-change"))
                        .disabled(self.disabled)
                        .on_press(move |_| {
                            let mut open = open;
                            open.set(true)
                        }),
                )
        });
        let (family, weight) = (self.own_font.clone(), self.weight);
        rect()
            .width(Size::fill())
            .padding((SAMPLES_MARGIN, 0.0))
            .cross_align(Alignment::Center)
            .child(self.cards(chosen))
            .maybe_child(change)
            .sheet(open, move || {
                FontSheet {
                    chosen: family.clone(),
                    weight,
                    open,
                }
                .into_element()
            })
    }
}

#[derive(PartialEq)]
struct Weight {
    weight: f32,
    typeface: ClockTypeface,
    own_font: Option<String>,
    disabled: bool,
}

impl Component for Weight {
    fn render(&self) -> impl IntoElement {
        let weight = use_synced(self.weight, |weight: f32| {
            keep(DOMAIN, "clock-weight", weight.round())
        });
        let one_weight = use_task(self.own_font.clone(), false, |family| {
            family.is_some_and(|family| has_one_weight(&FontMgr::default(), &family))
        });
        let one_weight = match self.own_font {
            Some(_) => *one_weight.read(),
            None => self.typeface == ClockTypeface::Rail,
        };
        rect()
            .cross_align(Alignment::End)
            .child(MarkedSlider {
                label: tr!("clock-weight"),
                value: weight,
                range: CLOCK_WEIGHTS,
                default: LockScreen::default().clock_weight,
                disabled: self.disabled || one_weight,
            })
            .maybe_child(one_weight.then(|| crate::arrange::hint(tr!("lock-font-only-weight"))))
    }
}

#[derive(PartialEq)]
struct ClockAppearance;

impl Component for ClockAppearance {
    fn render(&self) -> impl IntoElement {
        Form::new()
            .style(|style| FormStyle {
                padding: [POPOVER_PADDING; 4],
                background: StateValue::new(veil(CARD_VEIL)),
                separator: veil(SEPARATOR_VEIL),
                ..style
            })
            .section(rows(Section::new(), &use_settings(), false))
    }
}
