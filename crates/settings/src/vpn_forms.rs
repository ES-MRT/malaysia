use std::collections::HashMap;
use std::path::PathBuf;

use bk::password::PasswordField;
use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use ctdesign::LIST_GROUP;
use services::bus::{Properties, get};
use services::nm::WIREGUARD;
use services::nm_profile::{
    self, CONNECTION, IPV4, IPV6, KEYRING, PLUGIN_VPN, SAVED, Settings, owned, put, put_automatic,
    put_or_clear,
};
use services::vpn::SERVICE_PREFIX;
use zbus::zvariant::OwnedObjectPath;
use zeroize::Zeroizing;

use crate::controls::{embedded, use_saving};
use crate::localize::tr;

const FILES: [&str; 8] = ["pem", "crt", "cer", "der", "p12", "pfx", "key", "tls"];
const KEY_LENGTH: usize = 44;
const SHOWN_ROWS: f32 = 10.0;
const LONGEST_INTERFACE: usize = 15;

type Label = fn() -> &'static str;

pub enum Entry {
    Text,
    Secret,
    File,
    Choice(&'static [(&'static str, Label)]),
}

pub struct Field {
    key: &'static str,
    label: Label,
    entry: Entry,
    required: bool,
    only: &'static [&'static str],
}

const fn field(key: &'static str, label: Label, entry: Entry) -> Field {
    Field {
        key,
        label,
        entry,
        required: false,
        only: &[],
    }
}

const fn required(key: &'static str, label: Label, entry: Entry) -> Field {
    Field {
        required: true,
        ..field(key, label, entry)
    }
}

impl Field {
    const fn only(self, only: &'static [&'static str]) -> Field {
        Field { only, ..self }
    }
}

pub struct Kind {
    pub id: &'static str,
    pub name: &'static str,
    fixed: &'static [(&'static str, &'static str)],
    fields: &'static [Field],
}

const OPENVPN: &[Field] = &[
    required("remote", || tr!("server"), Entry::Text),
    field(
        "connection-type",
        || tr!("authentication"),
        Entry::Choice(&[
            ("password", || tr!("authentication-password")),
            ("tls", || tr!("authentication-certificate")),
            ("password-tls", || tr!("authentication-both")),
        ]),
    ),
    required("username", || tr!("username"), Entry::Text).only(&["password", "password-tls"]),
    field("password", || tr!("password"), Entry::Secret).only(&["password", "password-tls"]),
    required("ca", || tr!("authority-certificate"), Entry::File),
    required("cert", || tr!("user-certificate"), Entry::File).only(&["tls", "password-tls"]),
    required("key", || tr!("private-key"), Entry::File).only(&["tls", "password-tls"]),
    field("cert-pass", || tr!("private-key-password"), Entry::Secret)
        .only(&["tls", "password-tls"]),
    field("port", || tr!("port"), Entry::Text),
    field(
        "proto-tcp",
        || tr!("protocol"),
        Entry::Choice(&[("", || "UDP"), ("yes", || "TCP")]),
    ),
];

const IKEV2: &[Field] = &[
    required("address", || tr!("server"), Entry::Text),
    field("remote-identity", || tr!("remote-id"), Entry::Text),
    field(
        "method",
        || tr!("authentication"),
        Entry::Choice(&[
            ("eap", || tr!("authentication-password")),
            ("cert", || tr!("authentication-certificate")),
            ("psk", || tr!("authentication-shared")),
        ]),
    ),
    required("user", || tr!("username"), Entry::Text).only(&["eap", "psk"]),
    field("password", || tr!("password"), Entry::Secret).only(&["eap", "psk", "cert"]),
    required("usercert", || tr!("user-certificate"), Entry::File).only(&["cert"]),
    required("userkey", || tr!("private-key"), Entry::File).only(&["cert"]),
    field("certificate", || tr!("authority-certificate"), Entry::File),
];

const L2TP: &[Field] = &[
    required("gateway", || tr!("server"), Entry::Text),
    required("user", || tr!("username"), Entry::Text),
    field("password", || tr!("password"), Entry::Secret),
    field("ipsec-psk", || tr!("shared-secret"), Entry::Secret),
];

