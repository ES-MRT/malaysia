use std::f32::consts::TAU;

use bk::style::text;
use bk::symbol::{Image, TemplateRenderingMode};
use bk::theme::color;
use ctdesign::BODY;
use freya_core::prelude::*;
use malaysia_config::MenuBar;
use malaysia_design::{
    WIDGET_CLOCK_HOUR_HAND, WIDGET_CLOCK_MINUTE_HAND, WIDGET_CLOCK_NUMERAL_RING, WIDGET_PADDING,
    WIDGET_SMALL,
};
use torin::prelude::{Position, Size};

use super::Tones;
use crate::menubar::clock::{time, use_clock};

const DIAL: f32 = WIDGET_SMALL - 2.0 * WIDGET_PADDING;
const NUMERAL: f32 = BODY.line_height as f32 * 2.0;

fn around(turn: f32, reach: f32) -> (f32, f32) {
    let (sin, cos) = (turn * TAU).sin_cos();
    let radius = DIAL / 2.0;
    (radius + reach * radius * sin, radius - reach * radius * cos)
}

fn hands(hour: u32, minute: u32) -> String {
    let minutes = minute as f32 / 60.0;
    let hand = |turn: f32, [reach, width]: [f32; 2]| {
        let (x, y) = around(turn, reach);
        let (center, width) = (DIAL / 2.0, width * DIAL / 2.0);
        format!(
            r##"<path d="M{center} {center}L{x} {y}" stroke="#000" stroke-width="{width}" stroke-linecap="round"/>"##
        )
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {DIAL} {DIAL}">{}{}</svg>"#,
        hand((hour as f32 + minutes) / 12.0, WIDGET_CLOCK_HOUR_HAND),
        hand(minutes, WIDGET_CLOCK_MINUTE_HAND),
    )
}

#[derive(PartialEq)]
pub struct Clock {
    pub tones: Tones,
}

impl Component for Clock {
    fn render(&self) -> impl IntoElement {
        let tones = self.tones;
        let clock = use_clock();
        let shown = use_memo(move || {
            let (hour, minute) = clock.read().unwrap_or_default();
            let spoken = time(hour, minute, MenuBar::load().clock_24_hour);
            (spoken, hands(hour, minute))
        });
        let (spoken, hands) = shown.read().clone();
        let numerals = (1..=12).map(|numeral: u32| {
            let (x, y) = around(numeral as f32 / 12.0, WIDGET_CLOCK_NUMERAL_RING);
            rect()
                .position(
                    Position::new_absolute()
                        .left(x - NUMERAL / 2.0)
                        .top(y - NUMERAL / 2.0),
                )
                .width(Size::px(NUMERAL))
                .height(Size::px(NUMERAL))
                .center()
                .child(text(numeral.to_string(), BODY, tones.label).font_weight(600))
                .into_element()
        });
        rect()
            .a11y_role(AccessibilityRole::Label)
            .a11y_alt(spoken)
            .width(Size::px(DIAL))
            .height(Size::px(DIAL))
            .corner_radius(DIAL / 2.0)
            .background(color(tones.fill))
            .children(numerals)
            .child(
                rect()
                    .position(Position::new_absolute().left(0.0).top(0.0))
                    .child(
                        Image::data(hands.into_bytes())
                            .rendering_mode(TemplateRenderingMode::Template)
                            .color(tones.label)
                            .frame(DIAL, DIAL),
                    ),
            )
    }
}
