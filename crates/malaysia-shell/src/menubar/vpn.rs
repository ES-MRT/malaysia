use cursetools::bus::{report, run};
use cursetools::nm::{self, Nm};
use freya_core::prelude::Callback;

use super::settings_pane;
use super::status_menu::Row;
use crate::localize::tr;

pub(super) fn rows(nm: &Nm) -> Vec<Row> {
    let mut rows: Vec<Row> = nm
        .vpns
        .iter()
        .map(|vpn| {
            let profile = vpn.profile.to_string();
            let active = vpn.active.as_ref().map(|path| path.to_string());
            Row::Title {
                label: vpn.name.clone(),
                on: active.is_some(),
                toggle: Callback::new(move |on: bool| {
                    let (profile, active) = (profile.clone(), active.clone());
                    run(
                        move |bus| match (on, active.as_deref()) {
                            (true, _) => nm::activate(bus, &profile).map(drop),
                            (false, Some(active)) => nm::deactivate(bus, active),
                            (false, None) => Ok(()),
                        },
                        report("VPN"),
                    )
                }),
            }
        })
        .collect();
    if !rows.is_empty() {
        rows.push(Row::Separator);
    }
    rows.push(Row::action(tr!("vpn-settings"), || settings_pane("vpn")));
    rows
}
