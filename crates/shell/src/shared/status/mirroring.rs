use bk::symbol::Symbol;
use freya_core::prelude::*;
use services::bus::{report, run_on, session};
use services::ferricast::{self, Mirroring};

use crate::localize::tr;
use crate::shared::base::apps::settings_pane;
use crate::shared::look::glyph::Glyph;
use crate::shared::status::menu::{Row, Trailing};

const ACTION: &str = "Screen Mirroring";

pub(crate) fn rows(mirroring: &Mirroring) -> Vec<Row> {
    let mut rows = vec![Row::Heading(
        tr!("cc-screen-mirroring").to_owned(),
        tr!("mirroring-searching").to_owned(),
    )];
    rows.extend(mirroring.devices.iter().map(|device| {
        let (id, sending, mirroring) = (device.id.clone(), device.sending, mirroring.clone());
        item(
            Symbol::Tv,
            &device.name,
            &device.protocol,
            sending,
            move || {
                let (id, mirroring) = (id.clone(), mirroring.clone());
                run_on(
                    session,
                    move |bus| match sending {
                        true => ferricast::stop(bus, &id),
                        false => ferricast::send(bus, &id, &mirroring),
                    },
                    report(ACTION),
                );
            },
        )
    }));
    if mirroring.devices.is_empty() {
        rows.push(Row::Item {
            leading: None,
            label: tr!("mirroring-no-devices").to_owned(),
            trailing: Trailing::None,
            enabled: false,
            press: Callback::new(|()| ()),
        });
    }
    rows.push(Row::Separator);
    rows.push(Row::Title {
        label: tr!("mirroring-receive").to_owned(),
        on: mirroring.receives,
        toggle: Callback::new(|on: bool| {
            run_on(
                session,
                move |bus| ferricast::set(bus, "Advertising", on),
                report(ACTION),
            )
        }),
    });
    rows.extend(mirroring.sessions.iter().map(|sender| {
        let id = sender.id.clone();
        item(
            Symbol::RectangleOnRectangle,
            &sender.name,
            &sender.protocol,
            true,
            move || {
                let id = id.clone();
                run_on(session, move |bus| ferricast::end(bus, &id), report(ACTION));
            },
        )
    }));
    rows.push(Row::Separator);
    rows.push(Row::action(tr!("mirroring-settings"), || {
        settings_pane("screen-mirroring")
    }));
    rows
}

fn item(symbol: Symbol, name: &str, protocol: &str, lit: bool, press: impl Fn() + 'static) -> Row {
    Row::Item {
        leading: Some((Glyph::Symbol(symbol), lit)),
        label: match protocol {
            "" => name.to_owned(),
            protocol => format!("{name} · {protocol}"),
        },
        trailing: Trailing::None,
        enabled: true,
        press: Callback::new(move |()| press()),
    }
}
