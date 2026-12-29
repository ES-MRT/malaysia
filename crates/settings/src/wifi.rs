use bk::menu::MenuItem;
use bk::password::PasswordField;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::{Alert, SheetButtons};
use config::{AskToJoinNetworks, Wifi};
use ctdesign::SETTINGS;
use people::spinner;
use services::bus::{Feed, Live, report, run, run_while_shown, system};
use services::nm::{self, Asks, Hotspot, Join, Joined, Link, Network, Nm, Security};
use services::nm_profile::{Eap, Settings};
use zbus::zvariant::OwnedObjectPath;
use zeroize::Zeroizing;

use crate::controls::{
    BLUE, LiveSwitch, StoredChoice, busy_header, done_row, embedded, more, pane_form, put_back,
    signal, symbol, trailing, unavailable, use_saving,
};
use crate::enterprise::use_eap_draft;
use crate::localize::tr;
use crate::service_details::{Kind, Service, ServiceSheet};

pub fn pane(nm: Live<Nm>) -> Pane {
    let settings = Wifi::load();
    let networks = AskToJoinNetworks::ALL;
    let form = pane_form(Networks { nm })
        .section(
            Section::new().row(
                Row::new(tr!("ask-to-join-networks"))
                    .detail(tr!("ask-to-join-networks-detail"))
                    .control(StoredChoice {
                        domain: "wifi",
                        key: "ask-to-join-networks",
                        label: tr!("ask-to-join-networks"),
                        choices: networks
                            .iter()
                            .map(|choice| choice.key())
                            .zip([tr!("ask-off"), tr!("ask-notify"), tr!("ask-ask")])
                            .collect(),
                        chosen: networks
                            .iter()
                            .position(|choice| *choice == settings.ask_to_join_networks)
                            .unwrap_or_default(),
                    }),
            ),
        )
        .section(Section::new().header(Advanced { nm }));
    Pane::new("wifi", tr!("wifi"), Symbol::Wifi, BLUE, form)
        .topic(tr!("known-network"))
        .topic(tr!("other-networks"))
        .topic(tr!("advanced"))
}

fn power_card(on: bool, available: bool) -> Section {
    Section::new().row(
        Row::new(tr!("wifi"))
            .symbol(Symbol::Wifi, BLUE)
            .detail(tr!("wifi-description"))
            .control(
                LiveSwitch {
                    size: ControlSize::Small,
                    label: tr!("wifi").into(),
                    on,
                    toggle: Callback::new(move |(on, shown): (bool, State<bool>)| {
                        run(
                            move |bus| nm::set_wifi_enabled(bus, on),
                            put_back(shown, on, "Wi-Fi power"),
                        )
                    }),
                }
                .disabled(!available),
            ),
    )
}

#[derive(Clone, PartialEq)]
struct Asked {
    network: Network,
    wrong: bool,
}

#[derive(PartialEq)]
struct Networks {
    nm: Live<Nm>,
}

