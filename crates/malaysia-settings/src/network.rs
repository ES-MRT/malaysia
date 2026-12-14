use std::path::PathBuf;

use bk::buttons::MenuButton;
use bk::menu::MenuItem;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::Alert;
use zbus::zvariant::OwnedObjectPath;

use crate::bus::{Feed, Live, report, run};
use crate::controls::{BLUE, GRAY, GREEN, LiveSwitch, ORANGE, embedded, pane_form, unavailable};
use crate::localize::tr;
use crate::nm::{self, Link, Nm, Service};
use crate::wifi::details_form;

const FIREWALL: &str = "org.fedoraproject.FirewallD1";

pub fn network_pane(nm: Live<Nm>) -> Pane {
    Pane::new(
        "network",
        tr!("network"),
        Symbol::Network,
        BLUE,
        pane_form(Services { nm }),
    )
}

pub fn vpn_pane(nm: Live<Nm>) -> Pane {
    Pane::new("vpn", tr!("vpn"), Symbol::Vpn, BLUE, pane_form(Vpns { nm }))
}

fn status(link: Link) -> (SystemColor, &'static str) {
    match link {
        Link::Connected => (SystemColor::Green, tr!("connected-short")),
        Link::Connecting => (SystemColor::Yellow, tr!("connecting")),
        Link::Disconnected => (SystemColor::Red, tr!("not-connected")),
    }
}

fn service_look(service: &Service) -> (String, Symbol, Rgba) {
    let (name, glyph, tint) = match service.kind {
        nm::WIFI => (tr!("wifi"), Symbol::Wifi, BLUE),
        nm::BLUETOOTH => (tr!("bluetooth-pan"), Symbol::Bluetooth, BLUE),
        nm::MODEM => (tr!("modem"), Symbol::Phone, GREEN),
        nm::BRIDGE => (tr!("bridge"), Symbol::Network, GRAY),
        _ => (tr!("ethernet"), Symbol::Network, GRAY),
    };
    let name = match service.ordinal {
        1 => name.to_owned(),
        ordinal => format!("{name} {ordinal}"),
    };
    (name, glyph, tint)
}

#[derive(Clone, Copy, PartialEq)]
enum Firewall {
    Missing,
    Active,
    Inactive,
}

fn firewall(bus: &zbus::blocking::Connection) -> zbus::Result<Firewall> {
    let dbus = zbus::blocking::fdo::DBusProxy::new(bus)?;
    let name = zbus::names::BusName::try_from(FIREWALL)?;
    if dbus.name_has_owner(name)? {
        return Ok(Firewall::Active);
    }
    let activatable = dbus.list_activatable_names()?;
    Ok(
        match activatable.iter().any(|name| name.as_str() == FIREWALL) {
            true => Firewall::Inactive,
            false => Firewall::Missing,
        },
    )
}

#[derive(PartialEq)]
struct Services {
    nm: Live<Nm>,
}

impl Component for Services {
    fn render(&self) -> impl IntoElement {
        let live = self.nm;
        use_hook(move || live.start(nm::watch));
        let mut firewall_state = use_state(|| Firewall::Missing);
        use_hook(move || {
            run(firewall, move |result| {
                firewall_state.set(result.unwrap_or(Firewall::Missing))
            })
        });
        let mut shown = use_state(|| None::<(String, nm::Details)>);
        let mut showing = use_state(|| false);
        let feed = live.feed.read().clone();
        let nm = match feed {
            Feed::Loading => return rect().into_element(),
            Feed::Missing => return unavailable(tr!("network-unavailable")).into_element(),
            Feed::Ready(nm) => nm,
        };
        let row = |service: &Service| {
            let (name, glyph, tint) = service_look(service);
            let (dot, text) = status(service.link);
            let picked = (name.clone(), service.details.clone());
            Row::navigation(name, move |_| {
                shown.set(Some(picked.clone()));
                showing.set(true);
            })
            .symbol(glyph, tint)
            .detail(text)
            .status(dot)
        };
        let (connected, others): (Vec<&Service>, Vec<&Service>) = nm
            .services
            .iter()
            .partition(|service| service.link != Link::Disconnected);
        let mut form = embedded(Form::new());
        for service in connected {
            form = form.section(Section::new().row(row(service)));
        }
        let firewall_row = match *firewall_state.read() {
            Firewall::Missing => None,
            Firewall::Active => Some((SystemColor::Green, tr!("active"))),
            Firewall::Inactive => Some((SystemColor::Red, tr!("inactive"))),
        };
        if let Some((dot, text)) = firewall_row {
            form = form.section(
                Section::new().row(
                    Row::new(tr!("firewall"))
                        .symbol(Symbol::Lock, ORANGE)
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
                        Row::new(vpn.name.clone())
                            .symbol(Symbol::Vpn, BLUE)
                            .detail(text)
                            .status(dot),
                    )
                },
            ));
        }
        form = form.section(
            Section::new().header(
                HStack::new()
                    .child(Spacer::new())
                    .child(VpnImport { ellipsis: true }),
            ),
        );
        rect()
            .width(Size::fill())
            .child(form)
            .sheet(showing, move || {
                let (name, details) = shown.peek().clone().unwrap_or_default();
                VStack::new()
                    .spacing(SPACE_3)
                    .child(Text::new(name).font(HEADLINE))
                    .child(details_form(&details))
                    .child(
                        HStack::new()
                            .child(Spacer::new())
                            .child(Button::new(tr!("ok")).on_press(move |_| showing.set(false))),
                    )
                    .into_element()
            })
            .into_element()
    }
}

