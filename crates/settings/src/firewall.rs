use bk::buttons::MenuButton;
use bk::menu::MenuItem;
use bk::prelude::*;
use services::bus::{run_authorized, run_while_shown};
use services::firewall::{self, BLOCKS_ALL, Firewall, Rules};
use zbus::blocking::Connection;

use crate::controls::{LiveSwitch, done_row, embedded, reason, use_synced};
use crate::localize::tr;
use crate::password::sheet_footer;

#[derive(PartialEq)]
pub struct FirewallSheet {
    pub firewall: State<Firewall>,
    pub open: State<bool>,
}

fn change(
    mut firewall: State<Firewall>,
    mut failed: State<Option<String>>,
    switch: Option<State<bool>>,
    job: impl FnOnce(&Connection) -> zbus::Result<()> + Send + 'static,
) {
    failed.set(None);
    run_authorized(job, move |changed| {
        if let Err(error) = changed {
            failed.set(Some(reason(&error)));
            if let Some(mut switch) = switch {
                switch.toggle();
            }
        }
        run_while_shown(
            || firewall::reader()(),
            move |now| firewall.set_if_modified(now),
        );
    });
}

impl Component for FirewallSheet {
    fn render(&self) -> impl IntoElement {
        let open = self.open;
        let firewall = self.firewall;
        let failed = use_state(|| None::<String>);
        let now = firewall.read().clone();
        let owned = matches!(now, Firewall::On(_) | Firewall::Off);
        let switch = LiveSwitch {
            size: ControlSize::Small,
            label: tr!("firewall").into(),
            on: now.is_on(),
            toggle: Callback::new(move |(on, shown): (bool, State<bool>)| {
                change(firewall, failed, Some(shown), move |bus| {
                    firewall::turn(bus, on)
                });
            }),
        };
        let power = Section::new()
            .row(Row::new(tr!("firewall")).control(switch.disabled(!owned)))
            .footer(match owned {
                true => tr!("firewall-footer"),
                false => tr!("firewall-managed"),
            });
        let mut form = embedded(Form::new()).section(power);
        if let Firewall::On(rules) = &now {
            form = form
                .section(
                    Section::new()
                        .row(Row::new(tr!("incoming-connections")).control(Zones {
                            rules: rules.clone(),
                            firewall,
                            failed,
                        }))
                        .footer(tr!("incoming-connections-footer")),
                )
                .section(allowed(rules, firewall, failed))
                .section(stealth(rules, firewall, failed));
        }
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(tr!("firewall")).font(HEADLINE))
            .child(form)
            .maybe_child(sheet_footer(false, failed.read().clone()))
            .child(done_row(open))
    }
}

#[derive(PartialEq)]
struct Zones {
    rules: Rules,
    firewall: State<Firewall>,
    failed: State<Option<String>>,
}

impl Component for Zones {
    fn render(&self) -> impl IntoElement {
        let (firewall, failed) = (self.firewall, self.failed);
        let zones = self.rules.zones.clone();
        let chosen = zones.iter().position(|zone| *zone == self.rules.zone);
        let selection = use_synced(chosen.unwrap_or_default(), {
            let zones = zones.clone();
            move |chosen: usize| {
                let zone = zones[chosen].clone();
                change(firewall, failed, None, move |bus| {
                    firewall::set_zone(bus, &zone)
                });
                Ok(())
            }
        });
        zones.iter().fold(
            PopUpButton::new(tr!("incoming-connections"), selection),
            |popup, zone| match zone.as_str() {
                BLOCKS_ALL => popup.item(tr!("block-all-incoming")),
                zone => popup.item(zone.to_owned()),
            },
        )
    }
}

fn allowed(rules: &Rules, firewall: State<Firewall>, failed: State<Option<String>>) -> Section {
    let zone = rules.zone.clone();
    let offered = rules
        .offered
        .iter()
        .map(|service| MenuItem::action(service.id.clone(), service.title.clone()))
        .collect();
    let add = MenuButton::system_image(tr!("allow-service"), Symbol::Plus, offered)
        .disabled(rules.offered.is_empty())
        .on_activate({
            let zone = zone.clone();
            move |service: String| {
                let zone = zone.clone();
                change(firewall, failed, None, move |bus| {
                    firewall::allow(bus, &zone, &service, true)
                });
            }
        });
    let section = Section::new().header(
        HStack::new()
            .cross_align(Alignment::Center)
            .child(Text::new(tr!("allowed-services")).font(FormStyle::tengen().header_font))
            .child(Spacer::new())
            .child(add),
    );
    if rules.allowed.is_empty() {
        return section.row(Row::new(tr!("no-allowed-services")));
    }
    rules.allowed.iter().fold(section, |section, service| {
        let (zone, id) = (zone.clone(), service.id.clone());
        section.row(
            Row::new(service.title.clone()).control(
                IconButton::new(
                    Symbol::XMark,
                    tr!("block-service", service = service.title.clone()),
                )
                .on_press(move |_| {
                    let (zone, id) = (zone.clone(), id.clone());
                    change(firewall, failed, None, move |bus| {
                        firewall::allow(bus, &zone, &id, false)
                    });
                }),
            ),
        )
    })
}

fn stealth(rules: &Rules, firewall: State<Firewall>, failed: State<Option<String>>) -> Section {
    let zone = rules.zone.clone();
    Section::new().row(
        Row::new(tr!("stealth-mode"))
            .detail(tr!("stealth-mode-detail"))
            .control(LiveSwitch {
                size: ControlSize::Mini,
                label: tr!("stealth-mode").into(),
                on: !rules.answers_ping,
                toggle: Callback::new(move |(on, shown): (bool, State<bool>)| {
                    let zone = zone.clone();
                    change(firewall, failed, Some(shown), move |bus| {
                        firewall::answer_ping(bus, &zone, !on)
                    });
                }),
            }),
    )
}
