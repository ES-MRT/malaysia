use std::borrow::Cow;
use std::rc::Rc;

use bk::pasteboard::Pasteboard;
use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use people::{sheet_footer, spinner};
use services::bus::{get, report, run, run_authorized, run_while_shown, system};
use services::nm::{Details, Link, SECURITY};
use services::nm_profile::{
    self, CONNECTION, ETHERNET_TYPE, Edits, IPV4, IPV6, Ip, Settings, is_hardware_address,
};
use zbus::zvariant::OwnedObjectPath;

use crate::controls::{done_row, embedded, reason, use_saving};
use crate::enterprise::{EapDraft, use_eap_draft};
use crate::localize::tr;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Wifi,
    Wired,
    Vpn,
    Other,
}

#[derive(Clone, PartialEq)]
pub struct Service {
    pub title: String,
    pub renamed: bool,
    pub kind: Kind,
    pub profile: Option<OwnedObjectPath>,
    pub device: Option<OwnedObjectPath>,
    pub link: Link,
    pub now: Details,
}

impl Service {
    fn blank(&self) -> Settings {
        let mut settings = nm_profile::new(&self.title, ETHERNET_TYPE);
        nm_profile::put(
            &mut settings,
            CONNECTION,
            "interface-name",
            self.now.interface.clone(),
        );
        settings
    }
}

#[derive(PartialEq)]
pub struct ServiceSheet {
    pub service: Service,
    pub open: State<bool>,
    pub leading: Option<Element>,
}

impl Component for ServiceSheet {
    fn render(&self) -> impl IntoElement {
        let open = self.open;
        let mut settings = use_state(|| None::<Result<Rc<Settings>, String>>);
        let service = self.service.clone();
        use_hook(move || match service.profile.clone() {
            Some(profile) => run_while_shown(
                move || system().and_then(|bus| nm_profile::read(&bus, &profile)),
                move |read| {
                    settings.set(Some(read.map(Rc::new).map_err(|error| reason(&error))));
                },
            ),
            None => settings.set(Some(Ok(Rc::new(service.blank())))),
        });
        let body = match settings.read().clone() {
            Some(Ok(settings)) => Editor {
                service: self.service.clone(),
                settings,
                open,
                leading: self.leading.clone(),
            }
            .into_element(),
            Some(Err(told)) => VStack::new()
                .spacing(SPACE_3)
                .maybe_child(sheet_footer(false, Some(told)))
                .child(done_row(open))
                .into_element(),
            None => spinner(tr!("searching")).into_element(),
        };
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(self.service.title.clone()).font(HEADLINE))
            .child(body)
    }
}

const METHODS: [&str; 5] = ["auto", "manual", "link-local", "shared", "disabled"];

fn method_name(method: &str, family: &str) -> Cow<'static, str> {
    Cow::Borrowed(match method {
        "auto" if family == IPV4 => tr!("ip-dhcp"),
        "auto" => tr!("ip-automatic"),
        "manual" => tr!("ip-manual"),
        "link-local" => tr!("ip-link-local"),
        "shared" => tr!("ip-shared"),
        "disabled" => tr!("ip-off"),
        other => return Cow::Owned(other.to_owned()),
    })
}

#[derive(Clone, Copy, PartialEq)]
struct IpDraft {
    family: &'static str,
    method: State<usize>,
    kept_method: State<String>,
    address: State<String>,
    prefix: State<String>,
    router: State<String>,
    client: State<String>,
    only_its_network: bool,
}

fn use_ip_draft(family: &'static str, kept: &Ip) -> IpDraft {
    let known = METHODS.iter().position(|method| *method == kept.method);
    IpDraft {
        family,
        method: use_state(|| known.unwrap_or(METHODS.len())),
        kept_method: use_state(|| match known {
            Some(_) => String::new(),
            None => kept.method.clone(),
        }),
        address: use_state(|| kept.address.clone()),
        prefix: use_state(|| match (kept.prefix, family) {
            (None, _) => String::new(),
            (Some(prefix), IPV4) => nm_profile::mask(prefix),
            (Some(prefix), _) => prefix.to_string(),
        }),
        router: use_state(|| kept.router.clone()),
        client: use_state(|| kept.client_id.clone()),
        only_its_network: kept.only_its_network,
    }
}