const CISCO: &[Field] = &[
    required("IPSec gateway", || tr!("server"), Entry::Text),
    required("Xauth username", || tr!("username"), Entry::Text),
    field("Xauth password", || tr!("password"), Entry::Secret),
    required("IPSec ID", || tr!("group-name"), Entry::Text),
    field("IPSec secret", || tr!("shared-secret"), Entry::Secret),
];

const OPENCONNECT: &[Field] = &[
    required("gateway", || tr!("server"), Entry::Text),
    field(
        "protocol",
        || tr!("protocol"),
        Entry::Choice(&[
            ("anyconnect", || "Cisco AnyConnect"),
            ("gp", || "GlobalProtect"),
            ("fortinet", || "Fortinet"),
            ("pulse", || "Pulse Connect Secure"),
            ("nc", || "Juniper Network Connect"),
            ("f5", || "F5 BIG-IP"),
            ("array", || "Array Networks"),
        ]),
    ),
    field("cacert", || tr!("authority-certificate"), Entry::File),
    field("usercert", || tr!("user-certificate"), Entry::File),
    field("userkey", || tr!("private-key"), Entry::File),
];

pub static KINDS: [Kind; 5] = [
    Kind {
        id: "openvpn",
        name: "OpenVPN",
        fixed: &[("remote-cert-tls", "server")],
        fields: OPENVPN,
    },
    Kind {
        id: "strongswan",
        name: "IKEv2",
        fixed: &[("virtual", "yes"), ("cert-source", "file")],
        fields: IKEV2,
    },
    Kind {
        id: "l2tp",
        name: "L2TP/IPsec",
        fixed: &[
            ("user-auth-type", "password"),
            ("machine-auth-type", "psk"),
            ("ipsec-enabled", "yes"),
        ],
        fields: L2TP,
    },
    Kind {
        id: "vpnc",
        name: "Cisco IPSec",
        fixed: &[],
        fields: CISCO,
    },
    Kind {
        id: "openconnect",
        name: "OpenConnect",
        fixed: &[
            ("cookie-flags", "2"),
            ("gateway-flags", "2"),
            ("gwcert-flags", "2"),
        ],
        fields: OPENCONNECT,
    },
];

pub fn kind_of(service: &str) -> Option<&'static Kind> {
    let id = service.strip_prefix(SERVICE_PREFIX)?;
    KINDS.iter().find(|kind| kind.id == id)
}

type Values = HashMap<String, String>;

