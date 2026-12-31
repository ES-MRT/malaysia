use bk::password::PasswordField;
use bk::prelude::*;
use bk::styles::StateValue;
use bk::views::feedback::SheetButtons;
use ctdesign::{BODY, FOOTNOTE, SPACE_2, SPACE_3, TITLE_3};
use design::{
    GREETINGS_COLUMN_WIDTH, GREETINGS_SYMBOL_INK, GREETINGS_WIFI_FIELD_WIDTH,
    GREETINGS_WIFI_LABEL_WIDTH, GREETINGS_WIFI_LIST_HEIGHT, GREETINGS_WIFI_ROW_HEIGHT,
    GREETINGS_WIFI_SHEET_GAP, GREETINGS_WIFI_SYMBOL,
};
use people::{sheet_footer, typed};
use services::bus::{self, Feed, Live, use_live};
use services::nm::{self, Asks, Join, Joined, Link, Network, Nm, Security};
use zbus::zvariant::OwnedObjectPath;
use zeroize::Zeroizing;

use super::list_style;
use crate::localize::tr;
use crate::shared::status::wifi::BARS;

const SIMULATED_NETWORKS: [(&str, u8, bool); 5] = [
    ("Malaysia Lab", 4, true),
    ("Malaysia Lab 5G", 3, true),
    ("Guest", 3, false),
    ("Library", 2, false),
    ("Studio", 1, true),
];
const OTHER_KINDS: [Security; 3] = [Security::Personal, Security::Sae, Security::Open];

#[derive(Clone, PartialEq)]
pub enum Asked {
    Password(Network),
    OtherNetwork,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Wifi {
    nm: Live<Nm>,
    preview: bool,
    shown: State<Vec<Network>>,
    chosen: State<Vec<usize>>,
    pub asked: State<Option<Asked>>,
    pub joining: State<bool>,
    failure: State<Option<&'static str>>,
}

pub fn use_wifi(preview: bool) -> Wifi {
    Wifi {
        nm: use_live(),
        preview,
        shown: use_state(Vec::new),
        chosen: use_state(Vec::new),
        asked: use_state(|| None),
        joining: use_state(|| false),
        failure: use_state(|| None),
    }
}

impl Wifi {
    pub fn start(self, simulate: bool) {
        match simulate {
            true => self.nm.start(|feed| {
                let _ = feed.unbounded_send(Feed::Ready(simulated_nm()));
            }),
            false => self.nm.start(nm::watch),
        }
    }

    pub fn needed(self) -> bool {
        is_needed(&self.nm.feed.read(), self.preview)
    }

    fn close(mut self) {
        self.asked.set(None);
        self.chosen.set(Vec::new());
        self.joining.set(false);
        self.failure.set(None);
    }

    fn chosen_network(self) -> Option<Network> {
        let index = self.chosen.read().first().copied()?;
        self.shown.peek().get(index).cloned()
    }

    fn follow(mut self, latest: Vec<Network>) {
        let chosen = self.chosen.peek().first().copied();
        let at = followed(&self.shown.peek(), chosen, &latest);
        self.shown.set(latest);
        self.chosen.set_if_modified(at.into_iter().collect());
    }

    pub fn proceed(self, advance: Callback<(), ()>) {
        match self.chosen_network() {
            Some(network) => self.join(network, None, advance),
            None => advance.call(()),
        }
    }