impl IpDraft {
    fn method(&self) -> String {
        match METHODS.get(*self.method.read()) {
            Some(method) => (*method).to_owned(),
            None => self.kept_method.read().clone(),
        }
    }

    fn ip(&self, dns: Vec<String>, search: Vec<String>) -> Ip {
        Ip {
            method: self.method(),
            address: self.address.read().trim().to_owned(),
            prefix: nm_profile::prefix(&self.prefix.read(), self.family),
            router: self.router.read().trim().to_owned(),
            dns,
            search,
            client_id: self.client.read().trim().to_owned(),
            only_its_network: self.only_its_network,
        }
    }

    fn section(&self, now: &Details) -> Section {
        let v4 = self.family == IPV4;
        let title = match v4 {
            true => tr!("configure-ipv4"),
            false => tr!("configure-ipv6"),
        };
        let mut popup = METHODS
            .iter()
            .fold(PopUpButton::new(title, self.method), |popup, method| {
                popup.item(method_name(method, self.family))
            });
        if !self.kept_method.read().is_empty() {
            popup = popup.item(self.kept_method.read().clone());
        }
        let section = Section::new().row(Row::new(title).control(popup));
        let mask_title = match v4 {
            true => tr!("subnet-mask"),
            false => tr!("prefix-length"),
        };
        let method = self.method();
        if method == "manual" {
            let field = |label: &'static str, value: State<String>, example: &'static str| {
                Row::new(label).control(
                    TextField::new(value, label)
                        .prompt(example)
                        .autocorrection_disabled(true),
                )
            };
            let (address, mask, router) = match v4 {
                true => ("192.0.2.10", "255.255.255.0", "192.0.2.1"),
                false => ("2001:db8::10", "64", "2001:db8::1"),
            };
            return section
                .row(field(tr!("ip-address"), self.address, address))
                .row(field(mask_title, self.prefix, mask))
                .row(field(tr!("router"), self.router, router));
        }
        let shown = |value: Option<String>| value.unwrap_or_else(|| tr!("none").to_owned());
        if method == "disabled" {
            return section;
        }
        if !v4 {
            let section = match now.addresses_v6.is_empty() {
                true => section.row(Row::value(tr!("ip-address"), tr!("none"))),
                false => now.addresses_v6.iter().fold(section, |section, address| {
                    section.row(Row::value(tr!("ip-address"), address.clone()))
                }),
            };
            return section.row(Row::value(tr!("router"), shown(now.router_v6.clone())));
        }
        section
            .row(Row::value(tr!("ip-address"), shown(now.address.clone())))
            .row(Row::value(
                mask_title,
                shown(now.prefix.map(nm_profile::mask)),
            ))
            .row(Row::value(tr!("router"), shown(now.router.clone())))
    }
}

fn listed(text: &str) -> Vec<String> {
    text.split([',', ' ', ';', '\n'])
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

fn by_family(servers: Vec<String>) -> Option<(Vec<String>, Vec<String>)> {
    let (v4, rest): (Vec<String>, Vec<String>) = servers
        .into_iter()
        .partition(|server| server.parse::<std::net::Ipv4Addr>().is_ok());
    rest.iter()
        .all(|server| server.parse::<std::net::Ipv6Addr>().is_ok())
        .then_some((v4, rest))
}

const PAGE_WIDTH: f32 = 390.0;
const PAGE_HEIGHT: f32 = 360.0;
const PRIVATE_ADDRESSES: [&str; 3] = ["permanent", "stable", "random"];

fn private_address(assigned: &str) -> usize {
    PRIVATE_ADDRESSES
        .iter()
        .position(|kind| *kind == assigned)
        .unwrap_or(match assigned {
            "" | "preserve" => 0,
            _ => PRIVATE_ADDRESSES.len(),
        })
}

fn joined(first: &[String], second: &[String]) -> String {
    let mut all: Vec<&str> = Vec::new();
    for item in first.iter().chain(second) {
        if !all.contains(&item.as_str()) {
            all.push(item);
        }
    }
    all.join(", ")
}

#[derive(PartialEq)]
struct Editor {
    service: Service,
    settings: Rc<Settings>,
    open: State<bool>,
    leading: Option<Element>,
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    General,
    Addresses,
    Names,
    Enterprise,
    Hardware,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::General => tr!("details-general"),
            Page::Addresses => tr!("details-tcp-ip"),
            Page::Names => tr!("details-dns"),
            Page::Enterprise => tr!("details-802-1x"),
            Page::Hardware => tr!("details-hardware"),
        }
    }
}