struct Typed {
    values: Values,
    secrets: Vec<(&'static str, Option<Zeroizing<String>>)>,
}

fn uses(field: &Field, fields: &[Field], values: &Values) -> bool {
    field.only.is_empty()
        || fields
            .iter()
            .filter(|other| matches!(other.entry, Entry::Choice(_)))
            .filter_map(|other| values.get(other.key))
            .any(|chosen| field.only.contains(&chosen.as_str()))
}

fn is_complete(kind: &Kind, values: &Values) -> bool {
    kind.fields
        .iter()
        .filter(|field| field.required && uses(field, kind.fields, values))
        .all(|field| values.get(field.key).is_some_and(|value| !value.is_empty()))
}

fn write_plugin(settings: &mut Settings, kind: &Kind, typed: Typed, is_new: bool) {
    let mut data: Values = settings
        .get(PLUGIN_VPN)
        .and_then(|vpn| get(vpn, "data"))
        .unwrap_or_default();
    for (key, value) in kind.fixed.iter().filter(|_| is_new) {
        data.insert((*key).to_owned(), (*value).to_owned());
    }
    let signs_in_otherwise = kind.fields.iter().any(|field| {
        matches!(field.entry, Entry::Choice(_))
            && data.get(field.key).map_or("", String::as_str)
                != typed.values.get(field.key).map_or("", String::as_str)
    });
    for field in kind.fields {
        let is_used = uses(field, kind.fields, &typed.values);
        if !is_used && !signs_in_otherwise {
            continue;
        }
        let value = typed.values.get(field.key).map(|value| value.trim());
        match value.filter(|value| !value.is_empty() && is_used) {
            Some(value) => _ = data.insert(field.key.to_owned(), value.to_owned()),
            None => _ = data.remove(field.key),
        }
    }
    let mut secrets = Values::new();
    for (key, secret) in typed.secrets {
        let flags = format!("{key}-flags");
        match secret {
            Some(secret) => {
                data.insert(flags, SAVED.to_string());
                secrets.insert(key.to_owned(), secret.as_str().to_owned());
            }
            None if is_new => _ = data.insert(flags, KEYRING.to_string()),
            None => {}
        }
    }
    put(
        settings,
        PLUGIN_VPN,
        "service-type",
        format!("{SERVICE_PREFIX}{}", kind.id),
    );
    put(settings, PLUGIN_VPN, "data", data);
    if !secrets.is_empty() {
        put(settings, PLUGIN_VPN, "secrets", secrets);
    }
}

#[derive(PartialEq)]
pub struct Target {
    pub profile: Option<OwnedObjectPath>,
    pub settings: std::rc::Rc<Settings>,
}

#[derive(Clone, Copy, PartialEq)]
struct Draft {
    text: State<String>,
    chosen: State<usize>,
    secret: State<PasswordField>,
}

fn text_row(label: &'static str, value: State<String>, required: bool) -> Row {
    let hint = match required {
        true => tr!("field-required"),
        false => tr!("field-optional"),
    };
    Row::new(label).control(
        TextField::new(value, label)
            .prompt(hint)
            .autocorrection_disabled(true),
    )
}

fn name_of(settings: &Settings, fallback: &str) -> String {
    match nm_profile::text(settings, CONNECTION, "id") {
        name if name.is_empty() => fallback.to_owned(),
        name => name,
    }
}

fn save(
    bus: &zbus::blocking::Connection,
    profile: Option<&OwnedObjectPath>,
    fresh: Settings,
    setting: &str,
    write: impl FnOnce(&mut Settings) -> bool,
) -> zbus::Result<()> {
    let mut settings = match profile {
        Some(profile) => nm_profile::read(bus, profile)?,
        None => fresh,
    };
    let has_secrets = write(&mut settings);
    match profile {
        None => nm_profile::add(bus, settings).map(drop),
        Some(profile) => {
            match has_secrets {
                true => nm_profile::save_with_secret(bus, profile, setting, settings)?,
                false => nm_profile::save(bus, profile, settings)?,
            }
            nm_profile::use_now(bus, profile)
        }
    }
}

#[derive(PartialEq)]
pub struct PluginForm {
    pub service: String,
    pub target: Target,
    pub open: State<bool>,
}

impl Component for PluginForm {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let saving = use_saving(open);
        let Some(kind) = kind_of(&self.service) else {
            return rect().into_element();
        };
        let edits = self.target.profile.is_some();
        let kept: Values = use_hook(|| {
            let vpn = self.target.settings.get(PLUGIN_VPN);
            vpn.and_then(|vpn| get(vpn, "data")).unwrap_or_default()
        });
        let name = use_state(|| name_of(&self.target.settings, kind.name));
        let drafts: Vec<Draft> = kind
            .fields
            .iter()
            .map(|field| Draft {
                text: use_state(|| kept.get(field.key).cloned().unwrap_or_default()),
                chosen: use_state(|| match field.entry {
                    Entry::Choice(choices) => choices
                        .iter()
                        .position(|(value, _)| {
                            kept.get(field.key).map_or("", String::as_str) == *value
                        })
                        .unwrap_or(match kept.contains_key(field.key) {
                            true => choices.len(),
                            false => 0,
                        }),
                    _ => 0,
                }),
                secret: use_state(PasswordField::default),
            })
            .collect();
        let mut choosing = use_state(|| false);
        let mut chosen_file = use_state(|| None::<State<String>>);
        let values: Values = kind
            .fields
            .iter()
            .zip(&drafts)
            .filter_map(|(field, draft)| {
                let value = match field.entry {
                    Entry::Choice(choices) => match choices.get(*draft.chosen.read()) {
                        Some((value, _)) => (*value).to_owned(),
                        None => kept[field.key].clone(),
                    },
                    Entry::Secret => return None,
                    _ => draft.text.read().clone(),
                };
                Some((field.key.to_owned(), value))
            })
            .collect();
        let mut section = Section::new().row(text_row(tr!("configuration-name"), name, true));
        for (field, draft) in kind.fields.iter().zip(&drafts) {
            if !uses(field, kind.fields, &values) {
                continue;
            }
            let label = (field.label)();
            section = section.row(match field.entry {
                Entry::Text => text_row(label, draft.text, field.required),
                Entry::Secret => Row::new(label).control(
                    SecureField::new(draft.secret, label).prompt(match edits {
                        true => tr!("secret-kept"),
                        false => tr!("asked-when-connecting"),
                    }),
                ),
                Entry::Choice(choices) => {
                    let popup = choices
                        .iter()
                        .fold(PopUpButton::new(label, draft.chosen), |popup, (_, name)| {
                            popup.item(name())
                        });
                    let other = kept
                        .get(field.key)
                        .filter(|kept| choices.iter().all(|(value, _)| value != kept));
                    Row::new(label).control(match other {
                        Some(other) => popup.item(other.clone()),
                        None => popup,
                    })
                }
                Entry::File => {
                    let path = draft.text;
                    let file = PathBuf::from(path.read().as_str());
                    let shown = file
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned());
                    Row::new(label)
                        .detail(shown.unwrap_or_else(|| tr!("none").to_owned()))
                        .control(Button::new(tr!("choose-file")).on_press(move |_| {
                            chosen_file.set(Some(path));
                            choosing.set(true);
                        }))
                }
            });
        }
        let ready = !name.read().trim().is_empty() && is_complete(kind, &values);
        let profile = self.target.profile.clone();
        let confirm = move |_| {
            let secrets: Vec<(&'static str, Option<Zeroizing<String>>)> = kind
                .fields
                .iter()
                .zip(&drafts)
                .filter(|(field, _)| {
                    matches!(field.entry, Entry::Secret) && uses(field, kind.fields, &values)
                })
                .map(|(field, draft)| (field.key, taken(draft.secret)))
                .collect();
            let typed = Typed {
                values: values.clone(),
                secrets,
            };
            let (name, profile) = (name.peek().trim().to_owned(), profile.clone());
            saving.run(move |bus| {
                let mut fresh = nm_profile::new(&name, PLUGIN_VPN);
                put_automatic(&mut fresh, false);
                save(bus, profile.as_ref(), fresh, PLUGIN_VPN, |settings| {
                    put(settings, CONNECTION, "id", name.clone());
                    let has_secrets = typed.secrets.iter().any(|(_, secret)| secret.is_some());
                    write_plugin(settings, kind, typed, !edits);
                    has_secrets
                })
            });
        };
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(kind.name).font(HEADLINE))
            .child(embedded(Form::new()).section(section))
            .maybe_child(saving.footer())
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| open.set(false),
                    if edits { tr!("ok") } else { tr!("create") },
                    confirm,
                )
                .confirm_disabled(!ready)
                .disabled(saving.working()),
            )
            .file_importer(
                choosing,
                FILES.map(ContentType::extension).to_vec(),
                false,
                move |files: Vec<PathBuf>| {
                    let path = *chosen_file.peek();
                    if let (Some(mut path), Some(file)) = (path, files.into_iter().next()) {
                        path.set(file.to_string_lossy().into_owned());
                    }
                },
            )
            .into_element()
    }
}

