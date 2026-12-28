use std::f64::consts::TAU;

use bk::style::text;
use bk::symbol::{Image, Symbol, TemplateRenderingMode};
use config::WidgetSize;
use ctdesign::{BODY, HAIRLINE, Rgba, TITLE_3};
use design::{
    MENUBAR_BATTERY_LOW, WIDGET_BATTERY_SYMBOL, WIDGET_CHARGE, WIDGET_INSET, WIDGET_LIST_GAP,
    WIDGET_PADDING, WIDGET_RING, WIDGET_SMALL,
};
use freya_core::prelude::*;
use services::bus::{Feed, Live, use_live};
use services::power::{Device, DeviceKind, watch_devices};
use torin::prelude::{Alignment, Content, Direction, Position, Size};

use super::cards::separator;
use super::{Tones, strip};
use crate::localize::tr;

const FULL_TURN: f64 = 0.9999;
const SLOTS: usize = 4;
const ROWS: usize = 6;
const DIAMETER: f32 = (WIDGET_SMALL - 3.0 * WIDGET_INSET) / 2.0;
const COLUMN: f32 = DIAMETER * 0.4;
const BOLT: f32 = 2.5 * WIDGET_RING;

pub(super) fn curve(center: f64, radius: f64, from: f64, sweep: f64) -> String {
    let sweep = sweep.clamp(0.0, FULL_TURN);
    let [(left, top), (x, y)] = [from, from + sweep].map(|turn| {
        let (sin, cos) = (turn * TAU).sin_cos();
        (center + radius * sin, center - radius * cos)
    });
    let large = u8::from(sweep > 0.5);
    format!("M{left} {top}A{radius} {radius} 0 {large} 1 {x} {y}")
}

fn ring(share: f64) -> String {
    let radius = f64::from(DIAMETER - WIDGET_RING) / 2.0;
    let path = curve(f64::from(DIAMETER) / 2.0, radius, 0.0, share);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {DIAMETER} {DIAMETER}"><path d="{path}" fill="none" stroke="#000" stroke-width="{WIDGET_RING}" stroke-linecap="round"/></svg>"##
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

pub(super) fn use_devices() -> Live<Vec<Device>> {
    let devices = use_live();
    use_hook(|| devices.start(watch_devices));
    devices
}

pub(super) fn drawn(kind: DeviceKind, side: f32, ink: Rgba) -> Image {
    let symbol = match kind {
        DeviceKind::Computer => Symbol::LaptopComputer,
        DeviceKind::Headphones => Symbol::Headphones,
        DeviceKind::Keyboard => Symbol::KeyboardFill,
        DeviceKind::Mouse => Symbol::ComputerMouseFill,
        DeviceKind::Phone => Symbol::Iphone,
        DeviceKind::Other => Symbol::Battery,
    };
    Image::system(symbol).size(side).color(ink)
}

pub(super) fn percent(device: &Device) -> String {
    format!("{:.0}%", device.percentage)
}

pub(super) fn name(device: &Device) -> String {
    match device.kind {
        DeviceKind::Computer => tr!("widget-battery-computer").to_owned(),
        _ if device.name.is_empty() => tr!("battery").to_owned(),
        _ => device.name.clone(),
    }
}

fn level_ink(device: &Device, tones: Tones) -> Rgba {
    match device.percentage <= MENUBAR_BATTERY_LOW && !device.charging {
        true => tones.accent,
        false => tones.good,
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
    let [_, large] = WIDGET_BATTERY_SYMBOL;
    gauge
        .a11y_role(AccessibilityRole::Label)
        .a11y_alt(format!("{}, {}", name(device), percent(device)))
        .child(arc(device.percentage / 100.0, level_ink(device, tones)))
        .child(drawn(device.kind, large, tones.label))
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

fn charge(device: &Device, tones: Tones) -> Rect {
    let [width, height] = WIDGET_CHARGE;
    let shell = width - 2.0 * HAIRLINE;
    let shapes = format!(
        r#"<rect x="0.5" y="0.5" width="{}" height="{}" rx="2.5" fill="none" stroke="black"/><path d="M{} {}V{}" stroke="black" stroke-linecap="round"/>"#,
        shell - 1.0,
        height - 1.0,
        width - 0.7,
        height * 0.4,
        height * 0.6,
    );
    let filled = device.percentage as f32 / 100.0 * (shell - 4.0);
    let level = format!(
        r#"<rect x="2" y="2" width="{filled}" height="{}" rx="1"/>"#,
        height - 4.0
    );
    let over = Position::new_absolute().left(0.0).top(0.0);
    rect()
        .width(Size::px(width))
        .height(Size::px(height))
        .child(strip(&shapes, (width, height), tones.secondary))
        .child(strip(&level, (width, height), level_ink(device, tones)).position(over))
}

fn listed(index: usize, device: Option<&Device>, tones: Tones) -> Element {
    let [small, _] = WIDGET_BATTERY_SYMBOL;
    let symbol = rect().width(Size::px(COLUMN)).center();
    let row = rect()
        .width(Size::flex(1.0))
        .height(Size::fill())
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(WIDGET_LIST_GAP)
        .maybe_child(
            (index > 0)
                .then(|| separator(tones).position(Position::new_absolute().top(0.0).left(0.0))),
        );
    let (symbol, row) = match device {
        None => (symbol, row),
        Some(device) => (
            symbol.child(drawn(device.kind, small, tones.label)),
            row.child(
                text(name(device), BODY, tones.label)
                    .width(Size::flex(1.0))
                    .text_overflow(TextOverflow::Ellipsis),
            )
            .child(text(percent(device), BODY, tones.secondary))
            .maybe_child(device.charging.then(|| {
                Image::system(Symbol::Bolt)
                    .size(BODY.size as f32)
                    .color(tones.good)
            }))
            .child(charge(device, tones))
            .child(rect().width(Size::px(WIDGET_PADDING - WIDGET_LIST_GAP))),
        ),
    };
    rect()
        .width(Size::fill())
        .height(Size::flex(1.0))
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .padding((0.0, 0.0, 0.0, WIDGET_INSET))
        .spacing(WIDGET_INSET)
        .child(symbol)
        .child(row)
        .into_element()
}

#[derive(PartialEq)]
pub struct Battery {
    pub size: WidgetSize,
    pub tones: Tones,
}

impl Component for Battery {
    fn render(&self) -> impl IntoElement {
        let tones = self.tones;
        let devices = use_devices();
        let feed = devices.feed.read();
        let devices: &[Device] = match &*feed {
            Feed::Ready(devices) => devices,
            _ => &[],
        };
        let slots = (0..SLOTS).map(|slot| devices.get(slot));
        match self.size {
            WidgetSize::Circle | WidgetSize::Rectangle | WidgetSize::Small => rect()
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
                .content(Content::flex())
                .children((0..ROWS).map(|index| listed(index, devices.get(index), tones))),
        }
    }
}