fn pages(kind: Kind, enterprise: bool) -> Vec<Page> {
    let mut pages = vec![Page::General, Page::Addresses, Page::Names];
    if kind == Kind::Wired || enterprise {
        pages.push(Page::Enterprise);
    }
    if matches!(kind, Kind::Wired | Kind::Wifi) {
        pages.push(Page::Hardware);
    }
    pages
}

impl Component for Editor {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let service = self.service.clone();
        let kept = use_hook(|| Rc::new(Edits::read(&self.settings)));
        let page = use_state(|| 0usize);
        let v4 = use_ip_draft(IPV4, &kept.v4);
        let v6 = use_ip_draft(IPV6, &kept.v6);
        let servers = use_state(|| joined(&kept.v4.dns, &kept.v6.dns));
        let search = use_state(|| joined(&kept.v4.search, &kept.v6.search));
        let automatic = use_state(|| kept.automatic);
        let everything = use_state(|| kept.sends_everything());
        let saves_data = use_state(|| kept.saves_data);
        let private = use_state(|| private_address(&kept.assigned_hardware));
        let assigned = use_state(|| kept.assigned_hardware.clone());
        let mtu = use_state(|| match kept.mtu {
            0 => String::new(),
            mtu => mtu.to_string(),
        });
        let uses_enterprise = use_state(|| kept.enterprise.is_some());
        let eap: EapDraft = use_eap_draft(
            kept.enterprise
                .clone()
                .unwrap_or_else(|| nm_profile::Eap::read(&Settings::new())),
            kept.enterprise.is_some(),
        );
        let saving = use_saving(open);

        let enterprise_wifi = service.kind == Kind::Wifi && kept.enterprise.is_some();
        let pages = pages(service.kind, enterprise_wifi);
        let shown = pages[(*page.read()).min(pages.len() - 1)];
        let tabs = pages
            .iter()
            .fold(SegmentedControl::new(tr!("details"), page), |tabs, page| {
                tabs.segment(page.title())
            });

        let split = by_family(listed(&servers.read()));
        let size = match mtu.read().trim() {
            "" => Some(0),
            size => size
                .parse::<u32>()
                .ok()
                .filter(|size| (68..=65535).contains(size)),
        };
        let hardware = match (service.kind, PRIVATE_ADDRESSES.get(*private.read())) {
            (Kind::Wifi, Some(_))
                if *private.read() == private_address(&kept.assigned_hardware) =>
            {
                kept.assigned_hardware.clone()
            }
            (Kind::Wifi, Some(kind)) => (*kind).to_owned(),
            _ => assigned.read().trim().to_owned(),
        };
        let edits = move |eap| {
            let (dns_v4, dns_v6) = split?;
            let domains = listed(&search.read());
            let first_resolves = v4.ip(Vec::new(), Vec::new()).resolves_names();
            let (search_v4, search_v6) = match first_resolves {
                true => (domains, Vec::new()),
                false => (Vec::new(), domains),
            };
            let mut edits = Edits {
                v4: v4.ip(dns_v4, search_v4),
                v6: v6.ip(dns_v6, search_v6),
                automatic: *automatic.read(),
                saves_data: *saves_data.read(),
                assigned_hardware: hardware,
                mtu: size?,
                enterprise: eap,
            };
            edits.send_everything(*everything.read());
            Some(edits)
        };
        let wants_enterprise = *uses_enterprise.read();
        let valid = edits.clone()(wants_enterprise.then(|| eap.eap())).filter(|edits| {
            edits.v4.is_valid(IPV4)
                && edits.v6.is_valid(IPV6)
                && edits
                    .enterprise
                    .as_ref()
                    .is_none_or(nm_profile::Eap::is_complete)
                && (["", "preserve", "permanent", "random", "stable"]
                    .contains(&edits.assigned_hardware.as_str())
                    || is_hardware_address(&edits.assigned_hardware))
        });