#[derive(PartialEq)]
struct Vpns {
    nm: Live<Nm>,
}

impl Component for Vpns {
    fn render(&self) -> impl IntoElement {
        let live = self.nm;
        use_hook(move || live.start(nm::watch));
        let mut removing = use_state(|| None::<(String, OwnedObjectPath)>);
        let mut confirming = use_state(|| false);
        let feed = live.feed.read().clone();
        let nm = match feed {
            Feed::Loading => return rect().into_element(),
            Feed::Missing => return unavailable(tr!("network-unavailable")).into_element(),
            Feed::Ready(nm) => nm,
        };
        let mut form = embedded(Form::new());
        if !nm.vpns.is_empty() {
            form = form.section(nm.vpns.iter().fold(Section::new(), |section, vpn| {
                let (dot, text) = status(vpn.link);
                let (profile, active) = (vpn.profile.clone(), vpn.active.clone());
                let removed = (vpn.name.clone(), vpn.profile.clone());
                section.row(
                    Row::new(vpn.name.clone()).detail(text).status(dot).control(
                        HStack::new()
                            .spacing(SPACE_2)
                            .cross_align(Alignment::Center)
                            .child(LiveSwitch {
                                size: ControlSize::Mini,
                                label: vpn.name.clone().into(),
                                on: vpn.link != Link::Disconnected,
                                toggle: Callback::new(move |on: bool| {
                                    let (profile, active) = (profile.clone(), active.clone());
                                    run(
                                        move |bus| match (on, active) {
                                            (true, _) => {
                                                nm::activate(bus, profile.as_str()).map(drop)
                                            }
                                            (false, Some(active)) => {
                                                nm::deactivate(bus, active.as_str())
                                            }
                                            (false, None) => Ok(()),
                                        },
                                        report("VPN switch"),
                                    )
                                }),
                            })
                            .child(
                                MenuButton::system_image(
                                    tr!("more"),
                                    Symbol::EllipsisCircle,
                                    vec![MenuItem::action("remove", tr!("remove-vpn"))],
                                )
                                .on_activate(move |_: String| {
                                    removing.set(Some(removed.clone()));
                                    confirming.set(true);
                                }),
                            ),
                    ),
                )
            }));
        }
        form = form.section(
            Section::new().header(
                HStack::new()
                    .child(Spacer::new())
                    .child(VpnImport { ellipsis: false }),
            ),
        );
        rect()
            .width(Size::fill())
            .child(form)
            .alert(confirming, move || {
                let name = removing
                    .peek()
                    .as_ref()
                    .map(|(name, _)| name.clone())
                    .unwrap_or_default();
                Alert::new(
                    tr!("remove-vpn-question", name = name),
                    tr!("remove-vpn-detail"),
                )
                .confirm(tr!("remove"), move |_| {
                    if let Some((_, profile)) = removing.peek().clone() {
                        run(
                            move |bus| nm::forget(bus, profile.as_str()),
                            report("VPN remove"),
                        );
                    }
                })
                .destructive()
            })
            .into_element()
    }
}

const IMPORTS: [(&str, &str); 2] = [("wireguard", "conf"), ("openvpn", "ovpn")];

#[derive(PartialEq)]
struct VpnImport {
    ellipsis: bool,
}

impl Component for VpnImport {
    fn render(&self) -> impl IntoElement {
        let mut kind = use_state(|| 0usize);
        let mut choosing = use_state(|| false);
        let items = vec![
            MenuItem::action("0", tr!("wireguard")),
            MenuItem::action("1", tr!("openvpn")),
        ];
        let menu = match self.ellipsis {
            true => MenuButton::system_image(tr!("add-vpn"), Symbol::Ellipsis, items),
            false => MenuButton::new(tr!("add-vpn"), items)
                .label_style(bk::buttons::LabelStyle::TitleAndIcon),
        };
        let (vpn_type, extension) = IMPORTS[*kind.read()];
        rect()
            .child(menu.on_activate(move |id: String| {
                kind.set(id.parse().unwrap_or_default());
                choosing.set(true);
            }))
            .file_importer(
                choosing,
                vec![ContentType::extension(extension)],
                false,
                move |files: Vec<PathBuf>| {
                    for file in files {
                        std::thread::spawn(move || match nm::import(&file, vpn_type) {
                            Ok(status) if status.success() => {}
                            Ok(status) => {
                                eprintln!("nmcli did not import {}: {status}", file.display())
                            }
                            Err(error) => eprintln!("nmcli did not run: {error}"),
                        });
                    }
                },
            )
            .into_element()
    }
}
