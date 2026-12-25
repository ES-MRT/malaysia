use std::borrow::Cow;

use bk::menu::MenuItem;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::{Alert, SheetButtons};
use ctdesign::SETTINGS;
use cursetools::bus::{Feed, Live, report, run, run_while_shown, system};
use cursetools::nm::{self, Join, Joined, Link, Network, Nm};
use malaysia_config::{AskToJoinHotspots, AskToJoinNetworks, Wifi};
use zbus::zvariant::OwnedObjectPath;
use zeroize::Zeroizing;

use crate::controls::{
    BLUE, LiveSwitch, StoredChoice, busy_header, embedded, more, pane_form, put_back, signal,
    spinner, symbol, trailing, unavailable,
};
use crate::localize::tr;

pub fn pane(nm: Live<Nm>) -> Pane {
    let settings = Wifi::load();
    let networks = AskToJoinNetworks::ALL;
    let hotspots = AskToJoinHotspots::ALL;
    let form = pane_form(Networks { nm })
        .section(
            Section::new()
                .row(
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
                )
                .row(
                    Row::new(tr!("ask-to-join-hotspots"))
                        .detail(tr!("ask-to-join-hotspots-detail"))
                        .control(StoredChoice {
                            domain: "wifi",
                            key: "ask-to-join-hotspots",
                            label: tr!("ask-to-join-hotspots"),
                            choices: hotspots
                                .iter()
                                .map(|choice| choice.key())
                                .zip([
                                    tr!("hotspots-never"),
                                    tr!("hotspots-ask"),
                                    tr!("hotspots-automatic"),
                                ])
                                .collect(),
                            chosen: hotspots
                                .iter()
                                .position(|choice| *choice == settings.ask_to_join_hotspots)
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
        let password = use_state(bk::password::PasswordField::default);
        let hidden_name = use_state(String::new);
        let mut wanted = use_state(|| None::<(Join, String, Option<Network>)>);
        use_side_effect(move || {
            if wanted.read().is_none() {
                return;
            }
            let Some((request, name, network)) = wanted.write().take() else {
                return;
            };
            let (mut joining, mut failed, mut failing) = (joining, failed, failing);
            run_while_shown(
                move || system().and_then(|bus| nm::join(&bus, request)),
                move |result| {
                    joining.set(None);
                    match (result, network) {
                        (Ok(Joined::Connected), _) => {}
                        (Ok(Joined::WrongPassword), Some(network)) => {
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
            move |network: Network, secret: Option<Zeroizing<String>>| {
                let (mut joining, mut wanted) = (joining, wanted);
                joining.set(Some(network.ssid.clone()));
                let request = Join {
                    device: device.clone(),
                    ssid: network.ssid.clone(),
                    access_point: Some(network.access_point.clone()),
                    profile: network.profile.clone(),
                    password: secret,
                };
                wanted.set(Some((request, network.name.clone(), Some(network))));
            }
        };
        let choose = {
            let join = join.clone();
            move |network: Network| {
                if network.locked && network.profile.is_none() {
                    let (mut asked, mut asking) = (asked, asking);
                    asked.set(Some(Asked {
                        network,
                        wrong: false,
                    }));
                    asking.set(true);
                } else {
                    join(network, None);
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
            if network.locked {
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
            if current.network.locked {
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
            move |secret: Zeroizing<String>| {
                let (mut asked, mut asking) = (asked, asking);
                if let Some(Asked { network, .. }) = asked.peek().clone() {
                    join(network, Some(secret));
                }
                asked.set(None);
                asking.set(false);
            }
        };
        let current_details = nm.current.clone().map(|current| current.details);
        let current_name = nm
            .current
            .as_ref()
            .map(|current| current.network.name.clone());
        let current_profile_for_details = current_profile.clone();
        let hidden_device = device.clone();
        rect()
            .width(Size::fill())
            .child(form)
            .sheet(asking, move || {
                let message = asked_network.as_ref().map_or(String::new(), |asked| {
                    tr!("password-needed", network = asked.network.name.clone()).to_owned()
                });
                let wrong = asked_network.as_ref().is_some_and(|asked| asked.wrong);
                let confirm = submit.clone();
                let mut password = password;
                VStack::new()
                    .spacing(SPACE_3)
                    .child(Text::new(message).font(HEADLINE))
                    .maybe_child(wrong.then(|| Text::new(tr!("wrong-password"))))
                    .child(
                        SecureField::new(password, tr!("password"))
                            .auto_focus(true)
                            .on_submit({
                                let submit = submit.clone();
                                move |secret: Zeroizing<String>| {
                                    password.write().reset();
                                    if !secret.is_empty() {
                                        submit(secret);
                                    }
                                }
                            }),
                    )
                    .child(SheetButtons::new(
                        tr!("cancel"),
                        move |_| {
                            password.write().reset();
                            asked.set(None);
                            asking.set(false);
                        },
                        tr!("join"),
                        move |_| {
                            let secret = password.write().take();
                            if let Some(secret) = secret.filter(|secret| !secret.is_empty()) {
                                confirm(secret);
                            }
                            password.write().reset();
                        },
                    ))
                    .into_element()
            })
            .sheet(showing_details, move || {
                let details = current_details.clone().unwrap_or_default();
                let forget = current_profile_for_details
                    .clone()
                    .zip(current_name.clone());
                VStack::new()
                    .spacing(SPACE_3)
                    .child(Text::new(current_name.clone().unwrap_or_default()).font(HEADLINE))
                    .child(details_form(&details))
                    .child(SheetButtons::new(
                        tr!("forget-network"),
                        move |_| {
                            showing_details.set(false);
                            if let Some((profile, name)) = forget.clone() {
                                forgetting.set(Some((name, profile)));
                                confirming.set(true);
                            }
                        },
                        tr!("ok"),
                        move |_| showing_details.set(false),
                    ))
                    .into_element()
            })
            .sheet(other, move || {
                let device = hidden_device.clone();
                let mut password = password;
                let join = move |secret: Option<Zeroizing<String>>| {
                    let (mut hidden_name, mut password, mut other) = (hidden_name, password, other);
                    let (mut joining, mut wanted) = (joining, wanted);
                    let name = hidden_name.peek().clone();
                    let request = Join {
                        device: device.clone(),
                        ssid: name.as_bytes().to_vec(),
                        access_point: None,
                        profile: None,
                        password: secret.filter(|secret| !secret.is_empty()),
                    };
                    password.write().reset();
                    hidden_name.set(String::new());
                    other.set(false);
                    joining.set(Some(request.ssid.clone()));
                    wanted.set(Some((request, name, None)));
                };
                VStack::new()
                    .spacing(SPACE_3)
                    .child(Text::new(tr!("find-network")).font(HEADLINE))
                    .child(TextField::new(hidden_name, tr!("network-name")))
                    .child(SecureField::new(password, tr!("password")).on_submit({
                        let join = join.clone();
                        move |secret: Zeroizing<String>| join(Some(secret))
                    }))
                    .child(SheetButtons::new(
                        tr!("cancel"),
                        move |_| {
                            password.write().reset();
                            other.set(false);
                        },
                        tr!("join"),
                        move |_| {
                            let secret = password.write().take();
                            join(secret);
                        },
                    ))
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

pub fn details_form(details: &nm::Details) -> Form {
    let unknown = || Cow::Borrowed(tr!("none"));
    let value = |text: &Option<String>| text.clone().map_or_else(unknown, Cow::Owned);
    embedded(Form::new()).section(
        Section::new()
            .row(Row::value(tr!("ip-address"), value(&details.address)))
            .row(Row::value(tr!("router"), value(&details.router)))
            .row(Row::value(
                tr!("hardware-address"),
                value(&details.hardware),
            )),
    )
}

#[derive(PartialEq)]
struct Advanced {
    nm: Live<Nm>,
}

impl Component for Advanced {
    fn render(&self) -> impl IntoElement {
        let mut shown = use_state(|| false);
        let known = match &*self.nm.feed.read() {
            Feed::Ready(nm) if nm.wifi.is_some() => nm.known.clone(),
            _ => return rect().into_element(),
        };
        HStack::new()
            .child(Spacer::new())
            .child(Button::new(tr!("advanced")).on_press(move |_| shown.set(true)))
            .sheet(shown, move || {
                let rows = known.iter().map(|known| {
                    let profile = known.profile.clone();
                    Row::new(known.name.clone()).control(
                        more(vec![MenuItem::action("forget", tr!("remove-from-list"))])
                            .on_activate(move |_: String| {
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
                    .child(
                        HStack::new()
                            .child(Spacer::new())
                            .child(Button::new(tr!("done")).on_press(move |_| shown.set(false))),
                    )
                    .into_element()
            })
            .into_element()
    }
}