impl Component for Networks {
    fn render(&self) -> impl IntoElement {
        let live = self.nm;
        use_hook(move || live.start(nm::watch));
        let mut scanned_at = use_state(|| None::<i64>);
        let mut asked = use_state(|| None::<Asked>);
        let mut asking = use_state(|| false);
        let mut forgetting = use_state(|| None::<(String, OwnedObjectPath)>);
        let mut confirming = use_state(|| false);
        let failed = use_state(|| None::<String>);
        let failing = use_state(|| false);
        let mut showing_details = use_state(|| false);
        let mut other = use_state(|| false);
        let joining = use_state(|| None::<Vec<u8>>);
        let mut wanted = use_state(|| None::<(Join, String, Option<Network>)>);
        use_side_effect(move || {
            if wanted.read().is_none() {
                return;
            }
            let Some((request, name, network)) = wanted.write().take() else {
                return;
            };
            let (mut joining, mut failed, mut failing) = (joining, failed, failing);
            let ssid = request.ssid.clone();
            run_while_shown(
                move || system().and_then(|bus| nm::join(&bus, request)),
                move |result| {
                    let latest = joining.peek().clone();
                    if latest != Some(ssid) {
                        return;
                    }
                    joining.set(None);
                    match (result, network) {
                        (Ok(Joined::Connected), _) => {}
                        (Ok(Joined::WrongPassword), Some(network)) if network.locked() => {
                            asked.set(Some(Asked {
                                network,
                                wrong: true,
                            }));
                            asking.set(true);
                        }
                        _ => {
                            failed.set(Some(name));
                            failing.set(true);
                        }
                    }
                },
            );
        });
        let feed = live.feed.read().clone();
        let nm = match feed {
            Feed::Loading => return rect().into_element(),
            Feed::Missing => {
                return embedded(Form::new())
                    .section(
                        power_card(false, false)
                            .row(Row::new(tr!("wifi-off")).status(SystemColor::Red))
                            .footer(tr!("wifi-unavailable")),
                    )
                    .into_element();
            }
            Feed::Ready(nm) => nm,
        };
        let Some(device) = nm.wifi.clone() else {
            return unavailable(tr!("wifi-no-hardware")).into_element();
        };
        if nm.wifi_enabled && scanned_at.peek().is_none() {
            scanned_at.set(Some(nm.last_scan));
            let device = device.clone();
            run_while_shown(
                move || system().and_then(|bus| nm::scan(&bus, &device)),
                move |scanned| {
                    if scanned.is_err() {
                        scanned_at.set(Some(i64::MIN));
                    }
                    report("Wi-Fi scan")(scanned)
                },
            );
        }
        let scanning = *scanned_at.read() == Some(nm.last_scan);

        let join = {
            let device = device.clone();
            move |network: Network, secret: Option<Zeroizing<String>>, enterprise: Option<Eap>| {
                let (mut joining, mut wanted) = (joining, wanted);
                joining.set(Some(network.ssid.clone()));
                let request = Join {
                    device: device.clone(),
                    ssid: network.ssid.clone(),
                    access_point: Some(network.access_point.clone()),
                    profile: network.profile.clone(),
                    security: network.security,
                    password: secret,
                    enterprise,
                    asks: Asks::ThisApp,
                };
                wanted.set(Some((request, network.name.clone(), Some(network))));
            }
        };
        let choose = {
            let join = join.clone();
            move |network: Network| {
                if network.locked() && network.profile.is_none() {
                    let (mut asked, mut asking) = (asked, asking);
                    asked.set(Some(Asked {
                        network,
                        wrong: false,
                    }));
                    asking.set(true);
                } else {
                    join(network, None, None);
                }
            }
        };
        let current_profile = nm
            .current
            .as_ref()
            .and_then(|current| current.network.profile.clone());
        let menu = |network: &Network| {
            let current = network.profile.is_some() && network.profile == current_profile;
            let mut items = vec![match current {
                true => MenuItem::action("disconnect", tr!("disconnect")),
                false => MenuItem::action("join", tr!("connect")),
            }];
            if network.profile.is_some() {
                items.push(MenuItem::action("forget", tr!("forget-network")));
            }
            let (network, device, choose) = (network.clone(), device.clone(), choose.clone());
            more(items)
                .on_activate(move |id: String| match id.as_str() {
                    "disconnect" => {
                        let device = device.clone();
                        run(
                            move |bus| nm::disconnect(bus, &device),
                            report("Wi-Fi disconnect"),
                        );
                    }
                    "forget" => {
                        if let Some(profile) = network.profile.clone() {
                            forgetting.set(Some((network.name.clone(), profile)));
                            confirming.set(true);
                        }
                    }
                    _ => choose(network.clone()),
                })
                .into_element()
        };
        let busy = |network: &Network| joining.read().as_ref() == Some(&network.ssid);
        let accessories = |network: &Network| {
            let mut children = Vec::new();
            if busy(network) {
                children.push(spinner(tr!("joining")).into_element());
            }
            if network.locked() {
                children.push(symbol(Symbol::LockFill).into_element());
            }
            children.push(signal(network.bars).into_element());
            children.push(menu(network));
            trailing(children)
        };
        let slot = |checked: bool| {
            rect()
                .width(Size::px(SETTINGS.form_check_slot))
                .main_align(Alignment::End)
                .maybe_child(checked.then(|| symbol(Symbol::Checkmark)))
                .into_element()
        };

        let mut card = power_card(nm.wifi_enabled, true);
        if !nm.wifi_enabled {
            card = card.row(Row::new(tr!("wifi-off")).status(SystemColor::Red));
        }
        if let Some(current) = nm.current.clone().filter(|_| nm.wifi_enabled) {
            let (tint, status) = match current.link {
                Link::Connected => (SystemColor::Green, tr!("connected")),
                _ => (SystemColor::Yellow, tr!("connecting")),
            };
            let mut children = Vec::new();
            if current.network.locked() {
                children.push(symbol(Symbol::LockFill).into_element());
            }
            children.push(signal(current.network.bars).into_element());
            children.push(
                Button::new(tr!("details"))
                    .on_press(move |_| showing_details.set(true))
                    .into_element(),
            );
            card = card.row(
                Row::new(current.network.name.clone())
                    .detail(status)
                    .prominent_status(tint)
                    .control(trailing(children)),
            );
        }
        let mut form = embedded(Form::new()).section(card);
        if nm.wifi_enabled {
            let known: Vec<&Network> = nm
                .networks
                .iter()
                .filter(|network| network.profile.is_some())
                .collect();
            if !known.is_empty() {
                form = form.section(known.into_iter().fold(
                    Section::titled(tr!("known-network")),
                    |section, network| {
                        let current = network.profile == current_profile;
                        section.row(
                            Row::new(network.name.clone())
                                .icon(slot(current))
                                .control(accessories(network)),
                        )
                    },
                ));
            }
            let others = nm
                .networks
                .iter()
                .filter(|network| network.profile.is_none());
            form = form.section(others.fold(
                Section::new().header(busy_header(
                    tr!("other-networks"),
                    scanning,
                    tr!("searching"),
                )),
                |section, network| {
                    let pick = choose.clone();
                    let picked = network.clone();
                    section.row(
                        Row::new(network.name.clone())
                            .icon(slot(false))
                            .hover_control(
                                Button::new(tr!("connect")).on_press(move |_| pick(picked.clone())),
                            )
                            .control(accessories(network)),
                    )
                },
            ));
            form =
                form.section(Section::new().header(
                    HStack::new().child(Spacer::new()).child(
                        Button::new(tr!("other-network")).on_press(move |_| other.set(true)),
                    ),
                ));
        }

        let asked_network = asked.read().clone();
        let submit = {
            let join = join.clone();
            move |secret: Option<Zeroizing<String>>, enterprise: Option<Eap>| {
                let (mut asked, mut asking) = (asked, asking);
                if let Some(Asked { network, .. }) = asked.peek().clone() {
                    join(network, secret, enterprise);
                }
                asked.set(None);
                asking.set(false);
            }
        };
        let current_service = nm
            .current
            .as_ref()
            .map(|current| wifi_service(current, device.clone()));
        let hidden_device = device.clone();
        rect()
            .width(Size::fill())
            .child(form)
            .sheet(asking, move || {
                let Some(asked_network) = asked_network.clone() else {
                    return rect().into_element();
                };
                let submit = submit.clone();
                SecretSheet {
                    asked: asked_network,
                    on_join: Callback::new(
                        move |answer: Option<(Option<Zeroizing<String>>, Option<Eap>)>| match answer
                        {
                            Some((secret, enterprise)) => submit(secret, enterprise),
                            None => {
                                asked.set(None);
                                asking.set(false);
                            }
                        },
                    ),
                }
                .into_element()
            })
            .sheet(showing_details, move || {
                let Some(service) = current_service.clone() else {
                    return rect().into_element();
                };
                let forgotten = service
                    .profile
                    .clone()
                    .map(|profile| (service.title.clone(), profile));
                ServiceSheet {
                    service,
                    open: showing_details,
                    leading: forgotten.map(|forgotten| {
                        Button::new(tr!("forget-network"))
                            .on_press(move |_| {
                                showing_details.set(false);
                                forgetting.set(Some(forgotten.clone()));
                                confirming.set(true);
                            })
                            .into_element()
                    }),
                }
                .into_element()
            })
            .sheet(other, move || {
                let device = hidden_device.clone();
                HiddenSheet {
                    device: device.clone(),
                    on_join: Callback::new(move |request: Option<Join>| {
                        let (mut joining, mut wanted, mut other) = (joining, wanted, other);
                        other.set(false);
                        if let Some(request) = request {
                            let name = String::from_utf8_lossy(&request.ssid).into_owned();
                            joining.set(Some(request.ssid.clone()));
                            wanted.set(Some((request, name, None)));
                        }
                    }),
                }
                .into_element()
            })
            .alert(confirming, move || {
                let name = forgetting
                    .peek()
                    .as_ref()
                    .map(|(name, _)| name.clone())
                    .unwrap_or_default();
                Alert::new(
                    tr!("forget-network-question", network = name),
                    tr!("forget-network-detail"),
                )
                .confirm(tr!("forget"), move |_| {
                    if let Some((_, profile)) = forgetting.peek().clone() {
                        run(
                            move |bus| nm::forget(bus, profile.as_str()),
                            report("Wi-Fi forget"),
                        );
                    }
                    forgetting.set(None);
                })
                .destructive()
            })
            .alert(failing, move || {
                let name = failed.peek().clone().unwrap_or_default();
                Alert::new(
                    tr!("join-failed", network = name),
                    tr!("join-failed-detail"),
                )
                .single_button()
            })
            .into_element()
    }
}

