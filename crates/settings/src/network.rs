use std::time::Duration;

use bk::menu::MenuItem;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::sidebar::SymbolTile;
use bk::views::feedback::{Alert, SheetButtons};
use services::bus::{Feed, Live, report, run};
use services::firewall::{self, Firewall};
use services::nm::{self, Link, Nm, Service};
use services::nm_profile::{self, CONNECTION, ETHERNET_TYPE};
use services::poll::use_polled;
use zbus::blocking::Connection;
use zbus::zvariant::OwnedObjectPath;

use crate::controls::{
    BLUE, FIREWALL, GRAY, GREEN, ORANGE, WIRED, action_menu, drawn_tile, embedded, pane_form,
    unavailable, use_saving,
};
use crate::firewall::FirewallSheet;
use crate::localize::tr;
use crate::service_details::{self, ServiceSheet};

const LOOK_AGAIN: Duration = Duration::from_secs(3);
const HIGHEST_TAG: u32 = 4094;

pub fn pane(nm: Live<Nm>) -> Pane {
    Pane::new(
        "network",
        tr!("network"),
        Symbol::Network,
        BLUE,
        pane_form(Services { nm }),
    )
    .topic(tr!("wifi"))
    .topic(tr!("firewall"))
    .topic(tr!("other-services"))
    .topic(tr!("ethernet"))
}

pub fn status(link: Link) -> (SystemColor, &'static str) {
    match link {
        Link::Connected => (SystemColor::Green, tr!("connected-short")),
        Link::Connecting => (SystemColor::Yellow, tr!("connecting")),
        Link::Disconnected => (SystemColor::Red, tr!("not-connected")),
    }
}

fn service_look(service: &Service) -> (String, Element) {
    let tile = |glyph, tint| SymbolTile::new(glyph, tint).into_element();
    let (name, icon) = match (service.kind, service.driver.as_str()) {
        (_, "ipheth") => (tr!("iphone-usb"), drawn_tile(WIRED, GRAY)),
        (_, "thunderbolt-net") => (tr!("thunderbolt-bridge"), tile(Symbol::Bolt, GRAY)),
        (nm::WIFI, _) => (tr!("wifi"), tile(Symbol::Wifi, BLUE)),
        (nm::BLUETOOTH, _) => (tr!("bluetooth-pan"), tile(Symbol::Bluetooth, BLUE)),
        (nm::MODEM, _) => (tr!("modem"), tile(Symbol::Phone, GREEN)),
        (nm::BRIDGE, _) => (tr!("bridge"), drawn_tile(WIRED, GRAY)),
        (nm::BOND, _) => (tr!("bond"), drawn_tile(WIRED, GRAY)),
        (nm::VLAN, _) => (tr!("vlan"), drawn_tile(WIRED, GRAY)),
        _ => (tr!("ethernet"), drawn_tile(WIRED, GRAY)),
    };
    let name = service.name.as_deref().unwrap_or(name);
    let name = match service.ordinal {
        1 => name.to_owned(),
        ordinal => format!("{name} {ordinal}"),
    };
    (name, icon)
}

fn has_own_profile(service: &Service) -> Option<OwnedObjectPath> {
    let own = service.kind != nm::WIFI && service.profiles.len() == 1;
    own.then(|| service.profiles[0].clone())
}

fn sheet_of(service: &Service) -> service_details::Service {
    service_details::Service {
        title: service_look(service).0,
        renamed: service.name.is_none(),
        kind: match service.kind {
            nm::ETHERNET => service_details::Kind::Wired,
            _ => service_details::Kind::Other,
        },
        profile: has_own_profile(service),
        device: service.device.clone(),
        link: service.link,
        now: service.details.clone(),
    }
}

fn set_active(bus: &Connection, service: &Service, on: bool) -> zbus::Result<()> {
    for profile in &service.profiles {
        nm_profile::set_automatic(bus, profile, on)?;
        if on {
            nm::activate(bus, profile)?;
        }
    }
    match &service.device {
        Some(device) if !on && service.link != Link::Disconnected => nm::disconnect(bus, device),
        _ => Ok(()),
    }
}

#[derive(Clone, PartialEq)]
enum Naming {
    Rename(OwnedObjectPath),
    Duplicate(OwnedObjectPath),
}

#[derive(PartialEq)]
struct Services {
    nm: Live<Nm>,
}

