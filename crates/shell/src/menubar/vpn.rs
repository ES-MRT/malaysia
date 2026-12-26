use freya_core::prelude::Callback;
use services::bus::{report, run};
use services::nm::{self, Link, Nm};
use services::vpn::elapsed;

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
            let label = match vpn.since {
                Some(since) => format!(
                    "{} · {}",
                    vpn.name,
                    elapsed(since, std::time::SystemTime::now())
                ),
                None if vpn.link == Link::Connecting => {
                    format!("{} · {}", vpn.name, tr!("connecting"))
                }
                None => vpn.name.clone(),
            };
            Row::Title {
                label,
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