        let save = {
            let (service, kept) = (service.clone(), kept.clone());
            move |_| {
                let edits = edits.clone()(wants_enterprise.then(|| eap.with_secret()));
                let Some(edits) = edits else {
                    return;
                };
                if edits == *kept {
                    return open.set(false);
                }
                let service = service.clone();
                saving.run(move |bus| {
                    let Some(profile) = &service.profile else {
                        let mut settings = service.blank();
                        edits.write(&mut settings);
                        return nm_profile::add(bus, settings).map(drop);
                    };
                    let mut settings = nm_profile::read(bus, profile)?;
                    edits.write(&mut settings);
                    if service.renamed {
                        nm_profile::put(&mut settings, CONNECTION, "id", service.title.clone());
                    }
                    nm_profile::save(bus, profile, settings)?;
                    nm_profile::use_now(bus, profile)
                });
            }
        };

        let now = &service.now;
        let form = embedded(Form::new());
        let form = match shown {
            Page::General => {
                let first = match service.kind {
                    Kind::Wifi => tr!("auto-join"),
                    _ => tr!("connect-automatically"),
                };
                let mut choices = Section::new().row(Row::toggle(first, automatic));
                if service.kind == Kind::Vpn {
                    choices = choices.row(
                        Row::toggle(tr!("send-all-traffic"), everything)
                            .detail(tr!("send-all-traffic-detail")),
                    );
                } else {
                    choices = choices.row(
                        Row::toggle(tr!("low-data-mode"), saves_data)
                            .detail(tr!("low-data-mode-detail")),
                    );
                }
                if service.kind == Kind::Wifi {
                    if let (Some(profile), true) = (&service.profile, has_password(&self.settings))
                    {
                        choices = choices.row(password_row(profile.clone(), saving.failed));
                    }
                    let mut kinds = PopUpButton::new(tr!("private-address"), private)
                        .item(tr!("private-address-off"))
                        .item(tr!("private-address-fixed"))
                        .item(tr!("private-address-rotating"));
                    if private_address(&kept.assigned_hardware) == PRIVATE_ADDRESSES.len() {
                        kinds = kinds.item(kept.assigned_hardware.clone());
                    }
                    choices = choices.row(
                        Row::new(tr!("private-address"))
                            .detail(tr!("private-address-detail"))
                            .control(kinds),
                    );
                }
                let form = form.section(choices);
                match service.link {
                    Link::Connected => form.section(state_section(now)),
                    _ => form,
                }
            }
            Page::Addresses => {
                let mut first = v4.section(now);
                if v4.method() == "auto" && service.kind != Kind::Vpn {
                    first = first.row(
                        Row::new(tr!("dhcp-client-id")).control(
                            TextField::new(v4.client, tr!("dhcp-client-id"))
                                .prompt(tr!("field-optional"))
                                .autocorrection_disabled(true),
                        ),
                    );
                    if let (Some(profile), Some(device), Link::Connected) = (
                        service.profile.clone(),
                        service.device.clone(),
                        service.link,
                    ) {
                        first = first.row(Row::button(tr!("renew-lease"), move |_| {
                            let (profile, device) = (profile.clone(), device.clone());
                            run(
                                move |bus| nm_profile::renew_lease(bus, &profile, &device),
                                report("DHCP lease"),
                            );
                        }));
                    }
                }
                form.section(first).section(v6.section(now))
            }
            Page::Names => {
                let given = |list: &[String]| match list.is_empty() {
                    true => Cow::Borrowed(tr!("none")),
                    false => Cow::Owned(list.join(", ")),
                };
                form.section(
                    Section::new()
                        .row(
                            Row::new(tr!("dns-servers")).control(
                                TextField::new(servers, tr!("dns-servers"))
                                    .prompt(given(&now.dns))
                                    .autocorrection_disabled(true),
                            ),
                        )
                        .row(
                            Row::new(tr!("search-domains")).control(
                                TextField::new(search, tr!("search-domains"))
                                    .prompt(given(&now.search))
                                    .autocorrection_disabled(true),
                            ),
                        )
                        .footer(tr!("dns-footer")),
                )
            }
            Page::Enterprise => {
                let first = match enterprise_wifi {
                    true => Section::new(),
                    false => Section::new().row(Row::toggle(tr!("uses-802-1x"), uses_enterprise)),
                };
                match *uses_enterprise.read() {
                    true => eap.form(first, form),
                    false => form.section(first.footer(tr!("uses-802-1x-footer"))),
                }
            }
            Page::Hardware => {
                let known = |value: &Option<String>| {
                    value.clone().unwrap_or_else(|| tr!("none").to_owned())
                };
                let mut section = Section::new()
                    .row(Row::value(tr!("hardware-address"), known(&now.hardware)))
                    .row(Row::value(tr!("interface"), now.interface.clone()));
                if let Some(megabits) = now.megabits {
                    section = section.row(Row::value(
                        tr!("link-speed"),
                        tr!("megabits-per-second", speed = megabits),
                    ));
                }
                if service.kind == Kind::Wired {
                    section = section.row(
                        Row::new(tr!("other-hardware-address")).control(
                            TextField::new(assigned, tr!("other-hardware-address"))
                                .prompt(tr!("field-automatic"))
                                .autocorrection_disabled(true),
                        ),
                    );
                }
                form.section(
                    section
                        .row(Row::new(tr!("mtu")).control(
                            TextField::new(mtu, tr!("mtu")).prompt(tr!("field-automatic")),
                        ))
                        .footer(tr!("mtu-footer")),
                )
            }
        };
        let mut buttons =
            SheetButtons::new(tr!("cancel"), move |_| open.set(false), tr!("ok"), save)
                .confirm_disabled(valid.is_none());
        if let Some(leading) = &self.leading {
            buttons = buttons.leading(leading.clone());
        }
        eap.importer(
            VStack::new()
                .spacing(SPACE_3)
                .child(HStack::new().main_align(Alignment::Center).child(tabs))
                .child(
                    ScrollView::new()
                        .key(*page.read())
                        .width(Size::px(PAGE_WIDTH))
                        .height(Size::px(PAGE_HEIGHT))
                        .child(form),
                )
                .maybe_child(saving.footer())
                .child(buttons.disabled(saving.working())),
        )
    }
}

