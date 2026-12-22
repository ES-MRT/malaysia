use cursetools::bus::{report, run};
use cursetools::nm::{self, Link, Network, Nm};
use freya_core::prelude::{Bytes, Callback, State, WritableUtils};

use super::settings_pane;
use super::status::Glyph;
use super::status_menu::{Row, Trailing};
use crate::localize::tr;

pub(crate) const BARS: [&[u8]; 3] = [
    include_bytes!("../../../malaysia-settings/src/symbols/wifi-1.svg"),
    include_bytes!("../../../malaysia-settings/src/symbols/wifi-2.svg"),
    include_bytes!("../../../malaysia-settings/src/symbols/wifi-3.svg"),
];
const IN_BAR: [&[u8]; 4] = [
    include_bytes!("symbols/bar-wifi-0.svg"),
    include_bytes!("symbols/bar-wifi-1.svg"),
    include_bytes!("symbols/bar-wifi-2.svg"),
    include_bytes!("symbols/bar-wifi-3.svg"),
];
const OFF: &[u8] = include_bytes!("symbols/bar-wifi-off.svg");

pub(super) fn glyph(nm: &Nm) -> Glyph {
    match (&nm.current, nm.wifi_enabled) {
        (_, false) => Glyph::Bar(Bytes::from_static(OFF)),
        (Some(current), true) if current.link == Link::Connected => Glyph::Bar(Bytes::from_static(
            IN_BAR[usize::from(current.network.bars.min(3))],
        )),
        _ => Glyph::Bar(Bytes::from_static(IN_BAR[0])),
    }
}

pub(super) fn bars(network: &Network) -> Glyph {
    Glyph::Svg(BARS[usize::from(network.bars.clamp(1, 3)) - 1])
}

pub(super) fn rows(nm: &Nm, others_shown: State<bool>) -> Vec<Row> {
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
                .map(|network| network_row(network, false, || settings_pane("wifi"))),
        );
    }
    rows.push(Row::Separator);
    rows.push(Row::action(tr!("wifi-settings"), || settings_pane("wifi")));
    rows
}

fn network_row(network: &Network, joined: bool, press: impl Fn() + 'static) -> Row {
    Row::Item {
        leading: Some((bars(network), joined)),
        label: network.name.clone(),
        trailing: match network.locked {
            true => Trailing::Lock,
            false => Trailing::None,
        },
        enabled: true,
        press: Callback::new(move |_| press()),
    }
}
