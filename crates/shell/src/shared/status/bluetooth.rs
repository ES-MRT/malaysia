use bk::symbol::{Symbol, TemplateRenderingMode};
use freya_core::prelude::Callback;
use services::bluez::{self, Bluetooth, Device};
use services::bus::{report, run};

use crate::localize::tr;
use crate::shared::base::apps::settings_pane;
use crate::shared::look::glyph::Glyph;
use crate::shared::status::menu::{Row, Trailing};

fn device_glyph(device: &Device) -> Glyph {
    device
        .symbolic_icon()
        .map_or(Glyph::Symbol(Symbol::Bluetooth), |icon| {
            Glyph::Owned(icon, TemplateRenderingMode::Template)
        })
}

pub(crate) fn rows(bluetooth: &Bluetooth) -> Vec<Row> {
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
        leading: Some((device_glyph(device), connected)),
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