    fn join(
        mut self,
        network: Network,
        password: Option<Zeroizing<String>>,
        advance: Callback<(), ()>,
    ) {
        if self.preview {
            self.close();
            return advance.call(());
        }
        let device = match &*self.nm.feed.peek() {
            Feed::Ready(nm) => nm.wifi.clone(),
            _ => None,
        };
        let Some(device) = device else {
            return;
        };
        let saved_is_wrong = (password.is_none() && network.security != Security::Enterprise)
            .then(|| network.clone());
        let request = Join {
            device,
            ssid: network.ssid,
            access_point: Some(network.access_point)
                .filter(|point| *point != OwnedObjectPath::default()),
            profile: network.profile,
            security: network.security,
            password,
            enterprise: None,
            asks: Asks::ThisApp,
        };
        self.joining.set(true);
        self.failure.set(None);
        bus::run(
            move |bus| nm::join(bus, request),
            move |joined| {
                if !*self.joining.peek() {
                    return;
                }
                if let Ok(Joined::Connected) = joined {
                    self.close();
                    return advance.call(());
                }
                self.joining.set(false);
                let wrong = matches!(joined, Ok(Joined::WrongPassword));
                if let Some(network) = saved_is_wrong.filter(|_| wrong) {
                    self.asked.set(Some(Asked::Password(network)));
                }
                self.failure.set(Some(match wrong {
                    true => tr!("greetings-wifi-wrong"),
                    false => tr!("greetings-wifi-failed"),
                }));
            },
        );
    }
}

fn is_needed(nm: &Feed<Nm>, preview: bool) -> bool {
    match nm {
        Feed::Ready(nm) => {
            let links = nm.current.iter().map(|current| current.link);
            let mut links = links.chain(nm.services.iter().map(|service| service.link));
            preview || nm.wifi.is_some() && !links.any(|link| link == Link::Connected)
        }
        _ => preview,
    }
}

fn followed(shown: &[Network], chosen: Option<usize>, latest: &[Network]) -> Option<usize> {
    let ssid = &shown.get(chosen?)?.ssid;
    latest.iter().position(|network| network.ssid == *ssid)
}

fn simulated_nm() -> Nm {
    let network = |(name, bars, locked): (&str, u8, bool)| Network {
        name: name.to_owned(),
        ssid: name.as_bytes().to_vec(),
        bars,
        security: match locked {
            true => Security::Personal,
            false => Security::Open,
        },
        access_point: OwnedObjectPath::default(),
        profile: None,
    };
    Nm {
        wifi_enabled: true,
        wifi: Some(OwnedObjectPath::default()),
        networks: SIMULATED_NETWORKS.map(network).to_vec(),
        ..Nm::default()
    }
}

fn network_row(network: &Network, selected: bool) -> impl IntoElement + use<> {
    let ink = match selected {
        true => Role::OnSelectedContent,
        false => Role::Label,
    };
    let inked = move |image: Image| {
        image.font(BODY).style(move |style| ImageStyle {
            foreground: StateValue::new(ShapeStyle::Role(ink)),
            ..style
        })
    };
    let bars = BARS[usize::from(network.bars.clamp(1, 3)) - 1];
    HStack::new()
        .width(Size::fill())
        .spacing(SPACE_2)
        .child(Text::new(network.name.clone()))
        .child(Spacer::new())
        .maybe_child(
            network
                .locked()
                .then(|| inked(Image::system(Symbol::LockFill))),
        )
        .child(inked(
            Image::data(bars).rendering_mode(TemplateRenderingMode::Template),
        ))
}

#[derive(PartialEq)]
pub struct Networks {
    pub wifi: Wifi,
}

impl Component for Networks {
    fn render(&self) -> impl IntoElement {
        let wifi = self.wifi;
        use_drop(move || wifi.close());
        use_side_effect(move || {
            let network = wifi.chosen_network();
            let (mut asked, mut failure) = (wifi.asked, wifi.failure);
            if let Some(network) = network {
                failure.set(None);
                if network.locked() && network.profile.is_none() {
                    asked.set(Some(Asked::Password(network)));
                }
            }
        });
        use_side_effect(move || {
            if let Feed::Ready(nm) = &*wifi.nm.feed.read() {
                wifi.follow(nm.networks.clone());
            }
        });
        if !matches!(&*wifi.nm.feed.read(), Feed::Ready(_)) {
            return Text::new(tr!("greetings-wifi-unavailable")).into_element();
        }
        let networks = wifi.shown.read().clone();
        let names = networks.iter().map(|network| network.name.clone());
        VStack::new()
            .cross_align(Alignment::Start)
            .spacing(SPACE_2)
            .child(
                List::new(tr!("greetings-wifi"), names.collect())
                    .style(|_| TableStyle {
                        row_height: GREETINGS_WIFI_ROW_HEIGHT,
                        ..list_style()
                    })
                    .row(move |index| {
                        network_row(&networks[index], wifi.chosen.read().contains(&index))
                    })
                    .selection(wifi.chosen)
                    .width(Size::px(GREETINGS_COLUMN_WIDTH))
                    .height(Size::px(GREETINGS_WIFI_LIST_HEIGHT)),
            )
            .maybe_child(
                wifi.asked
                    .read()
                    .is_none()
                    .then(|| sheet_footer(*wifi.joining.read(), *wifi.failure.read()))
                    .flatten(),
            )
            .into_element()
    }
}

fn labelled(label: &'static str, control: impl IntoElement) -> Element {
    HStack::new()
        .cross_align(Alignment::Center)
        .spacing(SPACE_2)
        .child(
            rect()
                .width(Size::px(GREETINGS_WIFI_LABEL_WIDTH))
                .cross_align(Alignment::End)
                .child(Text::new(label)),
        )
        .child(
            rect()
                .width(Size::px(GREETINGS_WIFI_FIELD_WIDTH))
                .child(control),
        )
        .into_element()
}

fn kind_name(security: Security) -> &'static str {
    match security {
        Security::Sae => "WPA3",
        Security::Wep => "WEP",
        Security::Open | Security::Enhanced => tr!("greetings-wifi-open"),
        Security::Personal | Security::Enterprise => "WPA2",
    }
}

