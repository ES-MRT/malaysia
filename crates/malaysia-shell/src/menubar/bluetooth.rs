use bk::symbol::Symbol;
use cursetools::bluez::{self, Bluetooth, Device};
use cursetools::bus::{report, run};
use freya_core::prelude::Callback;

use super::settings_pane;
use super::status::Glyph;
use super::status_menu::{Row, Trailing};
use crate::localize::tr;

const ICONS: [(&str, Glyph); 7] = [
    (
        "input-mouse",
        Glyph::Svg(include_bytes!("symbols/mouse.svg")),
    ),
    ("input-keyboard", Glyph::Symbol(Symbol::Keyboard)),
    ("input-tablet", Glyph::Symbol(Symbol::Pencil)),
    (
        "audio-headphones",
        Glyph::Svg(include_bytes!("symbols/headphones.svg")),
    ),
    (
        "audio-headset",
        Glyph::Svg(include_bytes!("symbols/headphones.svg")),
    ),
    ("audio", Glyph::Symbol(Symbol::SpeakerWave)),
    ("phone", Glyph::Symbol(Symbol::Phone)),
];

fn device_glyph(icon: &str) -> Glyph {
    ICONS
        .iter()
        .find(|(prefix, _)| icon.starts_with(prefix))
        .map_or(Glyph::Symbol(Symbol::Bluetooth), |(_, glyph)| glyph.clone())
}

pub(super) fn rows(bluetooth: &Bluetooth) -> Vec<Row> {
    let adapter = bluetooth
        .adapter
        .as_ref()
        .map(|path| path.to_string())
        .unwrap_or_default();
    let mut rows = vec![Row::Title {
        label: tr!("bluetooth").to_owned(),
        on: bluetooth.powered,
        toggle: Callback::new(move |on: bool| {
            let adapter = adapter.clone();
            run(
                move |bus| bluez::power(bus, &adapter, on),
                report("Bluetooth power"),
            )
        }),
    }];
    let paired: Vec<&Device> = bluetooth
        .devices
        .iter()
        .filter(|device| device.paired)
        .collect();
    if bluetooth.powered && !paired.is_empty() {
        rows.push(Row::Separator);
        rows.extend(paired.into_iter().map(device_row));
    }
    rows.push(Row::Separator);
    rows.push(Row::action(tr!("bluetooth-settings"), || {
        settings_pane("bluetooth")
    }));
    rows
}

fn device_row(device: &Device) -> Row {
    let (path, connected) = (device.path.to_string(), device.connected);
    Row::Item {
        leading: Some((device_glyph(&device.icon), connected)),
        label: device.name.clone(),
        trailing: match (connected, device.battery) {
            (true, Some(level)) => Trailing::Battery(level),
            _ => Trailing::None,
        },
        enabled: true,
        press: Callback::new(move |_| {
            let path = path.clone();
            run(
                move |bus| bluez::connect(bus, &path, !connected),
                report("Bluetooth connection"),
            )
        }),
    }
}