impl Component for Services {
    fn render(&self) -> impl IntoElement {
        let live = self.nm;
        use_hook(move || live.start(nm::watch));
        let firewall = use_polled(LOOK_AGAIN, || Firewall::Loading, firewall::reader());
        let mut firewall_open = use_state(|| false);
        let mut shown = use_state(|| None::<service_details::Service>);
        let mut showing = use_state(|| false);
        let mut naming = use_state(|| None::<(Naming, String)>);
        let mut naming_open = use_state(|| false);
        let mut deleting = use_state(|| None::<(String, OwnedObjectPath)>);
        let mut confirming = use_state(|| false);
        let mut ordering = use_state(|| false);
        let mut adding = use_state(|| false);
        let mut adds_vlan = use_state(|| false);
        let feed = live.feed.read().clone();
        let nm = match feed {
            Feed::Loading => return rect().into_element(),
            Feed::Missing => return unavailable(tr!("network-unavailable")).into_element(),
            Feed::Ready(nm) => nm,
        };
        let row = |service: &Service| {
            let (name, icon) = service_look(service);
            let (dot, text) = match service.automatic || service.link != Link::Disconnected {
                true => status(service.link),
                false => (SystemColor::Gray, tr!("inactive")),
            };
            if service.kind == nm::WIFI {
                return Row::page(name, "wifi").icon(icon).detail(text).status(dot);
            }
            let picked = sheet_of(service);
            let row = Row::navigation(name.clone(), move |_| {
                shown.set(Some(picked.clone()));
                showing.set(true);
            })
            .icon(icon)
            .detail(text)
            .status(dot);
            let Some(profile) = has_own_profile(service) else {
                return row;
            };
            let service = service.clone();
            row.context_menu(
                vec![
                    match service.automatic {
                        true => MenuItem::action("inactive", tr!("make-inactive")),
                        false => MenuItem::action("active", tr!("make-active")),
                    },
                    MenuItem::Separator,
                    MenuItem::action("rename", tr!("rename-service")),
                    MenuItem::action("duplicate", tr!("duplicate-service")),
                    MenuItem::action("delete", tr!("delete-service")),
                ],
                move |id: String| match id.as_str() {
                    "active" | "inactive" => {
                        let service = service.clone();
                        run(
                            move |bus| set_active(bus, &service, id == "active"),
                            report("network service"),
                        );
                    }
                    "delete" => {
                        deleting.set(Some((name.clone(), profile.clone())));
                        confirming.set(true);
                    }
                    "rename" => {
                        naming.set(Some((Naming::Rename(profile.clone()), name.clone())));
                        naming_open.set(true);
                    }
                    _ => {
                        let copy = tr!("copy-of", name = name.clone());
                        naming.set(Some((Naming::Duplicate(profile.clone()), copy)));
                        naming_open.set(true);
                    }
                },
            )
        };
        let (connected, others): (Vec<&Service>, Vec<&Service>) = nm
            .services
            .iter()
            .partition(|service| service.link != Link::Disconnected);
        let mut form = embedded(Form::new());
        for service in connected {
            form = form.section(Section::new().row(row(service)));
        }
        if !matches!(&*firewall.read(), Firewall::Loading | Firewall::Missing) {
            let (dot, text) = match firewall.read().is_on() {
                true => (SystemColor::Green, tr!("active")),
                false => (SystemColor::Red, tr!("inactive")),
            };
            form = form.section(
                Section::new().row(
                    Row::navigation(tr!("firewall"), move |_| firewall_open.set(true))
                        .icon(drawn_tile(FIREWALL, ORANGE))
                        .detail(text)
                        .status(dot),
                ),
            );
        }
        if !others.is_empty() {
            form = form.section(others.into_iter().fold(
                Section::titled(tr!("other-services")),
                |section, service| section.row(row(service)),
            ));
        }
        if !nm.vpns.is_empty() {
            form = form.section(nm.vpns.iter().fold(
                Section::titled(tr!("vpn")),
                |section, vpn| {
                    let (dot, text) = status(vpn.link);
                    section.row(
                        Row::page(vpn.name.clone(), "vpn")
                            .symbol(Symbol::Vpn, BLUE)
                            .detail(text)
                            .status(dot),
                    )
                },
            ));
        }
        let ports = ports(&nm);
        let can_order = nm
            .services
            .iter()
            .filter(|service| !service.profiles.is_empty())
            .count()
            > 1;
        let actions = action_menu(
            tr!("more"),
            Symbol::Ellipsis,
            vec![
                MenuItem::action("add", tr!("add-service")).with_enabled(!ports.is_empty()),
                MenuItem::action("order", tr!("set-service-order")).with_enabled(can_order),
                MenuItem::Separator,
                MenuItem::action("vlan", tr!("add-vlan")).with_enabled(!ports.is_empty()),
            ],
        )
        .on_activate(move |id: String| match id.as_str() {
            "order" => ordering.set(true),
            id => {
                adds_vlan.set(id == "vlan");
                adding.set(true);
            }
        });
        form = form.section(
            Section::new().header(
                HStack::new()
                    .spacing(SPACE_2)
                    .cross_align(Alignment::Center)
                    .child(Spacer::new())
                    .child(actions),
            ),
        );
        let services = nm.services.clone();
        rect()
            .width(Size::fill())
            .child(form)
            .sheet(firewall_open, move || {
                FirewallSheet {
                    firewall,
                    open: firewall_open,
                }
                .into_element()
            })
            .sheet(showing, move || match shown.peek().clone() {
                Some(service) => ServiceSheet {
                    service,
                    open: showing,
                    leading: None,
                }
                .into_element(),
                None => rect().into_element(),
            })
            .sheet(naming_open, move || match naming.peek().clone() {
                Some((naming, name)) => NameSheet {
                    naming,
                    name,
                    open: naming_open,
                }
                .into_element(),
                None => rect().into_element(),
            })
            .sheet(ordering, move || {
                OrderSheet {
                    services: services.clone(),
                    open: ordering,
                }
                .into_element()
            })
            .sheet(adding, move || {
                AddSheet {
                    ports: ports.clone(),
                    vlan: *adds_vlan.peek(),
                    open: adding,
                }
                .into_element()
            })
            .alert(confirming, move || {
                let name = deleting.peek().as_ref().map(|(name, _)| name.clone());
                Alert::new(
                    tr!("delete-service-question", name = name.unwrap_or_default()),
                    tr!("delete-service-detail"),
                )
                .confirm(tr!("delete"), move |_| {
                    if let Some((_, profile)) = deleting.peek().clone() {
                        run(
                            move |bus| nm::forget(bus, &profile),
                            report("network service delete"),
                        );
                    }
                })
                .destructive()
            })
            .into_element()
    }
}