#[derive(PartialEq)]
pub struct JoinSheet {
    pub wifi: Wifi,
    pub asked: Asked,
    pub advance: Callback<(), ()>,
}

impl Component for JoinSheet {
    fn render(&self) -> impl IntoElement {
        let wifi = self.wifi;
        let name = use_state(String::new);
        let kind = use_state(|| 0usize);
        let password = use_state(PasswordField::default);
        let revealed = use_state(|| false);
        let network = match &self.asked {
            Asked::Password(network) => network.clone(),
            Asked::OtherNetwork => Network {
                name: name.read().clone(),
                ssid: name.read().as_bytes().to_vec(),
                bars: 0,
                security: OTHER_KINDS[*kind.read()],
                access_point: OwnedObjectPath::default(),
                profile: None,
            },
        };
        let is_other = self.asked == Asked::OtherNetwork;
        let is_locked = network.locked();
        let joining = *wifi.joining.read();
        let ready = !joining && !network.ssid.is_empty() && (!is_locked || typed(password));
        let title = match is_other {
            true => tr!("greetings-wifi-other").to_owned(),
            false => tr!(
                "greetings-wifi-needs",
                network = network.name.clone(),
                kind = kind_name(network.security)
            ),
        };
        let join = {
            let advance = self.advance.clone();
            move |secret: Option<Zeroizing<String>>| {
                let mut password = password;
                password.write().reset();
                if ready {
                    wifi.join(network.clone(), secret, advance.clone())
                }
            }
        };
        let submit = join.clone();
        let fields = VStack::new()
            .cross_align(Alignment::Start)
            .spacing(SPACE_3)
            .child(Text::new(title).font(TITLE_3).bold(true).width(Size::px(
                GREETINGS_WIFI_LABEL_WIDTH + SPACE_2 + GREETINGS_WIFI_FIELD_WIDTH,
            )))
            .maybe_child(is_other.then(|| {
                Text::new(tr!("greetings-wifi-other-note"))
                    .font(FOOTNOTE)
                    .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
                    .width(Size::px(
                        GREETINGS_WIFI_LABEL_WIDTH + SPACE_2 + GREETINGS_WIFI_FIELD_WIDTH,
                    ))
            }))
            .maybe_child(is_other.then(|| {
                labelled(
                    tr!("greetings-wifi-name"),
                    TextField::new(name, tr!("greetings-wifi-network-name"))
                        .auto_focus(true)
                        .autocorrection_disabled(true)
                        .width(Size::fill()),
                )
            }))
            .maybe_child(is_other.then(|| {
                labelled(
                    tr!("greetings-wifi-security"),
                    OTHER_KINDS.iter().fold(
                        PopUpButton::new(tr!("greetings-wifi-security"), kind),
                        |popup, kind| popup.item(kind_name(*kind)),
                    ),
                )
            }))
            .maybe_child(is_locked.then(|| {
                labelled(
                    tr!("greetings-wifi-password"),
                    SecureField::new(password, tr!("greetings-wifi-password"))
                        .prompt("")
                        .revealed(*revealed.read())
                        .auto_focus(!is_other)
                        .width(Size::fill())
                        .on_submit(move |secret| submit(Some(secret))),
                )
            }))
            .maybe_child(
                is_locked
                    .then(|| labelled("", Checkbox::new(tr!("greetings-wifi-reveal"), revealed))),
            )
            .maybe_child(
                sheet_footer(joining, *wifi.failure.read()).map(|footer| labelled("", footer)),
            );
        VStack::new()
            .width(Size::px(
                GREETINGS_WIFI_SYMBOL
                    + GREETINGS_WIFI_SHEET_GAP
                    + GREETINGS_WIFI_LABEL_WIDTH
                    + SPACE_2
                    + GREETINGS_WIFI_FIELD_WIDTH,
            ))
            .spacing(GREETINGS_WIFI_SHEET_GAP)
            .child(
                HStack::new()
                    .cross_align(Alignment::Start)
                    .spacing(GREETINGS_WIFI_SHEET_GAP)
                    .child(
                        Image::system(Symbol::Wifi)
                            .size(GREETINGS_WIFI_SYMBOL)
                            .color(GREETINGS_SYMBOL_INK),
                    )
                    .child(fields),
            )
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| wifi.close(),
                    tr!("greetings-wifi-join"),
                    move |_| {
                        let mut password = password;
                        let secret = password.write().take();
                        join(secret.filter(|_| is_locked))
                    },
                )
                .confirm_disabled(!ready),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use services::nm::{Details, Service};

