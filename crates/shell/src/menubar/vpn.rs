use freya_core::prelude::Callback;
use services::bus::{report, run};
use services::nm::{self, Link, Nm};
use services::vpn::elapsed;

use crate::localize::tr;
use crate::shared::base::apps::{App, settings_pane};
use crate::shared::status::menu::{Row, Trailing};

pub(super) fn rows(nm: &Nm) -> Vec<Row> {
    let mut rows: Vec<Row> = nm
        .vpns
        .iter()
        .flat_map(|vpn| {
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
            if vpn.of_another_app {
                let state = Row::Item {
                    leading: None,
                    label,
                    trailing: Trailing::None,
                    enabled: false,
                    press: Callback::new(|()| ()),
                };
                let open = vpn.app.and_then(App::find).map(|app| {
                    let label = tr!("open-named", name = app.name.clone());
                    Row::action(&label, move || app.open(&[]))
                });
                return [Some(state), open];
            }
            let switch = Row::Title {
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
            };
            [Some(switch), None]
        })
        .flatten()
        .collect();
    if !rows.is_empty() {
        rows.push(Row::Separator);
    }
    rows.push(Row::action(tr!("vpn-settings"), || settings_pane("vpn")));
    rows
}