fn wifi_service(current: &nm::Current, device: OwnedObjectPath) -> Service {
    Service {
        title: current.network.name.clone(),
        renamed: false,
        kind: Kind::Wifi,
        profile: current.network.profile.clone(),
        device: Some(device),
        link: current.link,
        now: current.details.clone(),
    }
}

type Answer = Option<(Option<Zeroizing<String>>, Option<Eap>)>;

#[derive(PartialEq)]
struct SecretSheet {
    asked: Asked,
    on_join: Callback<Answer, ()>,
}

impl Component for SecretSheet {
    fn render(&self) -> impl IntoElement {
        let password = use_state(PasswordField::default);
        let eap = use_eap_draft(Eap::read(&Settings::new()), false);
        let Asked { network, wrong } = &self.asked;
        let enterprise = network.security == Security::Enterprise;
        let (answer, cancel) = (self.on_join.clone(), self.on_join.clone());
        let submit = self.on_join.clone();
        let sheet = VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(tr!("password-needed", network = network.name.clone())).font(HEADLINE))
            .maybe_child(wrong.then(|| Text::new(tr!("wrong-password"))));
        let sheet = match enterprise {
            true => sheet.child(eap.form(Section::new(), embedded(Form::new()))),
            false => sheet.child(
                SecureField::new(password, tr!("password"))
                    .auto_focus(true)
                    .on_submit(move |secret: Zeroizing<String>| {
                        if !secret.is_empty() {
                            submit.call(Some((Some(secret), None)));
                        }
                    }),
            ),
        };
        eap.importer(
            sheet.child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| cancel.call(None),
                    tr!("join"),
                    move |_| {
                        let mut password = password;
                        if enterprise {
                            return answer.call(Some((None, Some(eap.with_secret()))));
                        }
                        let secret = password.write().take();
                        if let Some(secret) = secret.filter(|secret| !secret.is_empty()) {
                            answer.call(Some((Some(secret), None)));
                        }
                    },
                )
                .confirm_disabled(enterprise && !eap.eap().is_complete()),
            ),
        )
    }
}