    #[test]
    fn wifi_is_asked_only_of_a_wifi_device_without_a_connection_unless_previewing() {
        let wifi = Nm {
            wifi: Some(OwnedObjectPath::try_from("/wifi").unwrap()),
            ..Nm::default()
        };
        assert!(is_needed(&Feed::Ready(wifi), false));
        assert!(!is_needed(&Feed::Ready(Nm::default()), false));
        assert!(!is_needed(&Feed::Missing, false));
        assert!(is_needed(&Feed::Missing, true));
    }

    #[test]
    fn wifi_is_not_asked_while_a_cable_is_connected() {
        let cable = Service {
            kind: 1,
            name: None,
            driver: String::new(),
            ordinal: 0,
            device: None,
            profiles: Vec::new(),
            link: Link::Connected,
            automatic: true,
            details: Details::default(),
        };
        let wired = Nm {
            wifi: Some(OwnedObjectPath::try_from("/wifi").unwrap()),
            services: vec![cable],
            ..Nm::default()
        };
        assert!(!is_needed(&Feed::Ready(wired), false));
    }

    #[test]
    fn the_chosen_network_stays_chosen_when_the_list_changes_around_it() {
        let named = |names: &[&str]| -> Vec<Network> {
            let network = |name: &&str| Network {
                ssid: name.as_bytes().to_vec(),
                ..simulated_nm().networks[0].clone()
            };
            names.iter().map(network).collect()
        };
        let shown = named(&["Guest", "Library"]);
        let latest = named(&["Cafe", "Guest", "Library"]);
        assert_eq!(followed(&shown, Some(1), &latest), Some(2));
        assert_eq!(followed(&shown, Some(1), &named(&["Guest"])), None);
        assert_eq!(followed(&shown, None, &latest), None);
    }
}