#[derive(Clone, PartialEq)]
struct Port {
    title: String,
    interface: String,
}

fn ports(nm: &Nm) -> Vec<Port> {
    let mut ports: Vec<Port> = Vec::new();
    for service in &nm.services {
        let interface = &service.details.interface;
        if service.kind == nm::ETHERNET
            && service.device.is_some()
            && ports.iter().all(|port| port.interface != *interface)
        {
            ports.push(Port {
                title: format!("{} ({interface})", service_look(service).0),
                interface: interface.clone(),
            });
        }
    }
    ports
}

#[derive(PartialEq)]
struct NameSheet {
    naming: Naming,
    name: String,
    open: State<bool>,
}

impl Component for NameSheet {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let saving = use_saving(open);
        let name = use_state(|| self.name.clone());
        let naming = self.naming.clone();
        let (title, confirm) = match naming {
            Naming::Rename(_) => (tr!("rename-service"), tr!("rename")),
            Naming::Duplicate(_) => (tr!("duplicate-service"), tr!("duplicate")),
        };
        let save = move || {
            if name.peek().trim().is_empty() {
                return;
            }
            let (naming, name) = (naming.clone(), name.peek().trim().to_owned());
            saving.run(move |bus| match naming {
                Naming::Rename(profile) => nm_profile::rename(bus, &profile, &name),
                Naming::Duplicate(profile) => nm_profile::duplicate(bus, &profile, &name),
            });
        };
        let submit = save.clone();
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(title.trim_end_matches('…')).font(HEADLINE))
            .child(
                TextField::new(name, tr!("service-name"))
                    .auto_focus(true)
                    .on_submit(move |_| submit()),
            )
            .maybe_child(saving.footer())
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| open.set(false),
                    confirm,
                    move |_| save(),
                )
                .confirm_disabled(name.read().trim().is_empty())
                .disabled(saving.working()),
            )
    }
}

#[derive(PartialEq)]
struct OrderSheet {
    services: Vec<Service>,
    open: State<bool>,
}