const HIDDEN: [Security; 5] = [
    Security::Open,
    Security::Personal,
    Security::Sae,
    Security::Enterprise,
    Security::Wep,
];

pub fn security_name(security: Security) -> &'static str {
    match security {
        Security::Open => tr!("none"),
        Security::Enhanced => tr!("security-enhanced"),
        Security::Wep => "WEP",
        Security::Personal => tr!("security-personal"),
        Security::Sae => tr!("security-wpa3"),
        Security::Enterprise => tr!("security-enterprise"),
    }
}

#[derive(PartialEq)]
struct HiddenSheet {
    device: OwnedObjectPath,
    on_join: Callback<Option<Join>, ()>,
}

impl Component for HiddenSheet {
    fn render(&self) -> impl IntoElement {
        let name = use_state(String::new);
        let chosen = use_state(|| 1usize);
        let password = use_state(PasswordField::default);
        let eap = use_eap_draft(Eap::read(&Settings::new()), false);
        let security = HIDDEN[*chosen.read()];
        let enterprise = security == Security::Enterprise;
        let kinds = HIDDEN
            .iter()
            .fold(PopUpButton::new(tr!("security"), chosen), |popup, kind| {
                popup.item(security_name(*kind))
            });
        let mut section = Section::new()
            .row(
                Row::new(tr!("network-name")).control(
                    TextField::new(name, tr!("network-name"))
                        .prompt(tr!("field-required"))
                        .auto_focus(true),
                ),
            )
            .row(Row::new(tr!("security")).control(kinds));
        if security != Security::Open && !enterprise {
            section = section.row(Row::new(tr!("password")).control(
                SecureField::new(password, tr!("password")).prompt(tr!("field-required")),
            ));
        }
        let mut form = embedded(Form::new()).section(section);
        if enterprise {
            form = eap.form(Section::new(), form);
        }
        let ready = !name.read().trim().is_empty()
            && match security {
                Security::Open => true,
                Security::Enterprise => eap.eap().is_complete(),
                _ => !password.read().masked().is_empty(),
            };
        let (cancel, device, join) = (
            self.on_join.clone(),
            self.device.clone(),
            self.on_join.clone(),
        );
        eap.importer(
            VStack::new()
                .spacing(SPACE_3)
                .child(Text::new(tr!("find-network")).font(HEADLINE))
                .child(form)
                .child(
                    SheetButtons::new(
                        tr!("cancel"),
                        move |_| cancel.call(None),
                        tr!("join"),
                        move |_| {
                            let mut password = password;
                            let secret = password.write().take();
                            join.call(Some(Join {
                                device: device.clone(),
                                ssid: name.peek().as_bytes().to_vec(),
                                access_point: None,
                                profile: None,
                                security,
                                password: secret
                                    .filter(|_| security != Security::Open && !enterprise),
                                enterprise: enterprise.then(|| eap.with_secret()),
                                asks: Asks::ThisApp,
                            }));
                        },
                    )
                    .confirm_disabled(!ready),
                ),
        )
    }
}

