use freya_core::prelude::{Bytes, Callback, State, WritableUtils};
use services::bus::{report, run};
use services::nm::{self, Link, Network, Nm, Security};
use zbus::zvariant::OwnedObjectPath;

use crate::localize::tr;
use crate::shared::base::apps::settings_pane;
use crate::shared::look::glyph::Glyph;
use crate::shared::status::menu::{Row, Trailing};

pub(crate) const BARS: [&[u8]; 3] = [
    include_bytes!("../../../../settings/src/symbols/wifi-1.svg"),
    include_bytes!("../../../../settings/src/symbols/wifi-2.svg"),
    include_bytes!("../../../../settings/src/symbols/wifi-3.svg"),
];
const IN_BAR: [&[u8]; 4] = [
    include_bytes!("symbols/bar-wifi-0.svg"),
    include_bytes!("symbols/bar-wifi-1.svg"),
    include_bytes!("symbols/bar-wifi-2.svg"),
    include_bytes!("symbols/bar-wifi-3.svg"),
];
const OFF: &[u8] = include_bytes!("symbols/bar-wifi-off.svg");

pub(crate) fn glyph(nm: &Nm) -> Glyph {
    match (&nm.current, nm.wifi_enabled) {
        (_, false) => Glyph::Bar(Bytes::from_static(OFF)),
        (Some(current), true) if current.link == Link::Connected => Glyph::Bar(Bytes::from_static(
            IN_BAR[usize::from(current.network.bars.min(3))],
        )),
        _ => Glyph::Bar(Bytes::from_static(IN_BAR[0])),
    }
}

pub(crate) fn bars(network: &Network) -> Glyph {
    Glyph::Svg(BARS[usize::from(network.bars.clamp(1, 3)) - 1])
}

pub(crate) fn rows(nm: &Nm, others_shown: State<bool>) -> Vec<Row> {
    let mut rows = vec![Row::Title {
        label: tr!("wifi").to_owned(),
        on: nm.wifi_enabled,
        toggle: Callback::new(|on: bool| {
            run(
                move |bus| nm::set_wifi_enabled(bus, on),
                report("Wi-Fi power"),
            )
        }),
    }];
    if !nm.wifi_enabled {
        rows.push(Row::Separator);
        rows.push(Row::action(tr!("wifi-settings"), || settings_pane("wifi")));
        return rows;
    }
    let joined = nm.current.as_ref().map(|current| &current.network.ssid);
    let (known, others): (Vec<&Network>, Vec<&Network>) = nm
        .networks
        .iter()
        .partition(|network| network.profile.is_some());
    if !known.is_empty() {
        rows.push(Row::Separator);
        rows.push(Row::Header(tr!("known-network").to_owned()));
        let mut known = known;
        known.sort_by_key(|network| Some(&network.ssid) != joined);
        rows.extend(known.into_iter().map(|network| {
            let profile = network.profile.clone().map(|path| path.to_string());
            let is_joined = Some(&network.ssid) == joined;
            network_row(network, is_joined, move || {
                if let Some(profile) = profile.clone().filter(|_| !is_joined) {
                    run(move |bus| nm::activate(bus, &profile), report("Wi-Fi join"));
                }
            })
        }));
    }
    let shown = *others_shown.read();
    rows.push(Row::Separator);
    rows.push(Row::Item {
        leading: None,
        label: tr!("other-networks").to_owned(),
        trailing: Trailing::Disclosure(shown),
        enabled: true,
        press: Callback::new(move |_| {
            let mut others_shown = others_shown;
            others_shown.set(!shown);
        }),
    });
    if shown {
        rows.extend(
            others
                .into_iter()
                .map(|network| other_row(network, nm.wifi.clone())),
        );
    }
    rows.push(Row::Separator);
    rows.push(Row::action(tr!("wifi-settings"), || settings_pane("wifi")));
    rows
}

fn other_row(network: &Network, device: Option<OwnedObjectPath>) -> Row {
    let wanted = network.clone();
    network_row(network, false, move || match &device {
        Some(device) if wanted.security != Security::Enterprise => {
            let request = nm::first_time(device.clone(), &wanted);
            run(move |bus| nm::join(bus, request), report("Wi-Fi join"));
        }
        _ => settings_pane("wifi"),
    })
}

fn network_row(network: &Network, joined: bool, press: impl Fn() + 'static) -> Row {
    Row::Item {
        leading: Some((bars(network), joined)),
        label: network.name.clone(),
        trailing: match network.locked() {
            true => Trailing::Lock,
            false => Trailing::None,
        },
        enabled: true,
        press: Callback::new(move |_| press()),
    }
}