impl Component for OrderSheet {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let saving = use_saving(open);
        let mut order = use_state(|| {
            let services = self.services.iter();
            let kept = services.filter(|service| !service.profiles.is_empty());
            kept.cloned().collect::<Vec<Service>>()
        });
        let last = order.read().len().saturating_sub(1);
        let rows = order.read().iter().enumerate().fold(
            Section::new().footer(tr!("service-order-footer")),
            |section, (place, service)| {
                section.row(
                    Row::new(service_look(service).0).control(
                        HStack::new()
                            .spacing(SPACE_1)
                            .child(
                                IconButton::new(Symbol::ChevronUp, tr!("move-up"))
                                    .disabled(place == 0)
                                    .on_press(move |_| order.write().swap(place, place - 1)),
                            )
                            .child(
                                IconButton::new(Symbol::ChevronDown, tr!("move-down"))
                                    .disabled(place == last)
                                    .on_press(move |_| order.write().swap(place, place + 1)),
                            ),
                    ),
                )
            },
        );
        let save = move |_| {
            let services: Vec<Vec<OwnedObjectPath>> = order
                .peek()
                .iter()
                .map(|service| service.profiles.clone())
                .collect();
            saving.run(move |bus| nm_profile::set_order(bus, &services));
        };
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(tr!("set-service-order").trim_end_matches('…')).font(HEADLINE))
            .child(embedded(Form::new()).section(rows))
            .maybe_child(saving.footer())
            .child(
                SheetButtons::new(tr!("cancel"), move |_| open.set(false), tr!("ok"), save)
                    .disabled(saving.working()),
            )
    }
}

#[derive(PartialEq)]
struct AddSheet {
    ports: Vec<Port>,
    vlan: bool,
    open: State<bool>,
}

fn vlan_tag(text: &str) -> Option<u32> {
    let tag = text.trim().parse().ok()?;
    (1..=HIGHEST_TAG).contains(&tag).then_some(tag)
}

impl Component for AddSheet {
    fn render(&self) -> impl IntoElement {
        let (mut open, vlan) = (self.open, self.vlan);
        let saving = use_saving(open);
        let ports = use_hook(|| self.ports.clone());
        let port = use_state(|| 0usize);
        let name = use_state(String::new);
        let tag = use_state(String::new);
        let title = if vlan {
            tr!("add-vlan")
        } else {
            tr!("add-service")
        };
        let choices = ports
            .iter()
            .fold(PopUpButton::new(tr!("interface"), port), |popup, port| {
                popup.item(port.title.clone())
            });
        let mut section = Section::new()
            .row(
                Row::new(tr!("service-name")).control(
                    TextField::new(name, tr!("service-name"))
                        .prompt(tr!("field-required"))
                        .auto_focus(true),
                ),
            )
            .row(Row::new(tr!("interface")).control(choices));
        if vlan {
            section =
                section.row(Row::new(tr!("vlan-tag")).control(
                    TextField::new(tag, tr!("vlan-tag")).prompt(format!("1–{HIGHEST_TAG}")),
                ));
        }
        let interface = ports.get(*port.read()).map(|port| port.interface.clone());
        let ready = interface.is_some()
            && !name.read().trim().is_empty()
            && (!vlan || vlan_tag(&tag.read()).is_some());
        let save = move |_| {
            let Some(interface) = interface.clone() else {
                return;
            };
            let name = name.peek().trim().to_owned();
            let tag = vlan_tag(&tag.peek()).filter(|_| vlan);
            saving.run(move |bus| {
                let mut settings =
                    nm_profile::new(&name, if vlan { "vlan" } else { ETHERNET_TYPE });
                match tag {
                    Some(tag) => {
                        nm_profile::put(&mut settings, "vlan", "id", tag);
                        nm_profile::put(&mut settings, "vlan", "parent", interface);
                    }
                    None => {
                        nm_profile::put(&mut settings, CONNECTION, "interface-name", interface);
                    }
                }
                nm_profile::add(bus, settings).map(drop)
            });
        };
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(title.trim_end_matches('…')).font(HEADLINE))
            .child(embedded(Form::new()).section(section))
            .maybe_child(saving.footer())
            .child(
                SheetButtons::new(tr!("cancel"), move |_| open.set(false), tr!("create"), save)
                    .confirm_disabled(!ready)
                    .disabled(saving.working()),
            )
    }
}
