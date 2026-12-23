use std::f64::consts::TAU;

use bk::style::text;
use bk::symbol::{Image, Symbol, TemplateRenderingMode};
use ctdesign::{BODY, HEADLINE, LARGE_TITLE, Rgba};
use cursetools::bus::{Feed, use_live};
use cursetools::power::{Supply, watch_supply};
use freya_core::prelude::*;
use malaysia_config::WidgetSize;
use malaysia_design::{MENUBAR_BATTERY_LOW, WIDGET_PADDING, WIDGET_RING, WIDGET_SMALL};
use torin::prelude::{Alignment, Content, Direction, Position, Size};

use super::Tones;
use crate::menubar::battery::source;

const FULL_TURN: f64 = 0.9999;

fn ring(share: f64, diameter: f32) -> String {
    let radius = f64::from(diameter - WIDGET_RING) / 2.0;
    let center = f64::from(diameter) / 2.0;
    let turn = share.clamp(0.0, FULL_TURN);
    let (sin, cos) = (turn * TAU).sin_cos();
    let (x, y) = (center + radius * sin, center - radius * cos);
    let top = center - radius;
    let large = u8::from(turn > 0.5);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {diameter} {diameter}"><path d="M{center} {top}A{radius} {radius} 0 {large} 1 {x} {y}" fill="none" stroke="#000" stroke-width="{WIDGET_RING}" stroke-linecap="round"/></svg>"##
    )
}

fn arc(share: f64, diameter: f32, ink: Rgba) -> Rect {
    rect()
        .position(Position::new_absolute().left(0.0).top(0.0))
        .child(
            Image::data(ring(share, diameter).into_bytes())
                .rendering_mode(TemplateRenderingMode::Template)
                .color(ink)
                .frame(diameter, diameter),
        )
}

#[derive(PartialEq)]
pub struct Battery {
    pub size: WidgetSize,
    pub tones: Tones,
}

impl Component for Battery {
    fn render(&self) -> impl IntoElement {
        let tones = self.tones;
        let supply = use_live::<Supply>();
        use_hook(|| supply.start(watch_supply));
        let supply = match &*supply.feed.read() {
            Feed::Ready(supply) => supply.clone(),
            _ => return rect(),
        };
        let Some(battery) = &supply.battery else {
            return rect();
        };
        let room = WIDGET_SMALL - 2.0 * WIDGET_PADDING;
        let diameter = match self.size {
            WidgetSize::Small => room / 2.0,
            WidgetSize::Medium => room,
        };
        let ink = match battery.percentage <= MENUBAR_BATTERY_LOW {
            true => tones.accent,
            false => tones.good,
        };
        let symbol = match supply.on_battery {
            true => Symbol::Battery,
            false => Symbol::Bolt,
        };
        let gauge = rect()
            .width(Size::px(diameter))
            .height(Size::px(diameter))
            .center()
            .child(arc(1.0, diameter, tones.fill))
            .child(arc(battery.percentage / 100.0, diameter, ink))
            .child(Image::system(symbol).font(HEADLINE).color(tones.label));
        let percent = text(
            format!("{:.0}%", battery.percentage),
            LARGE_TITLE,
            tones.label,
        );
        match self.size {
            WidgetSize::Small => rect()
                .expanded()
                .main_align(Alignment::SpaceBetween)
                .child(gauge)
                .child(percent),
            WidgetSize::Medium => rect()
                .expanded()
                .direction(Direction::Horizontal)
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .spacing(WIDGET_PADDING)
                .child(gauge)
                .child(
                    rect()
                        .width(Size::flex(1.0))
                        .child(percent)
                        .child(text(source(&supply), BODY, tones.secondary).max_lines(2)),
                ),
        }
    }
}