fn taken(mut field: State<PasswordField>) -> Option<Zeroizing<String>> {
    let secret = field.write().take().filter(|secret| !secret.is_empty());
    field.write().reset();
    secret
}

#[derive(Clone, Default, PartialEq)]
struct Peer {
    public: String,
    endpoint: String,
    allowed: String,
    alive: String,
}

#[derive(Clone, Copy, PartialEq)]
struct PeerDraft {
    kept: State<String>,
    public: State<String>,
    endpoint: State<String>,
    allowed: State<String>,
    alive: State<String>,
    shared: State<PasswordField>,
}

impl PeerDraft {
    fn new(peer: Peer) -> PeerDraft {
        PeerDraft {
            kept: State::create_global(peer.public.clone()),
            public: State::create_global(peer.public),
            endpoint: State::create_global(peer.endpoint),
            allowed: State::create_global(peer.allowed),
            alive: State::create_global(peer.alive),
            shared: State::create_global(PasswordField::default()),
        }
    }

    fn is_kept(&self) -> bool {
        let kept = self.kept.read();
        !kept.is_empty() && *kept == self.public.read().trim()
    }

    fn peer(&self) -> Peer {
        Peer {
            public: self.public.read().trim().to_owned(),
            endpoint: self.endpoint.read().trim().to_owned(),
            allowed: self.allowed.read().clone(),
            alive: self.alive.read().trim().to_owned(),
        }
    }
}

