use bk::choices::ChoiceCards;
use bk::prelude::*;
use config::{CLOCK_WEIGHTS, ClockTypeface};
use services::lock_clock::large_numerals;

use crate::controls::{choice_popup, keep, use_synced};
use crate::localize::tr;
use crate::lock_screen::{DOMAIN, use_settings};

const POPOVER: (f32, f32) = (468.0, 158.0);
const POPOVER_PADDING: f32 = 10.0;
const CARD_VEIL: f32 = 0.04;
const SEPARATOR_VEIL: f32 = 0.13;
const SAMPLE: (f32, f32) = (36.0, 36.0);
const SAMPLE_RADIUS: f32 = 4.0;
const SAMPLE_GAP: f32 = 37.0;
const SAMPLES_MARGIN: f32 = 4.0;
const SAMPLE_HEIGHT: f32 = 23.0;
const NO_CAPTION: Font = Font {
    size: 1,
    line_height: 1,
    line_pitch: 1,
    ..CAPTION
};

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

#[derive(PartialEq)]
struct ClockAppearance;

impl Component for ClockAppearance {
    fn render(&self) -> impl IntoElement {
        let settings = use_settings();
        let shown = choice_popup(
            tr!("clock-show-large"),
            [
                (true, tr!("clock-on-lock-screen")),
                (false, tr!("lock-never")),
            ],
            settings.show_large_clock,
            |shown| keep(DOMAIN, "show-large-clock", shown),
        );
        let chosen = ClockTypeface::ALL
            .iter()
            .position(|typeface| *typeface == settings.clock_typeface)
            .unwrap_or_default();
        let chosen = use_synced(chosen, |index: usize| {
            keep(DOMAIN, "clock-typeface", ClockTypeface::ALL[index].key())
        });
        let weight = use_synced(settings.clock_weight, |weight: f32| {
            keep(DOMAIN, "clock-weight", weight.round())
        });
        let samples = ClockTypeface::ALL.into_iter().fold(
            ChoiceCards::new(tr!("clock-typeface"), chosen).style(|style| ChoiceCardsStyle {
                card_size: SAMPLE,
                card_shape: Shape::RoundedRectangle {
                    radius: SAMPLE_RADIUS,
                    style: CornerStyle::Circular,
                },
                card_border: None,
                spacing: SAMPLE_GAP,
                caption_gap: 0.0,
                caption: StateValue::new(ShapeStyle::Color(Rgba::TRANSPARENT)),
                selected_caption: StateValue::new(ShapeStyle::Color(Rgba::TRANSPARENT)),
                caption_font: NO_CAPTION,
                selected_caption_font: NO_CAPTION,
                ..style
            }),
            |cards, typeface| {
                let sample = large_numerals(
                    "12",
                    typeface,
                    settings.clock_weight,
                    SAMPLE_HEIGHT,
                    Palette::current().label,
                );
                cards.option(name(typeface), rect().expanded().center().child(sample))
            },
        );
        Form::new()
            .style(|style| FormStyle {
                padding: [POPOVER_PADDING; 4],
                background: StateValue::new(veil(CARD_VEIL)),
                separator: veil(SEPARATOR_VEIL),
                ..style
            })
            .section(
                Section::new()
                    .row(Row::new(tr!("clock-show-large")).control(shown))
                    .child(
                        rect()
                            .width(Size::fill())
                            .padding((SAMPLES_MARGIN, 0.0))
                            .center()
                            .child(samples),
                    )
                    .row(
                        Row::new(tr!("clock-weight"))
                            .control(Slider::new(tr!("clock-weight"), weight).range(CLOCK_WEIGHTS)),
                    ),
            )
    }
}