fn state_section(now: &Details) -> Section {
    let mut section = Section::new();
    for address in now.address.iter().chain(&now.addresses_v6) {
        section = section.row(Row::value(tr!("ip-address"), address.clone()));
    }
    if let Some(router) = &now.router {
        section = section.row(Row::value(tr!("router"), router.clone()));
    }
    if let Some(hardware) = &now.hardware {
        section = section.row(Row::value(tr!("hardware-address"), hardware.clone()));
    }
    section
}

fn has_password(settings: &Settings) -> bool {
    settings
        .get(SECURITY)
        .and_then(|security| get::<String>(security, "key-mgmt"))
        .is_some_and(|management| ["wpa-psk", "sae"].contains(&management.as_str()))
}

fn password_row(profile: OwnedObjectPath, mut failed: State<Option<String>>) -> Row {
    Row::new(tr!("password")).control(Button::new(tr!("copy-password")).on_press(move |_| {
        let profile = profile.clone();
        run_authorized(
            move |bus| {
                nm_profile::secrets(bus, &profile, SECURITY)
                    .map(|secrets| nm_profile::text(&secrets, SECURITY, "psk"))
            },
            move |password| match password {
                Ok(password) if !password.is_empty() => {
                    Pasteboard::general().copy(&password);
                }
                Ok(_) => failed.set(Some(tr!("password-not-saved").to_owned())),
                Err(error) => failed.set(Some(reason(&error))),
            },
        );
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_servers_are_split_by_family_and_a_wrong_one_is_refused() {
        let servers = listed("192.0.2.53, 2001:db8::53 192.0.2.54");
        let (v4, v6) = by_family(servers).unwrap();
        assert_eq!(v4, ["192.0.2.53", "192.0.2.54"]);
        assert_eq!(v6, ["2001:db8::53"]);
        assert!(by_family(listed("192.0.2.300")).is_none());
        assert_eq!(by_family(listed(" , ")), Some((vec![], vec![])));
    }

    #[test]
    fn an_address_given_by_hand_is_not_taken_for_a_private_one() {
        assert_eq!(private_address(""), 0);
        assert_eq!(private_address("stable"), 1);
        assert_eq!(private_address("02:00:00:00:00:01"), 3);
    }
}