fn blank_peer() -> Peer {
    Peer {
        allowed: "0.0.0.0/0, ::/0".to_owned(),
        ..Peer::default()
    }
}

fn is_key(text: &str) -> bool {
    text.len() == KEY_LENGTH
        && text.ends_with('=')
        && text[..KEY_LENGTH - 1]
            .bytes()
            .all(|letter| letter.is_ascii_alphanumeric() || b"+/".contains(&letter))
}

fn listed(text: &str) -> impl Iterator<Item = &str> {
    text.split([',', ' ', '\n']).filter(|item| !item.is_empty())
}

fn network(text: &str) -> Option<(String, u32)> {
    let (address, prefix) = match text.split_once('/') {
        Some((address, prefix)) => (address, Some(prefix)),
        None => (text, None),
    };
    let address: std::net::IpAddr = address.parse().ok()?;
    let longest = if address.is_ipv4() { 32 } else { 128 };
    let prefix = match prefix {
        Some(prefix) => prefix.parse().ok().filter(|prefix| *prefix <= longest)?,
        None => longest,
    };
    Some((address.to_string(), prefix))
}

fn networks(text: &str) -> Option<Vec<(String, u32)>> {
    listed(text).map(network).collect()
}

fn is_endpoint(text: &str) -> bool {
    text.rsplit_once(':').is_some_and(|(host, port)| {
        !host.is_empty() && port.parse::<u16>().is_ok_and(|port| port != 0)
    })
}

impl Peer {
    fn read(values: &Properties) -> Peer {
        let allowed: Vec<String> = get(values, "allowed-ips").unwrap_or_default();
        Peer {
            public: get(values, "public-key").unwrap_or_default(),
            endpoint: get(values, "endpoint").unwrap_or_default(),
            allowed: allowed.join(", "),
            alive: match get::<u32>(values, "persistent-keepalive") {
                None | Some(0) => String::new(),
                Some(seconds) => seconds.to_string(),
            },
        }
    }

    fn is_valid(&self) -> bool {
        is_key(&self.public)
            && (self.endpoint.is_empty() || is_endpoint(&self.endpoint))
            && networks(&self.allowed).is_some()
            && (self.alive.is_empty() || self.alive.parse::<u16>().is_ok())
    }