#[derive(PartialEq)]
struct Advanced {
    nm: Live<Nm>,
}

impl Component for Advanced {
    fn render(&self) -> impl IntoElement {
        let mut shown = use_state(|| false);
        let mut sharing = use_state(|| false);
        let mut detailed = use_state(|| None::<Service>);
        let mut detailed_open = use_state(|| false);
        let (known, device, current, can_share, hotspot) = match &*self.nm.feed.read() {
            Feed::Ready(
                nm @ Nm {
                    wifi: Some(device), ..
                },
            ) => (
                nm.known.clone(),
                device.clone(),
                nm.current.clone(),
                nm.can_share && nm.wifi_enabled,
                nm.hotspot.clone(),
            ),
            _ => return rect().into_element(),
        };
        let share_device = device.clone();
        HStack::new()
            .spacing(SPACE_2)
            .child(Spacer::new())
            .maybe_child(
                can_share.then(|| {
                    Button::new(tr!("hotspot-button")).on_press(move |_| sharing.set(true))
                }),
            )
            .child(Button::new(tr!("advanced")).on_press(move |_| shown.set(true)))
            .sheet(sharing, move || {
                HotspotSheet {
                    device: share_device.clone(),
                    hotspot: hotspot.clone(),
                    open: sharing,
                }
                .into_element()
            })
            .sheet(detailed_open, move || match detailed.peek().clone() {
                Some(service) => ServiceSheet {
                    service,
                    open: detailed_open,
                    leading: None,
                }
                .into_element(),
                None => rect().into_element(),
            })
            .sheet(shown, move || {
                let rows = known.iter().map(|known| {
                    let profile = known.profile.clone();
                    let service = current
                        .as_ref()
                        .filter(|current| current.network.profile.as_ref() == Some(&profile))
                        .map(|current| wifi_service(current, device.clone()))
                        .unwrap_or_else(|| Service {
                            title: known.name.clone(),
                            renamed: false,
                            kind: Kind::Wifi,
                            profile: Some(profile.clone()),
                            device: Some(device.clone()),
                            link: Link::Disconnected,
                            now: nm::Details::default(),
                        });
                    Row::new(known.name.clone()).control(
                        more(vec![
                            MenuItem::action("details", tr!("details")),
                            MenuItem::action("forget", tr!("remove-from-list")),
                        ])
                        .on_activate(move |id: String| {
                            if id == "details" {
                                shown.set(false);
                                detailed.set(Some(service.clone()));
                                detailed_open.set(true);
                                return;
                            }
                            let profile = profile.clone();
                            run(
                                move |bus| nm::forget(bus, profile.as_str()),
                                report("Wi-Fi forget"),
                            );
                        }),
                    )
                });
                VStack::new()
                    .spacing(SPACE_3)
                    .child(Text::new(tr!("known-networks")).font(HEADLINE))
                    .child(embedded(Form::new()).section(rows.fold(Section::new(), Section::row)))
                    .child(done_row(shown))
                    .into_element()
            })
            .into_element()
    }
}

