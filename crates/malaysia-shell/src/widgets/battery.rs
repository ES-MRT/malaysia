use std::f64::consts::TAU;

use bk::style::text;
use bk::symbol::{Image, Symbol, TemplateRenderingMode};
use ctdesign::{BODY, CAPTION, Rgba, TITLE_3};
use cursetools::bus::{Feed, use_live};
use cursetools::power::{Device, DeviceKind, watch_devices};
use freya_core::prelude::*;
use malaysia_config::WidgetSize;
use malaysia_design::{MENUBAR_BATTERY_LOW, WIDGET_INSET, WIDGET_RING, WIDGET_SMALL};
use torin::prelude::{Alignment, Content, Direction, Position, Size};

use super::Tones;
use crate::localize::tr;

const FULL_TURN: f64 = 0.9999;
const SLOTS: usize = 4;
const DIAMETER: f32 = (WIDGET_SMALL - 3.0 * WIDGET_INSET) / 2.0;
const SYMBOL: f32 = DIAMETER * 0.42;
const BOLT: f32 = 2.5 * WIDGET_RING;

fn ring(share: f64) -> String {
    let radius = f64::from(DIAMETER - WIDGET_RING) / 2.0;
    let center = f64::from(DIAMETER) / 2.0;
    let turn = share.clamp(0.0, FULL_TURN);
    let (sin, cos) = (turn * TAU).sin_cos();
    let (x, y) = (center + radius * sin, center - radius * cos);
    let top = center - radius;
    let large = u8::from(turn > 0.5);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {DIAMETER} {DIAMETER}"><path d="M{center} {top}A{radius} {radius} 0 {large} 1 {x} {y}" fill="none" stroke="#000" stroke-width="{WIDGET_RING}" stroke-linecap="round"/></svg>"##
    )
}

fn arc(share: f64, ink: Rgba) -> Rect {
    rect()
        .position(Position::new_absolute().left(0.0).top(0.0))
        .child(
            Image::data(ring(share).into_bytes())
                .rendering_mode(TemplateRenderingMode::Template)
                .color(ink)
                .frame(DIAMETER, DIAMETER),
        )
}

fn drawn(kind: DeviceKind, ink: Rgba) -> Image {
    let own = |svg: &'static [u8]| {
        Image::data(svg)
            .rendering_mode(TemplateRenderingMode::Template)
            .frame(SYMBOL, SYMBOL)
    };
    match kind {
        DeviceKind::Computer => own(include_bytes!("symbols/laptop.svg")),
        DeviceKind::Mouse => own(include_bytes!("symbols/mouse.svg")),
        DeviceKind::Headphones => own(include_bytes!("symbols/headphones.svg")),
        DeviceKind::Keyboard => Image::system(Symbol::Keyboard).size(SYMBOL),
        DeviceKind::Phone => Image::system(Symbol::Iphone).size(SYMBOL),
        DeviceKind::Other => Image::system(Symbol::Battery).size(SYMBOL),
    }
    .color(ink)
}

fn percent(device: &Device) -> String {
    format!("{:.0}%", device.percentage)
}

fn name(device: &Device) -> String {
    match device.kind {
        DeviceKind::Computer => tr!("widget-battery-computer").to_owned(),
        _ if device.name.is_empty() => tr!("battery").to_owned(),
        _ => device.name.clone(),
    }
}

fn gauge(device: Option<&Device>, tones: Tones) -> Rect {
    let gauge = rect()
        .width(Size::px(DIAMETER))
        .height(Size::px(DIAMETER))
        .center()
        .child(arc(1.0, tones.fill));
    let Some(device) = device else {
        return gauge;
    };
    let ink = match device.percentage <= MENUBAR_BATTERY_LOW && !device.charging {
        true => tones.accent,
        false => tones.good,
    };
    gauge
        .a11y_role(AccessibilityRole::Label)
        .a11y_alt(format!("{}, {}", name(device), percent(device)))
        .child(arc(device.percentage / 100.0, ink))
        .child(drawn(device.kind, tones.label))
        .maybe_child(device.charging.then(|| {
            rect()
                .position(
                    Position::new_absolute()
                        .left((DIAMETER - BOLT) / 2.0)
                        .top((WIDGET_RING - BOLT) / 2.0),
                )
                .width(Size::px(BOLT))
                .height(Size::px(BOLT))
                .center()
                .child(Image::system(Symbol::Bolt).size(BOLT).color(tones.label))
        }))
}

#[derive(PartialEq)]
pub struct Battery {
    pub size: WidgetSize,
    pub tones: Tones,
}

impl Component for Battery {
    fn render(&self) -> impl IntoElement {
        let tones = self.tones;
        let devices = use_live::<Vec<Device>>();
        use_hook(|| devices.start(watch_devices));
        let feed = devices.feed.read();
        let devices: &[Device] = match &*feed {
            Feed::Ready(devices) => devices,
            _ => &[],
        };
        let slots = (0..SLOTS).map(|slot| devices.get(slot));
        match self.size {
            WidgetSize::Small => rect()
                .expanded()
                .direction(Direction::Horizontal)
                .content(Content::wrap_spacing(WIDGET_INSET))
                .spacing(WIDGET_INSET)
                .children(slots.map(|device| gauge(device, tones).into_element())),
            WidgetSize::Medium => rect()
                .expanded()
                .direction(Direction::Horizontal)
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .children(slots.map(|device| {
                    let charge = device.map(percent).unwrap_or_default();
                    rect()
                        .width(Size::flex(1.0))
                        .cross_align(Alignment::Center)
                        .spacing(WIDGET_INSET)
                        .child(gauge(device, tones))
                        .child(text(charge, TITLE_3, tones.label))
                        .into_element()
                })),
            WidgetSize::Large | WidgetSize::ExtraLarge => rect()
                .expanded()
                .main_align(Alignment::SpaceBetween)
                .children(slots.map(|device| {
                    rect()
                        .width(Size::fill())
                        .direction(Direction::Horizontal)
                        .content(Content::flex())
                        .cross_align(Alignment::Center)
                        .spacing(WIDGET_INSET)
                        .child(gauge(device, tones))
                        .maybe_child(device.map(|device| {
                            rect()
                                .width(Size::flex(1.0))
                                .child(
                                    text(name(device), BODY, tones.label)
                                        .width(Size::fill())
                                        .text_overflow(TextOverflow::Ellipsis),
                                )
                                .maybe_child(device.charging.then(|| {
                                    text(tr!("widget-battery-charging"), CAPTION, tones.secondary)
                                }))
                        }))
                        .maybe_child(
                            device.map(|device| text(percent(device), TITLE_3, tones.label)),
                        )
                        .into_element()
                })),
        }
    }
}