    fn write(&self, shared: Option<Zeroizing<String>>, kept: Option<&Properties>) -> Properties {
        let allowed: Vec<String> = networks(&self.allowed)
            .unwrap_or_default()
            .into_iter()
            .map(|(address, prefix)| format!("{address}/{prefix}"))
            .collect();
        let mut values: Properties = [
            ("public-key", owned(self.public.clone())),
            ("allowed-ips", owned(allowed)),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect();
        if !self.endpoint.is_empty() {
            values.insert("endpoint".to_owned(), owned(self.endpoint.clone()));
        }
        if let Ok(seconds) = self.alive.parse::<u32>() {
            values.insert("persistent-keepalive".to_owned(), owned(seconds));
        }
        let flags: Option<u32> = kept.and_then(|kept| get(kept, "preshared-key-flags"));
        let flags = if shared.is_some() { Some(SAVED) } else { flags };
        if let Some(flags) = flags {
            values.insert("preshared-key-flags".to_owned(), owned(flags));
        }
        if let Some(shared) = shared {
            values.insert(
                "preshared-key".to_owned(),
                owned(shared.as_str().to_owned()),
            );
        }
        values
    }
}

fn interface_name(name: &str, is_taken: impl Fn(&str) -> bool) -> String {
    let plain: String = name
        .to_lowercase()
        .chars()
        .filter(|letter| letter.is_ascii_alphanumeric() || *letter == '-')
        .take(LONGEST_INTERFACE - 2)
        .collect();
    let plain = if plain.is_empty() {
        "wg".to_owned()
    } else {
        plain
    };
    std::iter::once(plain.clone())
        .chain((0..100).map(|number| format!("{plain}{number}")))
        .find(|name| !is_taken(name))
        .unwrap_or(plain)
}

struct Tunnel {
    addresses: Vec<(String, u32)>,
    dns: Vec<String>,
    port: u32,
    mtu: u32,
    key: Option<Zeroizing<String>>,
    peers: Vec<(Peer, Option<Zeroizing<String>>)>,
}

impl Tunnel {
    fn write(self, settings: &mut Settings) {
        for (family, v4) in [(IPV4, true), (IPV6, false)] {
            let own = |address: &str| address.contains(':') != v4;
            let addresses: Vec<Properties> = self
                .addresses
                .iter()
                .filter(|(address, _)| own(address))
                .map(|(address, prefix)| {
                    Properties::from([
                        ("address".to_owned(), owned(address.clone())),
                        ("prefix".to_owned(), owned(*prefix)),
                    ])
                })
                .collect();
            let used = !addresses.is_empty();
            let dns: Vec<String> = self
                .dns
                .iter()
                .filter(|server| used && own(server))
                .cloned()
                .collect();
            let method = if used { "manual" } else { "disabled" };
            put(settings, family, "method", method.to_owned());
            put(settings, family, "address-data", addresses);
            put(settings, family, "dns-data", dns);
        }
        let kept: Vec<Properties> = settings
            .get(WIREGUARD)
            .and_then(|tunnel| get(tunnel, "peers"))
            .unwrap_or_default();
        let peers: Vec<Properties> = self
            .peers
            .into_iter()
            .map(|(peer, shared)| {
                let kept = kept
                    .iter()
                    .find(|kept| get::<String>(kept, "public-key").as_ref() == Some(&peer.public));
                peer.write(shared, kept)
            })
            .collect();
        put(settings, WIREGUARD, "peers", peers);
        put(settings, WIREGUARD, "listen-port", self.port);
        put(settings, WIREGUARD, "mtu", self.mtu);
        if let Some(key) = self.key {
            put(settings, WIREGUARD, "private-key-flags", SAVED);
            put_or_clear(settings, WIREGUARD, "private-key", &key);
        }
    }
}

fn number(text: &str, highest: u32) -> Option<u32> {
    match text.trim() {
        "" => Some(0),
        text => text.parse().ok().filter(|number| *number <= highest),
    }
}

#[derive(PartialEq)]
pub struct WireguardForm {
    pub target: Target,
    pub open: State<bool>,
}

impl Component for WireguardForm {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let saving = use_saving(open);
        let edits = self.target.profile.is_some();
        let settings = self.target.settings.clone();
        let tunnel = settings.get(WIREGUARD);
        let list = |setting: &str, key: &str| -> Vec<String> {
            settings
                .get(setting)
                .and_then(|values| get(values, key))
                .unwrap_or_default()
        };
        let count = |key: &str| match tunnel.and_then(|tunnel| get::<u32>(tunnel, key)) {
            None | Some(0) => String::new(),
            Some(number) => number.to_string(),
        };
        let name = use_state(|| name_of(&settings, "WireGuard"));
        let key = use_state(PasswordField::default);
        let addresses = use_state(|| {
            let all = [IPV4, IPV6].into_iter().flat_map(|family| {
                settings
                    .get(family)
                    .and_then(|values| get::<Vec<Properties>>(values, "address-data"))
                    .unwrap_or_default()
            });
            let all = all.filter_map(|address| {
                let own: String = get(&address, "address")?;
                Some(format!("{own}/{}", get::<u32>(&address, "prefix")?))
            });
            all.collect::<Vec<String>>().join(", ")
        });
        let dns = use_state(|| {
            [list(IPV4, "dns-data"), list(IPV6, "dns-data")]
                .concat()
                .join(", ")
        });
        let port = use_state(|| count("listen-port"));
        let mtu = use_state(|| count("mtu"));
        let mut peers = use_state(|| {
            let kept: Vec<Properties> = tunnel
                .and_then(|tunnel| get(tunnel, "peers"))
                .unwrap_or_default();
            match kept.is_empty() {
                true => vec![PeerDraft::new(blank_peer())],
                false => kept
                    .iter()
                    .map(|peer| PeerDraft::new(Peer::read(peer)))
                    .collect(),
            }
        });
        let drafts = peers.read().clone();
        let mut form = embedded(Form::new()).section(
            Section::new()
                .row(text_row(tr!("configuration-name"), name, true))
                .row(Row::new(tr!("private-key")).control(
                    SecureField::new(key, tr!("private-key")).prompt(match edits {
                        true => tr!("secret-kept"),
                        false => tr!("field-required"),
                    }),
                ))
                .row(text_row(tr!("addresses"), addresses, true))
                .row(text_row(tr!("dns-servers"), dns, false))
                .row(Row::new(tr!("listen-port")).control(
                    TextField::new(port, tr!("listen-port")).prompt(tr!("field-automatic")),
                ))
                .row(
                    Row::new(tr!("mtu"))
                        .control(TextField::new(mtu, tr!("mtu")).prompt(tr!("field-automatic"))),
                ),
        );
        for (place, peer) in drafts.iter().enumerate() {
            let number = place + 1;
            let mut header = HStack::new()
                .cross_align(Alignment::Center)
                .child(
                    Text::new(tr!("peer", number = number)).font(FormStyle::tengen().header_font),
                )
                .child(Spacer::new());
            if drafts.len() > 1 {
                header = header.child(IconButton::new(Symbol::XMark, tr!("remove-peer")).on_press(
                    move |_| {
                        peers.write().remove(place);
                    },
                ));
            }
            form = form.section(
                Section::new()
                    .header(header)
                    .row(text_row(tr!("public-key"), peer.public, true))
                    .row(Row::new(tr!("preshared-key")).control(
                        SecureField::new(peer.shared, tr!("preshared-key")).prompt(
                            match peer.is_kept() {
                                true => tr!("secret-kept"),
                                false => tr!("field-optional"),
                            },
                        ),
                    ))
                    .row(text_row(tr!("endpoint"), peer.endpoint, false))
                    .row(text_row(tr!("allowed-ips"), peer.allowed, false))
                    .row(text_row(tr!("keepalive"), peer.alive, false)),
            );
        }
        let typed_key = !key.read().masked().is_empty();
        let ready = !name.read().trim().is_empty()
            && (edits || typed_key)
            && networks(&addresses.read()).is_some_and(|list| !list.is_empty())
            && listed(&dns.read()).all(|server| server.parse::<std::net::IpAddr>().is_ok())
            && number(&port.read(), u16::MAX.into()).is_some()
            && number(&mtu.read(), u16::MAX.into()).is_some()
            && drafts.iter().all(|peer| peer.peer().is_valid());
        let profile = self.target.profile.clone();
        let mut failed = saving.failed;
        let confirm = move |_| {
            let key = taken(key);
            let peers: Vec<(Peer, Option<Zeroizing<String>>)> = drafts
                .iter()
                .map(|peer| (peer.peer(), taken(peer.shared)))
                .collect();
            let secrets = key
                .iter()
                .chain(peers.iter().filter_map(|(_, shared)| shared.as_ref()));
            let mut secrets = secrets.peekable();
            let has_secrets = secrets.peek().is_some();
            if !secrets.all(|secret| is_key(secret)) {
                return failed.set(Some(tr!("wrong-key").to_owned()));
            }
            let tunnel = Tunnel {
                addresses: networks(&addresses.peek()).unwrap_or_default(),
                dns: listed(&dns.peek()).map(str::to_owned).collect(),
                port: number(&port.peek(), u16::MAX.into()).unwrap_or_default(),
                mtu: number(&mtu.peek(), u16::MAX.into()).unwrap_or_default(),
                key,
                peers,
            };
            let (name, profile) = (name.peek().trim().to_owned(), profile.clone());
            saving.run(move |bus| {
                let mut fresh = nm_profile::new(&name, WIREGUARD);
                put_automatic(&mut fresh, false);
                let interface = interface_name(&name, |name| {
                    std::path::Path::new("/sys/class/net").join(name).exists()
                });
                put(&mut fresh, CONNECTION, "interface-name", interface);
                save(bus, profile.as_ref(), fresh, WIREGUARD, |settings| {
                    put(settings, CONNECTION, "id", name.clone());
                    tunnel.write(settings);
                    has_secrets
                })
            });
        };
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new("WireGuard").font(HEADLINE))
            .child(match peers.read().len() {
                0 | 1 => form.into_element(),
                _ => ScrollView::new()
                    .width(Size::fill())
                    .height(Size::px(LIST_GROUP.row_min_height * SHOWN_ROWS))
                    .child(form)
                    .into_element(),
            })
            .maybe_child(saving.footer())
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| open.set(false),
                    if edits { tr!("ok") } else { tr!("create") },
                    confirm,
                )
                .leading(Button::new(tr!("add-peer")).on_press(move |_| {
                    peers.write().push(PeerDraft::new(blank_peer()));
                }))
                .confirm_disabled(!ready)
                .disabled(saving.working()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(pairs: &[(&str, &str)]) -> Values {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn a_configuration_is_complete_with_what_its_way_to_sign_in_needs() {
        let openvpn = kind_of("org.freedesktop.NetworkManager.openvpn").unwrap();
        let mut typed = values(&[
            ("remote", "vpn.example"),
            ("connection-type", "password"),
            ("ca", "/ca.pem"),
        ]);
        assert!(!is_complete(openvpn, &typed));
        typed.insert("username".into(), "ana".into());
        assert!(is_complete(openvpn, &typed));
        typed.insert("connection-type".into(), "tls".into());
        assert!(!is_complete(openvpn, &typed));
    }

    #[test]
    fn a_changed_way_to_sign_in_drops_its_fields_and_keeps_what_the_form_does_not_show() {
        let openvpn = kind_of("org.freedesktop.NetworkManager.openvpn").unwrap();
        let mut settings = Settings::new();
        let kept = values(&[("username", "ana"), ("cipher", "AES-256-GCM")]);
        put(&mut settings, PLUGIN_VPN, "data", kept);
        let typed = Typed {
            values: values(&[("connection-type", "tls"), ("username", "ana")]),
            secrets: vec![("cert-pass", None)],
        };
        write_plugin(&mut settings, openvpn, typed, false);
        let data: Values = get(&settings[PLUGIN_VPN], "data").unwrap();
        assert!(!data.contains_key("username"));
        assert_eq!(data["cipher"], "AES-256-GCM");
        assert!(!settings[PLUGIN_VPN].contains_key("secrets"));
    }

    #[test]
    fn only_a_new_configuration_gets_the_choices_the_form_does_not_show() {
        let l2tp = kind_of("org.freedesktop.NetworkManager.l2tp").unwrap();
        let typed = || Typed {
            values: values(&[("gateway", "vpn.example"), ("user", "ana")]),
            secrets: vec![("password", None)],
        };
        let mut made = Settings::new();
        write_plugin(&mut made, l2tp, typed(), true);
        let data: Values = get(&made[PLUGIN_VPN], "data").unwrap();
        assert_eq!(data["ipsec-enabled"], "yes");
        assert_eq!(data["password-flags"], KEYRING.to_string());
        let mut kept = Settings::new();
        let plain = values(&[("gateway", "vpn.example"), ("user", "ana")]);
        put(&mut kept, PLUGIN_VPN, "data", plain.clone());
        write_plugin(&mut kept, l2tp, typed(), false);
        assert_eq!(get::<Values>(&kept[PLUGIN_VPN], "data"), Some(plain));
    }

    #[test]
    fn a_way_to_sign_in_the_form_does_not_know_keeps_all_its_fields() {
        let ikev2 = kind_of("org.freedesktop.NetworkManager.strongswan").unwrap();
        let agent = values(&[
            ("address", "vpn.example"),
            ("method", "agent"),
            ("usercert", "/ana.pem"),
        ]);
        let mut settings = Settings::new();
        put(&mut settings, PLUGIN_VPN, "data", agent.clone());
        let typed = Typed {
            values: agent.clone(),
            secrets: Vec::new(),
        };
        write_plugin(&mut settings, ikev2, typed, false);
        assert_eq!(get::<Values>(&settings[PLUGIN_VPN], "data"), Some(agent));
    }

    #[test]
    fn wireguard_takes_only_whole_keys_real_networks_and_an_endpoint_with_its_port() {
        assert!(is_key("xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg="));
        assert!(!is_key("xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg"));
        assert!(!is_key("ñTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8D="));
        assert_eq!(
            networks("10.0.0.2/24, fd00::2"),
            Some(vec![("10.0.0.2".into(), 24), ("fd00::2".into(), 128)])
        );
        assert_eq!(networks("10.0.0.2/33"), None);
        assert!(is_endpoint("[2001:db8::1]:51820") && !is_endpoint("vpn.example"));
    }

    #[test]
    fn an_interface_name_fits_the_kernel_and_is_not_repeated() {
        assert_eq!(interface_name("Casa de Ana", |_| false), "casadeana");
        assert_eq!(interface_name("Ñ", |name| name == "wg"), "wg0");
        let long = interface_name("una red con un nombre largo", |name| !name.ends_with('7'));
        assert!(long.len() <= LONGEST_INTERFACE, "{long}");
    }
}