const SHORTEST_PASSWORD: usize = 8;
const LONGEST_PASSWORD: usize = 63;
const LONGEST_NAME: usize = 32;

#[derive(PartialEq)]
struct HotspotSheet {
    device: OwnedObjectPath,
    hotspot: Option<Hotspot>,
    open: State<bool>,
}

impl Component for HotspotSheet {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let saving = use_saving(open);
        let name = use_state(|| match &self.hotspot {
            Some(hotspot) => hotspot.name.clone(),
            None => std::fs::read_to_string("/proc/sys/kernel/hostname")
                .map(|name| name.trim().to_owned())
                .unwrap_or_default(),
        });
        let password = use_state(PasswordField::default);
        let kept = self.hotspot.is_some();
        let active = self
            .hotspot
            .as_ref()
            .and_then(|hotspot| hotspot.active.clone());
        let is_on = active.is_some();
        let typed = password.read().masked().chars().count();
        let fits = (SHORTEST_PASSWORD..=LONGEST_PASSWORD).contains(&typed);
        let ready = (1..=LONGEST_NAME).contains(&name.read().trim().len())
            && (fits || (kept && typed == 0));
        let (device, profile) = (
            self.device.clone(),
            self.hotspot.as_ref().map(|hotspot| hotspot.profile.clone()),
        );
        let confirm = move |_| {
            if let Some(active) = active.clone() {
                return saving.run(move |bus| nm::deactivate(bus, &active));
            }
            let mut password = password;
            let secret = password.write().take().filter(|secret| !secret.is_empty());
            let (device, profile) = (device.clone(), profile.clone());
            let name = name.peek().trim().to_owned();
            saving.run(move |bus| {
                let profile = profile.as_ref().map(|profile| profile.as_str());
                let secret = secret.as_ref().map(|secret| secret.as_str());
                nm::share(bus, &device, profile, &name, secret)
            });
        };
        let section = Section::new()
            .row(
                Row::new(tr!("network-name")).control(
                    TextField::new(name, tr!("network-name"))
                        .prompt(tr!("field-required"))
                        .disabled(is_on),
                ),
            )
            .row(
                Row::new(tr!("password"))
                    .detail(match kept {
                        true => tr!("secret-kept"),
                        false => tr!("hotspot-password"),
                    })
                    .control(SecureField::new(password, tr!("password")).disabled(is_on)),
            )
            .footer(tr!("hotspot-footer"));
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(tr!("hotspot")).font(HEADLINE))
            .child(embedded(Form::new()).section(section))
            .maybe_child(saving.footer())
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| open.set(false),
                    if is_on {
                        tr!("turn-off")
                    } else {
                        tr!("turn-on")
                    },
                    confirm,
                )
                .confirm_disabled(!is_on && !ready)
                .disabled(saving.working()),
            )
    }
}
