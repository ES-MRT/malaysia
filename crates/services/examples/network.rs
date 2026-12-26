use std::collections::HashMap;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use services::bus::{Properties, get};
use services::nm::{AGENT_PATH, AgentError, Asks, Join, Joined, Link, Security, TUNNEL, WIREGUARD};
use services::nm_profile::{
    self, ASKED, CONNECTION, ENTERPRISE, ETHERNET_TYPE, IPV4, KEYRING, PLUGIN_VPN, SAVED, Settings,
    owned, put, text,
};
use services::vpn::SERVICE_PREFIX;
use services::{bluez, bus, firewall, nm};
use zbus::blocking::{Connection, MessageIterator, connection::Builder};
use zbus::export::serde::Serialize;
use zbus::message::{Message, Type};
use zbus::zvariant::{DynamicDeserialize, DynamicType, OwnedObjectPath, OwnedValue, Value};
use zeroize::Zeroizing;

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const WIRED: &str = "org.freedesktop.NetworkManager.Device.Wired";
const POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const IP4: &str = "org.freedesktop.NetworkManager.IP4Config";
const IP6: &str = "org.freedesktop.NetworkManager.IP6Config";
const AGENT: &str = "org.freedesktop.NetworkManager.SecretAgent";
const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const BT_DEVICE: &str = "org.bluez.Device1";
const BT_BATTERY: &str = "org.bluez.Battery1";
const BT_AGENT: &str = "org.bluez.Agent1";
const HCI: &str = "/org/bluez/hci0";
const FIREWALLD: &str = "org.fedoraproject.FirewallD1";
const FIREWALLD_ZONE: &str = "/org/fedoraproject/FirewallD1/config/zone/";
const SYSTEMD: &str = "org.freedesktop.systemd1";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const WIFI: &str = "802-11-wireless";
const SECURITY: &str = "802-11-wireless-security";
const ASSIGNED: &str = "assigned-mac-address";
const CLONED: &str = "cloned-mac-address";
const MADE_BY_ANOTHER_APP: u32 = 0x1 | 0x2 | 0x8;
const MAY_ASK: u32 = 0x1;
const WANTS_NEW: u32 = 0x2;
const PERSON_LOOKS: u32 = 0x4;
const RIGHT: &str = "correct horse";
const PASSKEY: u32 = 4217;
const SECRETS: [&str; 6] = [
    "psk",
    "wep-key0",
    "password",
    "private-key",
    "secrets",
    "private-key-password",
];

type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;

fn path(text: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(text.to_owned()).expect("a valid path")
}

fn values(pairs: Vec<(&str, OwnedValue)>) -> Properties {
    pairs
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}

fn dictionaries(list: Vec<Properties>) -> OwnedValue {
    owned(list)
}

struct Zone {
    services: Vec<String>,
    hides: bool,
}

struct World {
    own: Weak<Mutex<World>>,
    bus: Connection,
    objects: Objects,
    secrets: HashMap<OwnedObjectPath, Settings>,
    profiles: HashMap<OwnedObjectPath, Settings>,
    agents: Vec<String>,
    pairing_agent: Option<(String, OwnedObjectPath)>,
    zones: HashMap<String, Zone>,
    zone: String,
    made: u32,
}

fn say(text: impl std::fmt::Display) {
    println!("{text}");
}

impl World {
    fn new(bus: Connection, own: Weak<Mutex<World>>) -> World {
        let zone = |services: &[&str]| Zone {
            services: services.iter().map(|name| (*name).to_owned()).collect(),
            hides: false,
        };
        let mut world = World {
            own,
            bus,
            objects: Objects::new(),
            secrets: HashMap::new(),
            profiles: HashMap::new(),
            agents: Vec::new(),
            pairing_agent: None,
            zones: HashMap::from([
                ("drop".to_owned(), zone(&[])),
                ("home".to_owned(), zone(&["ssh", "mdns", "samba"])),
                ("public".to_owned(), zone(&["ssh", "mdns"])),
            ]),
            zone: "public".to_owned(),
            made: 0,
        };
        world.fill();
        world
    }

    fn put(&mut self, object: &str, interface: &str, properties: Vec<(&str, OwnedValue)>) {
        self.objects
            .entry(path(object))
            .or_default()
            .insert(interface.to_owned(), values(properties));
    }

    fn device(&mut self, number: u32, kind: u32, name: &str, driver: &str, hardware: &str) {
        let object = format!("{NM_PATH}/Devices/{number}");
        self.put(
            &object,
            DEVICE,
            vec![
                ("Interface", owned(name.to_owned())),
                ("DeviceType", owned(kind)),
                ("State", owned(30u32)),
                ("Driver", owned(driver.to_owned())),
                ("HwAddress", owned(hardware.to_owned())),
                ("ActiveConnection", owned(path("/"))),
                ("Ip4Config", owned(path("/"))),
                ("Ip6Config", owned(path("/"))),
            ],
        );
        match kind {
            2 => self.put(
                &object,
                WIRELESS,
                vec![
                    ("ActiveAccessPoint", owned(path("/"))),
                    (
                        "AccessPoints",
                        owned(
                            (1..=5)
                                .map(|point| path(&format!("{NM_PATH}/AccessPoint/{point}")))
                                .collect::<Vec<_>>(),
                        ),
                    ),
                    ("LastScan", owned(1i64)),
                    ("Bitrate", owned(866_000u32)),
                    ("WirelessCapabilities", owned(0x40u32)),
                ],
            ),
            _ => self.put(&object, WIRED, vec![("Speed", owned(1000u32))]),
        }
    }

    fn point(&mut self, number: u32, name: &str, strength: u8, flags: u32, keys: u32) {
        self.put(
            &format!("{NM_PATH}/AccessPoint/{number}"),
            POINT,
            vec![
                ("Ssid", owned(name.as_bytes().to_vec())),
                ("Strength", owned(strength)),
                ("Flags", owned(flags)),
                ("WpaFlags", owned(0u32)),
                ("RsnFlags", owned(keys)),
            ],
        );
    }

    fn fill(&mut self) {
        self.put(
            NM_PATH,
            NM,
            vec![
                ("WirelessEnabled", owned(true)),
                ("ActiveConnections", owned(Vec::<OwnedObjectPath>::new())),
            ],
        );
        self.device(1, 2, "wlan0", "iwlwifi", "02:00:00:00:00:01");
        self.device(2, 1, "enp1s0", "r8169", "02:00:00:00:00:02");
        self.device(3, 1, "enp2s0u1", "ax88179_178a", "02:00:00:00:00:03");
        self.device(4, 1, "thunderbolt0", "thunderbolt-net", "02:00:00:00:00:04");
        self.device(5, 1, "eth1", "ipheth", "02:00:00:00:00:05");
        self.point(1, "Taller", 90, 1, 0x100);
        self.point(2, "Oficina", 70, 1, 0x200);
        self.point(3, "Biblioteca", 60, 0, 0);
        self.point(4, "Estudio WPA3", 40, 1, 0x400);
        self.point(5, "Vecinos", 20, 1, 0x100);
        let mut wifi = nm_profile::new("Taller", WIFI);
        put(&mut wifi, WIFI, "ssid", b"Taller".to_vec());
        put(&mut wifi, SECURITY, "key-mgmt", "wpa-psk".to_owned());
        put(&mut wifi, SECURITY, "psk", RIGHT.to_owned());
        let wifi = self.add(wifi);
        let mut wired = nm_profile::new("Ethernet Dock", ETHERNET_TYPE);
        put(
            &mut wired,
            CONNECTION,
            "interface-name",
            "enp1s0".to_owned(),
        );
        self.add(wired);
        let mut tunnel = nm_profile::new("Casa", WIREGUARD);
        put(&mut tunnel, CONNECTION, "autoconnect", false);
        put(&mut tunnel, CONNECTION, "interface-name", "casa".to_owned());
        put(
            &mut tunnel,
            WIREGUARD,
            "private-key",
            format!("{}=", "a".repeat(43)),
        );
        let peer = values(vec![
            ("public-key", owned(format!("{}=", "b".repeat(43)))),
            ("endpoint", owned("vpn.example:51820".to_owned())),
            ("allowed-ips", owned(vec!["0.0.0.0/0".to_owned()])),
            ("preshared-key", owned(format!("{}=", "c".repeat(43)))),
        ]);
        put(&mut tunnel, WIREGUARD, "peers", vec![peer]);
        put(&mut tunnel, IPV4, "method", "manual".to_owned());
        let own = values(vec![
            ("address", owned("10.0.0.2".to_owned())),
            ("prefix", owned(32u32)),
        ]);
        put(&mut tunnel, IPV4, "address-data", dictionaries(vec![own]));
        self.add(tunnel);
        let mut work = nm_profile::new("Trabajo", PLUGIN_VPN);
        let service = format!("{SERVICE_PREFIX}openvpn");
        put(&mut work, PLUGIN_VPN, "service-type", service);
        let data = [
            ("remote", "vpn.example"),
            ("connection-type", "password"),
            ("username", "ana"),
            ("ca", "/etc/ssl/ca.pem"),
            ("password-flags", "1"),
        ];
        let data: HashMap<String, String> = data
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();
        put(&mut work, PLUGIN_VPN, "data", data);
        self.add(work);
        for (number, name, kind, mode) in [
            (6, "wg0-mullvad", WIREGUARD, 0u32),
            (7, "nordtun", TUNNEL, 1),
            (8, "vnet0", TUNNEL, 2),
        ] {
            let mut made = nm_profile::new(name, kind);
            put(&mut made, CONNECTION, "interface-name", name.to_owned());
            if kind == TUNNEL {
                put(&mut made, TUNNEL, "mode", mode);
            }
            let made = self.add(made);
            self.change(&made, PROFILE, "Flags", owned(MADE_BY_ANOTHER_APP));
            let device = format!("{NM_PATH}/Devices/{number}");
            self.device(number, if kind == TUNNEL { 16 } else { 29 }, name, kind, "");
            self.activate(&made, &path(&device), 2, 0);
        }
        self.activate(&wifi, &path(&format!("{NM_PATH}/Devices/1")), 2, 0);

        self.put(
            HCI,
            ADAPTER,
            vec![
                ("Alias", owned("malaysia".to_owned())),
                ("Powered", owned(true)),
                ("Discovering", owned(false)),
                ("Discoverable", owned(false)),
            ],
        );
        for (address, name, icon, paired, battery) in [
            (
                "02_11",
                "Teclado de Ana",
                "input-keyboard",
                true,
                Some(80u8),
            ),
            ("02_12", "Audífonos", "audio-headphones", true, None),
            ("02_13", "Teclado numérico", "input-keyboard", false, None),
            ("02_14", "Teléfono", "phone", false, None),
            ("02_15", "Bocina antigua", "audio-card", false, None),
        ] {
            let object = format!("{HCI}/dev_{address}");
            self.put(
                &object,
                BT_DEVICE,
                vec![
                    ("Name", owned(name.to_owned())),
                    ("Alias", owned(name.to_owned())),
                    (
                        "Address",
                        owned(format!("02:00:00:00:00:{}", &address[3..])),
                    ),
                    ("Icon", owned(icon.to_owned())),
                    ("Paired", owned(paired)),
                    ("Trusted", owned(paired)),
                    ("Connected", owned(battery.is_some())),
                    ("Adapter", owned(path(HCI))),
                ],
            );
            if let Some(level) = battery {
                self.put(&object, BT_BATTERY, vec![("Percentage", owned(level))]);
            }
        }
    }

    fn signal(
        &self,
        object: &str,
        interface: &str,
        name: &str,
        body: &(impl Serialize + DynamicType),
    ) {
        let sent = self
            .bus
            .emit_signal(None::<&str>, object, interface, name, body);
        if let Err(error) = sent {
            eprintln!("{name}: {error}");
        }
    }

    fn change(&mut self, object: &str, interface: &str, key: &str, value: OwnedValue) {
        let own = self.objects.entry(path(object)).or_default();
        own.entry(interface.to_owned())
            .or_default()
            .insert(key.to_owned(), value.try_clone().expect("a plain value"));
        let changed = HashMap::from([(key, value)]);
        let body = (interface, changed, Vec::<&str>::new());
        self.signal(object, PROPERTIES, "PropertiesChanged", &body);
    }

    fn property<T: TryFrom<OwnedValue>>(
        &self,
        object: &str,
        interface: &str,
        key: &str,
    ) -> Option<T> {
        get(self.objects.get(&path(object))?.get(interface)?, key)
    }

    fn next(&mut self) -> u32 {
        self.made += 1;
        self.made
    }

    fn add(&mut self, mut settings: Settings) -> OwnedObjectPath {
        let number = self.next();
        let object = path(&format!("{NM_PATH}/Settings/{number}"));
        put(
            &mut settings,
            CONNECTION,
            "uuid",
            format!("00000000-0000-4000-8000-{number:012}"),
        );
        self.objects.entry(object.clone()).or_default().insert(
            PROFILE.to_owned(),
            values(vec![("Flags", owned(0u32)), ("Unsaved", owned(false))]),
        );
        self.store(&object, settings, false);
        let body = (&object,);
        self.signal(
            &format!("{NM_PATH}/Settings"),
            "org.freedesktop.NetworkManager.Settings",
            "NewConnection",
            &body,
        );
        object
    }

    fn store(&mut self, object: &OwnedObjectPath, mut settings: Settings, keeps: bool) {
        let mut secrets = Settings::new();
        let mut for_agents = copy(&settings);
        let mut left_to_agents = false;
        for (setting, all) in &mut settings {
            if let Some(old) = all.remove(CLONED) {
                let old: Vec<u8> = old.try_into().unwrap_or_default();
                all.insert(
                    ASSIGNED.to_owned(),
                    owned(String::from_utf8_lossy(&old).into_owned()),
                );
            }
            let kept: Vec<String> = all
                .keys()
                .filter(|key| SECRETS.contains(&key.as_str()))
                .cloned()
                .collect();
            for key in kept {
                let Some(secret) = all.remove(&key) else {
                    continue;
                };
                let flags: Option<u32> = get(all, &format!("{key}-flags"));
                left_to_agents |= flags == Some(KEYRING);
                if flags.is_none_or(|flags| flags == SAVED) {
                    if let Some(own) = for_agents.get_mut(setting) {
                        own.remove(&key);
                    }
                    secrets
                        .entry(setting.clone())
                        .or_default()
                        .insert(key, secret);
                }
            }
        }
        if let Some(tunnel) = settings.get_mut(WIREGUARD) {
            let mut peers: Vec<Properties> = get(tunnel, "peers").unwrap_or_default();
            let mut private: Vec<Properties> = Vec::new();
            for peer in &mut peers {
                if let Some(shared) = peer.remove("preshared-key") {
                    let public: String = get(peer, "public-key").unwrap_or_default();
                    private.push(values(vec![
                        ("public-key", owned(public)),
                        ("preshared-key", shared),
                    ]));
                }
            }
            tunnel.insert("peers".to_owned(), owned(peers));
            if !private.is_empty() {
                let own = secrets.entry(WIREGUARD.to_owned()).or_default();
                own.insert("peers".to_owned(), owned(private));
            }
        }
        if left_to_agents || !(keeps && secrets.is_empty()) {
            self.secrets.insert(object.clone(), secrets);
        }
        self.profiles.insert(object.clone(), settings);
        if left_to_agents {
            let (bus, agents, object) = (self.bus.clone(), self.agents.clone(), object.clone());
            std::thread::spawn(move || {
                let kept = agents.iter().any(|agent| {
                    let agent = Some(agent.as_str());
                    let body = (&for_agents, &object);
                    bus.call_method(agent, AGENT_PATH, Some(AGENT), "SaveSecrets", &body)
                        .is_ok()
                });
                say(format!("SaveSecrets of {object}: {kept}"));
            });
        }
    }

    fn agents_for(&self, sender: &str) -> Vec<String> {
        let mut agents = self.agents.clone();
        agents.sort_by_key(|agent| agent != sender);
        agents
    }

    fn forget(&mut self, object: &OwnedObjectPath) {
        let gone: Vec<OwnedObjectPath> = self.running(object).into_iter().collect();
        for active in gone {
            self.deactivate(&active, 0);
        }
        self.profiles.remove(object);
        self.secrets.remove(object);
        self.objects.remove(object);
        self.signal(object, PROFILE, "Removed", &());
        self.signal(
            &format!("{NM_PATH}/Settings"),
            "org.freedesktop.NetworkManager.Settings",
            "ConnectionRemoved",
            &(object,),
        );
    }

    fn running(&self, profile: &OwnedObjectPath) -> Option<OwnedObjectPath> {
        self.objects
            .iter()
            .find(|(_, interfaces)| {
                interfaces
                    .get(ACTIVE)
                    .and_then(|active| get::<OwnedObjectPath>(active, "Connection"))
                    .as_ref()
                    == Some(profile)
            })
            .map(|(path, _)| path.clone())
    }

    fn device_for(&self, settings: &Settings) -> OwnedObjectPath {
        let kind = text(settings, CONNECTION, "type");
        let wanted = text(settings, CONNECTION, "interface-name");
        let number = match kind.as_str() {
            WIFI => 1,
            _ => (2..=5)
                .find(|number| {
                    let object = format!("{NM_PATH}/Devices/{number}");
                    self.property::<String>(&object, DEVICE, "Interface")
                        .as_ref()
                        == Some(&wanted)
                })
                .unwrap_or(2),
        };
        path(&format!("{NM_PATH}/Devices/{number}"))
    }

    fn activate(
        &mut self,
        profile: &OwnedObjectPath,
        device: &OwnedObjectPath,
        state: u32,
        reason: u32,
    ) -> OwnedObjectPath {
        if let Some(active) = self.running(profile) {
            self.deactivate(&active, 0);
        }
        let number = self.next();
        let active = path(&format!("{NM_PATH}/ActiveConnection/{number}"));
        let settings = &self.profiles[profile];
        let kind = text(settings, CONNECTION, "type");
        let is_vpn = [PLUGIN_VPN, WIREGUARD].contains(&kind.as_str());
        let (config4, config6) = (
            format!("{NM_PATH}/IP4Config/{number}"),
            format!("{NM_PATH}/IP6Config/{number}"),
        );
        let ssid: Vec<u8> = settings
            .get(WIFI)
            .and_then(|wifi| get(wifi, "ssid"))
            .unwrap_or_default();
        let manual = nm_profile::Ip::read(settings, IPV4);
        let (address, prefix, router) = match manual.method.as_str() {
            "manual" => (manual.address, manual.prefix.unwrap_or(24), manual.router),
            _ => ("192.0.2.23".to_owned(), 24, "192.0.2.1".to_owned()),
        };
        let dns = match manual.dns.is_empty() {
            true => vec!["192.0.2.53".to_owned()],
            false => manual.dns,
        };
        let uuid = text(settings, CONNECTION, "uuid");
        let id = text(settings, CONNECTION, "id");
        let servers = dns
            .into_iter()
            .map(|server| values(vec![("address", owned(server))]))
            .collect();
        self.put(
            &config4,
            IP4,
            vec![
                (
                    "AddressData",
                    dictionaries(vec![values(vec![
                        ("address", owned(address)),
                        ("prefix", owned(prefix)),
                    ])]),
                ),
                ("Gateway", owned(router)),
                ("NameserverData", dictionaries(servers)),
                ("Domains", owned(vec!["example.test".to_owned()])),
            ],
        );
        self.put(
            &config6,
            IP6,
            vec![
                (
                    "AddressData",
                    dictionaries(vec![values(vec![
                        ("address", owned("2001:db8::23".to_owned())),
                        ("prefix", owned(64u32)),
                    ])]),
                ),
                ("Gateway", owned("2001:db8::1".to_owned())),
            ],
        );
        let devices = match is_vpn {
            true => Vec::new(),
            false => vec![device.clone()],
        };
        self.put(
            &active,
            ACTIVE,
            vec![
                ("Connection", owned(profile.clone())),
                ("Uuid", owned(uuid)),
                ("Id", owned(id)),
                ("State", owned(1u32)),
                ("Vpn", owned(is_vpn)),
                ("Devices", owned(devices)),
                ("Ip4Config", owned(path(&config4))),
                ("Ip6Config", owned(path(&config6))),
            ],
        );
        self.list_active();
        if !is_vpn {
            self.change(device, DEVICE, "State", owned(100u32));
            self.change(device, DEVICE, "Ip4Config", owned(path(&config4)));
            self.change(device, DEVICE, "Ip6Config", owned(path(&config6)));
            self.change(device, DEVICE, "ActiveConnection", owned(active.clone()));
        }
        if !ssid.is_empty() {
            let point = (1..=5)
                .map(|number| format!("{NM_PATH}/AccessPoint/{number}"))
                .find(|point| {
                    self.property::<Vec<u8>>(point, POINT, "Ssid").as_ref() == Some(&ssid)
                });
            let point = point.as_deref().unwrap_or("/");
            self.change(device, WIRELESS, "ActiveAccessPoint", owned(path(point)));
        }
        self.settle(&active, state, reason);
        active
    }

    fn settle(&mut self, active: &OwnedObjectPath, state: u32, reason: u32) {
        self.signal(active, ACTIVE, "StateChanged", &(state, reason));
        match state {
            4 => self.remove_active(active),
            _ => self.change(active, ACTIVE, "State", owned(state)),
        }
    }

    fn deactivate(&mut self, active: &OwnedObjectPath, reason: u32) {
        self.settle(active, 4, reason);
    }

    fn remove_active(&mut self, active: &OwnedObjectPath) {
        let devices: Vec<OwnedObjectPath> =
            self.property(active, ACTIVE, "Devices").unwrap_or_default();
        self.objects.remove(active);
        for device in devices {
            self.change(&device, DEVICE, "State", owned(30u32));
            self.change(&device, DEVICE, "ActiveConnection", owned(path("/")));
            self.change(&device, DEVICE, "Ip4Config", owned(path("/")));
            self.change(&device, DEVICE, "Ip6Config", owned(path("/")));
            if self
                .property::<OwnedObjectPath>(&device, WIRELESS, "ActiveAccessPoint")
                .is_some()
            {
                self.change(&device, WIRELESS, "ActiveAccessPoint", owned(path("/")));
            }
        }
        self.list_active();
    }

    fn list_active(&mut self) {
        let active: Vec<OwnedObjectPath> = self
            .objects
            .iter()
            .filter(|(_, interfaces)| interfaces.contains_key(ACTIVE))
            .map(|(path, _)| path.clone())
            .collect();
        self.change(NM_PATH, NM, "ActiveConnections", owned(active));
    }

    fn missing(&self, profile: &OwnedObjectPath) -> Option<&'static str> {
        let settings = &self.profiles[profile];
        let secrets = self.secrets.get(profile);
        let has = |setting: &str, key: &str| {
            secrets
                .and_then(|secrets| secrets.get(setting))
                .is_some_and(|secrets| secrets.contains_key(key))
        };
        let management = text(settings, SECURITY, "key-mgmt");
        match text(settings, CONNECTION, "type").as_str() {
            WIFI if management == "wpa-eap" => (!has("802-1x", "password")).then_some("802-1x"),
            WIFI if !["", "owe"].contains(&management.as_str()) => {
                (!has(SECURITY, "psk") && !has(SECURITY, "wep-key0")).then_some(SECURITY)
            }
            PLUGIN_VPN => (!has(PLUGIN_VPN, "secrets")).then_some(PLUGIN_VPN),
            WIREGUARD => (!has(WIREGUARD, "private-key")).then_some(WIREGUARD),
            _ => None,
        }
    }

    fn is_right(&self, setting: &str, secrets: &Settings) -> bool {
        let Some(values) = secrets.get(setting) else {
            return true;
        };
        let typed = ["psk", "password"]
            .into_iter()
            .find_map(|key| get::<String>(values, key))
            .or_else(|| {
                get::<HashMap<String, String>>(values, "secrets")?
                    .into_values()
                    .next()
            });
        typed.is_none_or(|typed| typed == RIGHT)
    }

    fn answer(&self, message: &Message, body: &(impl Serialize + DynamicType)) {
        if let Err(error) = self.bus.reply(&message.header(), body) {
            eprintln!("reply: {error}");
        }
    }

    fn refuse(&self, message: &Message, name: &str, told: &str) {
        let _ = self
            .bus
            .reply_error(&message.header(), name.to_owned(), &(told,));
    }

    fn handle(&mut self, message: &Message) -> zbus::Result<()> {
        let header = message.header();
        let object = OwnedObjectPath::from(header.path().expect("calls have a path").to_owned());
        let member = header
            .member()
            .map(|member| member.to_string())
            .unwrap_or_default();
        let interface = header
            .interface()
            .map(|name| name.to_string())
            .unwrap_or_default();
        let sender = header
            .sender()
            .map(|name| name.to_string())
            .unwrap_or_default();
        if interface.starts_with(FIREWALLD) {
            return self.handle_firewall(message, &object, &interface, &member);
        }
        match (interface.as_str(), member.as_str()) {
            ("org.freedesktop.DBus.ObjectManager", _) => {
                let bluetooth = object.as_str() == "/";
                let shown: HashMap<&OwnedObjectPath, &HashMap<String, Properties>> = self
                    .objects
                    .iter()
                    .filter(|(path, _)| path.starts_with("/org/bluez") == bluetooth)
                    .collect();
                self.answer(message, &(shown,));
            }
            (PROPERTIES, "GetAll") => {
                let (wanted,): (String,) = body(message)?;
                let empty = Properties::new();
                let own = self.objects.get(&object).and_then(|own| own.get(&wanted));
                let unit = values(vec![
                    ("LoadState", owned("loaded".to_owned())),
                    ("ActiveState", owned("inactive".to_owned())),
                ]);
                let shown = match wanted.as_str() {
                    "org.freedesktop.systemd1.Unit" => &unit,
                    _ => own.unwrap_or(&empty),
                };
                self.answer(message, &(shown,));
            }
            (PROPERTIES, "Set") => {
                let (wanted, key, value): (String, String, OwnedValue) = body(message)?;
                say(format!("Set {object} {key}"));
                self.answer(message, &());
                self.change(&object, &wanted, &key, value);
            }
            (NM, "GetPermissions") => {
                let own = "org.freedesktop.NetworkManager.settings.modify.system";
                self.answer(message, &(HashMap::from([(own, "yes")]),));
            }
            (NM, "ActivateConnection") => {
                let (profile, device, _): (OwnedObjectPath, OwnedObjectPath, OwnedObjectPath) =
                    body(message)?;
                let device = match device.as_str() {
                    "/" => self.device_for(&self.profiles[&profile]),
                    _ => device,
                };
                say(format!("ActivateConnection {profile}"));
                self.later(message, sender, profile, device, None);
            }
            (NM, "AddAndActivateConnection2") => {
                type Added = (Settings, OwnedObjectPath, OwnedObjectPath, Properties);
                let (mut settings, device, point, _): Added = body(message)?;
                let keys: u32 = self.property(&point, POINT, "RsnFlags").unwrap_or_default();
                if keys != 0 && !settings.contains_key(SECURITY) {
                    let management = if keys == 0x400 { "sae" } else { "wpa-psk" };
                    put(&mut settings, SECURITY, "key-mgmt", management.to_owned());
                }
                say(format!(
                    "AddAndActivateConnection2 {} {}",
                    text(&settings, CONNECTION, "id"),
                    text(&settings, SECURITY, "key-mgmt")
                ));
                let profile = self.add(settings);
                self.later(message, sender, profile.clone(), device, Some(profile));
            }
            (NM, "DeactivateConnection") => {
                let (active,): (OwnedObjectPath,) = body(message)?;
                say(format!("DeactivateConnection {active}"));
                self.answer(message, &());
                self.deactivate(&active, 2);
            }
            (DEVICE, "Disconnect") => {
                say(format!("Disconnect {object}"));
                self.answer(message, &());
                if let Some(active) =
                    self.property::<OwnedObjectPath>(&object, DEVICE, "ActiveConnection")
                {
                    self.deactivate(&active, 2);
                }
            }
            (DEVICE, "Reapply") => {
                say(format!("Reapply {object}"));
                self.answer(message, &());
                let active: Option<OwnedObjectPath> =
                    self.property(&object, DEVICE, "ActiveConnection");
                let profile =
                    active.and_then(|active| self.property(&active, ACTIVE, "Connection"));
                if let Some(profile) = profile {
                    self.activate(&profile, &object, 2, 0);
                }
            }
            (WIRELESS, "RequestScan") => {
                self.answer(message, &());
                let last: i64 = self
                    .property(&object, WIRELESS, "LastScan")
                    .unwrap_or_default();
                self.change(&object, WIRELESS, "LastScan", owned(last + 1));
            }
            ("org.freedesktop.NetworkManager.Settings", "ListConnections") => {
                self.answer(message, &(self.profiles.keys().collect::<Vec<_>>(),));
            }
            ("org.freedesktop.NetworkManager.Settings", "AddConnection") => {
                let (settings,): (Settings,) = body(message)?;
                say(format!("AddConnection {}", shape(&settings)));
                let profile = self.add(settings);
                self.answer(message, &(profile,));
            }
            (PROFILE, "GetSettings") => match self.profiles.get(&object) {
                Some(settings) => {
                    let mut settings = copy(settings);
                    for own in settings.values_mut() {
                        if let Some(assigned) = get::<String>(own, ASSIGNED) {
                            own.insert(CLONED.to_owned(), owned(assigned.into_bytes()));
                        }
                    }
                    self.answer(message, &(settings,));
                }
                None => self.refuse(
                    message,
                    "org.freedesktop.NetworkManager.Failed",
                    "no such profile",
                ),
            },
            (PROFILE, "GetSecrets") => {
                let (setting,): (String,) = body(message)?;
                let own = self.secrets.get(&object).map(copy).unwrap_or_default();
                let own: Settings = own
                    .into_iter()
                    .filter(|(name, _)| *name == setting)
                    .collect();
                if !own.is_empty() {
                    self.answer(message, &(own,));
                    return Ok(());
                }
                let shown = copy(&self.profiles[&object]);
                let (bus, agents) = (self.bus.clone(), self.agents_for(&sender));
                let message = message.clone();
                std::thread::spawn(move || {
                    let found = ask(&bus, &agents, &shown, &object, &setting, PERSON_LOOKS);
                    let replied = match found {
                        Ok(found) => bus.reply(&message.header(), &(found,)),
                        Err(_) => {
                            let name = "org.freedesktop.NetworkManager.AgentManager.NoSecrets";
                            bus.reply_error(&message.header(), name, &("no agent",))
                        }
                    };
                    if let Err(error) = replied {
                        eprintln!("reply: {error}");
                    }
                });
            }
            (PROFILE, "Update2") => {
                let (settings, _, _): (Settings, u32, Properties) = body(message)?;
                say(format!("Update2 {}", shape(&settings)));
                self.store(&object, settings, true);
                self.answer(message, &(Properties::new(),));
                self.signal(&object, PROFILE, "Updated", &());
            }
            (PROFILE, "Delete") => {
                say(format!("Delete {object}"));
                self.forget(&object);
                self.answer(message, &());
            }
            ("org.freedesktop.NetworkManager.AgentManager", method) => {
                say(format!("{method} {sender}"));
                self.agents.retain(|agent| *agent != sender);
                if method != "Unregister" {
                    self.agents.push(sender);
                }
                self.answer(message, &());
            }
            ("org.bluez.AgentManager1", method) => {
                if method == "RegisterAgent" {
                    let (agent, _): (OwnedObjectPath, String) = body(message)?;
                    self.pairing_agent = Some((sender, agent));
                }
                say(method);
                self.answer(message, &());
            }
            (ADAPTER, "RemoveDevice") => {
                let (device,): (OwnedObjectPath,) = body(message)?;
                say(format!("RemoveDevice {device}"));
                self.objects.remove(&device);
                self.answer(message, &());
                self.signal(
                    "/",
                    "org.freedesktop.DBus.ObjectManager",
                    "InterfacesRemoved",
                    &(device, vec![BT_DEVICE]),
                );
            }
            (ADAPTER, method) => {
                self.answer(message, &());
                self.change(
                    &object,
                    ADAPTER,
                    "Discovering",
                    owned(method == "StartDiscovery"),
                );
            }
            (BT_DEVICE, "Pair") => {
                say(format!("Pair {object}"));
                let (own, message) = (self.own.clone(), message.clone());
                std::thread::spawn(move || {
                    let Some(world) = own.upgrade() else {
                        return;
                    };
                    let paired = pair(&world, &object);
                    match paired {
                        Ok(()) => locked(&world).answer(&message, &()),
                        Err(name) => {
                            let error = format!("org.bluez.Error.{name}");
                            locked(&world).refuse(&message, &error, &name);
                        }
                    }
                });
            }
            (BT_DEVICE, method) => {
                say(format!("{method} {object}"));
                self.answer(message, &());
                if method != "CancelPairing" {
                    self.change(&object, BT_DEVICE, "Connected", owned(method == "Connect"));
                }
            }
            ("org.freedesktop.systemd1.Manager", method) => self.handle_units(message, method)?,
            _ => self.refuse(message, "org.freedesktop.DBus.Error.UnknownMethod", &member),
        }
        Ok(())
    }

    fn later(
        &mut self,
        message: &Message,
        sender: String,
        profile: OwnedObjectPath,
        device: OwnedObjectPath,
        added: Option<OwnedObjectPath>,
    ) {
        let active = self.activate(&profile, &device, 1, 0);
        match added {
            Some(added) => self.answer(message, &(added, &active, Properties::new())),
            None => self.answer(message, &(&active,)),
        }
        let own = self.own.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(600));
            if let Some(world) = own.upgrade() {
                connect(&world, &sender, &profile, &active);
            }
        });
    }

    fn handle_units(&mut self, message: &Message, method: &str) -> zbus::Result<()> {
        say(method);
        match method {
            "LoadUnit" => {
                let (unit,): (String,) = body(message)?;
                match unit.as_str() {
                    "firewalld.service" => self.answer(message, &(path("/unit/firewalld"),)),
                    _ => self.refuse(message, "org.freedesktop.systemd1.NoSuchUnit", &unit),
                }
            }
            "StartUnit" => {
                self.bus.request_name(FIREWALLD)?;
                self.answer(message, &(path("/job/1"),));
            }
            "StopUnit" => {
                self.bus.release_name(FIREWALLD)?;
                self.answer(message, &(path("/job/2"),));
            }
            "EnableUnitFiles" => {
                self.answer(message, &(true, Vec::<(String, String, String)>::new()))
            }
            _ => self.answer(message, &(Vec::<(String, String, String)>::new(),)),
        }
        Ok(())
    }

    fn handle_firewall(
        &mut self,
        message: &Message,
        object: &OwnedObjectPath,
        interface: &str,
        method: &str,
    ) -> zbus::Result<()> {
        let titles = [
            ("ssh", "SSH"),
            ("mdns", "Multicast DNS (mDNS)"),
            ("samba", "Samba"),
            ("kdeconnect", "KDE Connect"),
            ("ipp", "Network Printing Server (IPP)"),
        ];
        if let Some(zone) = object.strip_prefix(FIREWALLD_ZONE) {
            say(format!("saved {method} {zone}"));
            self.answer(message, &());
            return Ok(());
        }
        match (interface, method) {
            (_, "getDefaultZone") => self.answer(message, &(&self.zone,)),
            (_, "setDefaultZone") => {
                let (zone,): (String,) = body(message)?;
                say(format!("setDefaultZone {zone}"));
                self.zone = zone;
                self.answer(message, &());
            }
            (_, "listServices") => {
                let all: Vec<&str> = titles.iter().map(|(id, _)| *id).collect();
                self.answer(message, &(all,));
            }
            (_, "getServiceSettings2") => {
                let (id,): (String,) = body(message)?;
                let title = titles.iter().find(|(known, _)| *known == id);
                let title = title.map_or(id.as_str(), |(_, title)| title).to_owned();
                self.answer(message, &(values(vec![("short", owned(title))]),));
            }
            (_, "getZones") => self.answer(message, &(self.zones.keys().collect::<Vec<_>>(),)),
            (_, "getZoneByName") => {
                let (zone,): (String,) = body(message)?;
                self.answer(message, &(path(&format!("{FIREWALLD_ZONE}{zone}")),));
            }
            (_, "getServices") => {
                let (zone,): (String,) = body(message)?;
                self.answer(message, &(&self.zones[&zone].services,));
            }
            (_, "queryIcmpBlock") => {
                let (zone, _): (String, String) = body(message)?;
                self.answer(message, &(self.zones[&zone].hides,));
            }
            (_, "addService" | "addIcmpBlock") => {
                let (zone, item, _): (String, String, i32) = body(message)?;
                say(format!("{method} {zone} {item}"));
                if let Some(own) = self.zones.get_mut(&zone) {
                    match method {
                        "addService" => own.services.push(item),
                        _ => own.hides = true,
                    }
                }
                self.answer(message, &(zone,));
            }
            (_, "removeService" | "removeIcmpBlock") => {
                let (zone, item): (String, String) = body(message)?;
                say(format!("{method} {zone} {item}"));
                if let Some(own) = self.zones.get_mut(&zone) {
                    match method {
                        "removeService" => own.services.retain(|known| *known != item),
                        _ => own.hides = false,
                    }
                }
                self.answer(message, &(zone,));
            }
            _ => self.refuse(message, "org.freedesktop.DBus.Error.UnknownMethod", method),
        }
        Ok(())
    }
}

fn locked(world: &Mutex<World>) -> MutexGuard<'_, World> {
    world.lock().unwrap_or_else(PoisonError::into_inner)
}

enum Next {
    Ends(u32, u32),
    Asks {
        agents: Vec<String>,
        shown: Settings,
        setting: &'static str,
        missing: bool,
    },
}

impl World {
    fn next_step(&self, sender: &str, profile: &OwnedObjectPath) -> Next {
        let Some(settings) = self.profiles.get(profile) else {
            return Next::Ends(4, 9);
        };
        let setting = match text(settings, CONNECTION, "type").as_str() {
            WIFI if settings.contains_key("802-1x") => "802-1x",
            WIFI => SECURITY,
            PLUGIN_VPN => PLUGIN_VPN,
            _ => return Next::Ends(2, 0),
        };
        let missing = self.missing(profile).is_some();
        let kept = self.secrets.get(profile);
        if !missing && kept.is_some_and(|secrets| self.is_right(setting, secrets)) {
            return Next::Ends(2, 0);
        }
        let mut shown = copy(settings);
        shown.entry(setting.to_owned()).or_default();
        Next::Asks {
            agents: self.agents_for(sender),
            shown,
            setting,
            missing,
        }
    }
}

fn ask(
    bus: &Connection,
    agents: &[String],
    shown: &Settings,
    profile: &OwnedObjectPath,
    setting: &str,
    flags: u32,
) -> zbus::Result<Settings> {
    let mut answer = Err(zbus::Error::Failure("no agent".into()));
    for agent in agents {
        say(format!("GetSecrets {setting} {flags}"));
        let hints: Vec<String> = Vec::new();
        answer = bus
            .call_method(
                Some(agent.as_str()),
                AGENT_PATH,
                Some(AGENT),
                "GetSecrets",
                &(shown, profile, setting, hints, flags),
            )
            .and_then(|reply| reply.body().deserialize::<Settings>());
        match &answer {
            Ok(found) if found.get(setting).is_some_and(|own| !own.is_empty()) => break,
            Err(zbus::Error::MethodError(name, ..)) if name.ends_with(".UserCanceled") => break,
            _ => {}
        }
    }
    answer
}

fn connect(
    world: &Mutex<World>,
    sender: &str,
    profile: &OwnedObjectPath,
    active: &OwnedObjectPath,
) {
    let bus = locked(world).bus.clone();
    let mut asked = false;
    let (state, reason) = loop {
        let step = locked(world).next_step(sender, profile);
        let (agents, shown, setting, missing) = match step {
            Next::Ends(state, reason) => break (state, reason),
            Next::Asks {
                agents,
                shown,
                setting,
                missing,
            } => (agents, shown, setting, missing),
        };
        let new = if missing && !asked { 0 } else { WANTS_NEW };
        let flags = MAY_ASK | PERSON_LOOKS | new;
        asked = true;
        match ask(&bus, &agents, &shown, profile, setting, flags) {
            Ok(secrets) => _ = locked(world).secrets.insert(profile.clone(), secrets),
            Err(error) => {
                say(format!("GetSecrets answered {error}"));
                break (4, 9);
            }
        }
    };
    say(format!("connection of {profile} ends in {state}"));
    locked(world).settle(active, state, reason);
}

fn pair(world: &Mutex<World>, device: &OwnedObjectPath) -> Result<(), String> {
    let (bus, icon, agent) = {
        let world = locked(world);
        let icon: Option<String> = world.property(device, BT_DEVICE, "Icon");
        (
            world.bus.clone(),
            icon.unwrap_or_default(),
            world.pairing_agent.clone(),
        )
    };
    let Some((agent, object)) = agent else {
        return Err("AuthenticationFailed".into());
    };
    let ask = |method: &str, body: &dyn Fn(&str) -> zbus::Result<Message>| {
        say(format!("agent {method}"));
        body(method)
    };
    let agent = Some(agent.as_str());
    let call = |method: &str| match method {
        "DisplayPasskey" => bus.call_method(
            agent,
            &object,
            Some(BT_AGENT),
            method,
            &(device, PASSKEY, 0u16),
        ),
        "RequestConfirmation" => {
            bus.call_method(agent, &object, Some(BT_AGENT), method, &(device, PASSKEY))
        }
        _ => bus.call_method(agent, &object, Some(BT_AGENT), method, &(device,)),
    };
    match icon.as_str() {
        "input-keyboard" => {
            ask("DisplayPasskey", &call).map_err(|error| error.to_string())?;
            std::thread::sleep(Duration::from_secs(6));
        }
        "phone" => {
            _ = ask("RequestConfirmation", &call)
                .map_err(|_| "AuthenticationRejected".to_owned())?
        }
        _ => {
            let pin: String = ask("RequestPinCode", &call)
                .and_then(|reply| reply.body().deserialize())
                .map_err(|_| "AuthenticationCanceled".to_owned())?;
            say(format!("PIN of {} letters", pin.len()));
            if pin != "0000" {
                return Err("AuthenticationFailed".into());
            }
        }
    }
    locked(world).change(device, BT_DEVICE, "Paired", owned(true));
    Ok(())
}

fn body<T>(message: &Message) -> zbus::Result<T>
where
    T: for<'d> DynamicDeserialize<'d>,
{
    message.body().deserialize()
}

fn copy(settings: &Settings) -> Settings {
    settings
        .iter()
        .map(|(setting, own)| {
            let own = own
                .iter()
                .map(|(key, value)| (key.clone(), value.try_clone().expect("a plain value")));
            (setting.clone(), own.collect())
        })
        .collect()
}

fn shape(settings: &Settings) -> String {
    let mut settings: Vec<String> = settings
        .iter()
        .map(|(setting, own)| {
            let mut keys: Vec<String> = own
                .iter()
                .map(
                    |(key, value)| match SECRETS.contains(&key.as_str()) || key == "peers" {
                        true => format!("{key}=…"),
                        false => format!(
                            "{key}={:?}",
                            Value::from(value.try_clone().expect("a plain value"))
                        ),
                    },
                )
                .collect();
            keys.sort();
            format!("{setting}{{{}}}", keys.join(", "))
        })
        .collect();
    settings.sort();
    settings.join(" ")
}

fn serve(ready: impl FnOnce()) -> zbus::Result<()> {
    let bus = Builder::system()?
        .name(NM)?
        .name(BLUEZ)?
        .name(SYSTEMD)?
        .name(FIREWALLD)?
        .build()?;
    let calls = MessageIterator::from(bus.clone());
    let world = Arc::new_cyclic(|own| Mutex::new(World::new(bus, own.clone())));
    ready();
    for message in calls {
        let message = message?;
        if message.message_type() != Type::MethodCall {
            continue;
        }
        let mut world = locked(&world);
        if let Err(error) = world.handle(&message) {
            world.refuse(
                &message,
                "org.freedesktop.DBus.Error.InvalidArgs",
                &error.to_string(),
            );
        }
    }
    Ok(())
}

#[derive(Clone, Default)]
struct Keyring {
    kept: Arc<Mutex<HashMap<String, String>>>,
    asked: Arc<Mutex<Vec<(String, u32)>>>,
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.SecretAgent")]
impl Keyring {
    fn get_secrets(
        &self,
        connection: Settings,
        _path: OwnedObjectPath,
        setting: String,
        _hints: Vec<String>,
        flags: u32,
    ) -> Result<Settings, AgentError> {
        self.asked.lock().unwrap().push((setting.clone(), flags));
        let uuid = text(&connection, CONNECTION, "uuid");
        let kept = self.kept.lock().unwrap().get(&uuid).cloned();
        let (key, secret) = match setting.as_str() {
            PLUGIN_VPN => ("secrets", Some(owned(HashMap::<String, String>::new()))),
            ENTERPRISE if flags == MAY_ASK | PERSON_LOOKS => {
                ("password", Some(owned(RIGHT.to_owned())))
            }
            _ => ("psk", kept.filter(|_| flags & WANTS_NEW == 0).map(owned)),
        };
        let secret = secret.ok_or_else(|| AgentError::NoSecrets("none".into()))?;
        Ok(Settings::from([(setting, values(vec![(key, secret)]))]))
    }

    fn save_secrets(&self, connection: Settings, _path: OwnedObjectPath) {
        let uuid = text(&connection, CONNECTION, "uuid");
        let secret = text(&connection, SECURITY, "psk");
        self.kept.lock().unwrap().insert(uuid, secret);
    }

    fn cancel_get_secrets(&self, _path: OwnedObjectPath, _setting: String) {}

    fn delete_secrets(&self, _connection: Settings, _path: OwnedObjectPath) {}
}

fn check_agents(bus: &Connection, keyring: &Keyring) -> zbus::Result<()> {
    let range = |name: &str| -> zbus::Result<nm::Network> {
        let now = nm::now(bus)?;
        let mut networks = now.networks.into_iter();
        Ok(networks.find(|network| network.name == name).expect(name))
    };
    let device = nm::now(bus)?.wifi.expect("a Wi-Fi card");
    let mut known = nm_profile::new("Vecinos", WIFI);
    put(&mut known, WIFI, "ssid", b"Vecinos".to_vec());
    put(&mut known, SECURITY, "key-mgmt", "wpa-psk".to_owned());
    put(&mut known, SECURITY, "psk", "wrong".to_owned());
    put(&mut known, SECURITY, "psk-flags", KEYRING);
    let known = nm_profile::add(bus, known)?;
    let join = |password: Option<&str>| -> zbus::Result<Joined> {
        let request = Join {
            profile: Some(known.clone()),
            password: password.map(|password| Zeroizing::new(password.to_owned())),
            asks: Asks::ThisApp,
            ..nm::first_time(device.clone(), &range("Vecinos")?)
        };
        nm::join(bus, request)
    };
    let holds = |secret: &str| {
        (0..20).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            let kept = keyring.kept.lock().unwrap();
            kept.values().any(|kept| kept == secret)
        })
    };
    assert!(holds("wrong"));
    assert_eq!(join(None)?, Joined::WrongPassword);
    assert_eq!(join(Some(RIGHT))?, Joined::Connected);
    assert!(holds(RIGHT));
    assert_eq!(join(None)?, Joined::Connected);
    say("ok: the keyring gives and keeps the password of a known network");

    let company = Join {
        enterprise: Some(nm_profile::Eap {
            identity: "ana".into(),
            ..nm_profile::Eap::read(&Settings::new())
        }),
        asks: Asks::ThisApp,
        ..nm::first_time(device.clone(), &range("Oficina")?)
    };
    assert_eq!(nm::join(bus, company)?, Joined::Connected);
    let company = range("Oficina")?.profile.expect("it is known now");
    let settings = nm_profile::read(bus, &company)?;
    let flags: Option<u32> = get(&settings[ENTERPRISE], "password-flags");
    assert_eq!(flags, Some(ASKED));
    say("ok: a company network without its password asks for it");

    for kind in ["random", "stable"] {
        let mut settings = nm_profile::read(bus, &known)?;
        let mut edits = nm_profile::Edits::read(&settings);
        edits.assigned_hardware = kind.to_owned();
        edits.write(&mut settings);
        nm_profile::save(bus, &known, settings)?;
        let settings = nm_profile::read(bus, &known)?;
        assert_eq!(text(&settings, WIFI, ASSIGNED), kind);
    }
    say("ok: a private address changes to another");
    Ok(())
}

fn check() -> zbus::Result<()> {
    let keyring = Keyring::default();
    let session = Builder::system()?
        .serve_at(AGENT_PATH, keyring.clone())?
        .build()?;
    nm::register_agent(&session, "org.malaysia.check")?;
    let bus = bus::system()?;
    let now = nm::now(&bus)?;
    let names: Vec<&str> = now
        .services
        .iter()
        .map(|service| service.driver.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "r8169",
            "ax88179_178a",
            "thunderbolt-net",
            "ipheth",
            "iwlwifi"
        ]
    );
    assert_eq!(now.services[0].name.as_deref(), Some("Ethernet Dock"));
    assert_eq!(
        now.current
            .as_ref()
            .map(|current| current.network.name.as_str()),
        Some("Taller")
    );
    let details = &now.services[4].details;
    assert_eq!(details.address.as_deref(), Some("192.0.2.23"));
    assert_eq!(details.search, ["example.test"]);
    say("ok: services, state and details are read");

    let wired = now.services[0].profiles[0].clone();
    let mut settings = nm_profile::read(&bus, &wired)?;
    let mut edits = nm_profile::Edits::read(&settings);
    edits.v4.method = "manual".into();
    edits.v4.address = "198.51.100.7".into();
    edits.v4.prefix = Some(24);
    edits.v4.dns = vec!["198.51.100.53".into()];
    edits.write(&mut settings);
    nm_profile::save(&bus, &wired, settings)?;
    assert!(nm_profile::Edits::read(&nm_profile::read(&bus, &wired)?) == edits);
    nm_profile::duplicate(&bus, &wired, "Copia")?;
    let order: Vec<Vec<OwnedObjectPath>> = [4, 0]
        .map(|place: usize| now.services[place].profiles.clone())
        .to_vec();
    nm_profile::set_order(&bus, &order)?;
    let ordered = nm::now(&bus)?;
    assert_eq!(ordered.services[0].driver, "iwlwifi");
    assert_eq!(ordered.services[1].driver, "r8169");
    assert_eq!(ordered.services.len(), now.services.len() + 1);
    say("ok: a service is edited, duplicated and put first");

    let device = now.wifi.clone().expect("a Wi-Fi card");
    let join = |name: &str, password: &str, security| {
        let network = now
            .networks
            .iter()
            .find(|network| network.name == name)
            .expect("in range");
        Join {
            password: Some(Zeroizing::new(password.to_owned())),
            security,
            asks: Asks::ThisApp,
            ..nm::first_time(device.clone(), network)
        }
    };
    assert_eq!(
        nm::join(&bus, join("Vecinos", "wrong", Security::Personal))?,
        Joined::WrongPassword
    );
    assert!(
        nm::now(&bus)?
            .known
            .iter()
            .all(|known| known.name != "Vecinos")
    );
    assert_eq!(
        nm::join(&bus, join("Estudio WPA3", RIGHT, Security::Sae))?,
        Joined::Connected
    );
    say("ok: a wrong password is told and leaves no profile; WPA3 joins");

    let work = now
        .vpns
        .iter()
        .find(|vpn| vpn.name == "Trabajo")
        .expect("a VPN");
    assert!(!work.automatic);
    nm_profile::set_automatic(&bus, &work.profile, true)?;
    let mut settings = nm_profile::read(&bus, &work.profile)?;
    put(
        &mut settings,
        PLUGIN_VPN,
        "secrets",
        HashMap::from([("password".to_owned(), RIGHT.to_owned())]),
    );
    nm_profile::save_with_secret(&bus, &work.profile, PLUGIN_VPN, settings)?;
    assert_eq!(
        *keyring.asked.lock().unwrap(),
        [(PLUGIN_VPN.to_owned(), PERSON_LOOKS)]
    );
    assert_eq!(nm::connect(&bus, &work.profile)?, Joined::Connected);
    let connected = nm::now(&bus)?;
    let work = connected
        .vpns
        .iter()
        .find(|vpn| vpn.name == "Trabajo")
        .expect("a VPN");
    assert!(work.automatic && work.since.is_some());
    nm::deactivate(&bus, work.active.as_ref().expect("it runs"))?;
    say("ok: a VPN keeps its secret, connects and tells since when");

    let tunnel = now
        .vpns
        .iter()
        .find(|vpn| vpn.name == "Casa")
        .expect("a tunnel");
    let mut settings = nm_profile::read(&bus, &tunnel.profile)?;
    put(
        &mut settings,
        WIREGUARD,
        "private-key",
        format!("{}=", "d".repeat(43)),
    );
    put(&mut settings, WIREGUARD, "private-key-flags", SAVED);
    nm_profile::save_with_secret(&bus, &tunnel.profile, WIREGUARD, settings)?;
    let secrets = nm_profile::secrets(&bus, &tunnel.profile, WIREGUARD)?;
    let peers: Vec<Properties> = get(&secrets[WIREGUARD], "peers").expect("the shared key stays");
    assert!(peers[0].contains_key("preshared-key"));
    assert!(text(&secrets, WIREGUARD, "private-key").starts_with('d'));
    say("ok: a new private key keeps the shared key of each peer");
    let vpns: Vec<(&str, bool, Link)> = now
        .vpns
        .iter()
        .map(|vpn| (vpn.name.as_str(), vpn.of_another_app, vpn.link))
        .collect();
    assert_eq!(
        vpns,
        [
            ("Casa", false, Link::Disconnected),
            ("Mullvad VPN", true, Link::Connected),
            ("NordVPN", true, Link::Connected),
            ("Trabajo", false, Link::Disconnected),
        ]
    );
    say("ok: the tunnels of other apps are told apart, and a virtual machine's is none");

    nm::share(&bus, &device, None, "malaysia", Some(RIGHT))?;
    std::thread::sleep(Duration::from_secs(1));
    let shared = nm::now(&bus)?;
    assert!(
        shared.current.is_none()
            && shared
                .hotspot
                .is_some_and(|hotspot| hotspot.active.is_some())
    );
    say("ok: a hotspot is not taken for a joined network");
    let hotspot = nm::now(&bus)?.hotspot.expect("a hotspot");
    nm_profile::rename(&bus, &hotspot.profile, "Compartir")?;
    nm::share(&bus, &device, Some(&hotspot.profile), &hotspot.name, None)?;
    let settings = nm_profile::read(&bus, &hotspot.profile)?;
    assert_eq!(text(&settings, CONNECTION, "id"), "Compartir");
    let ssid: Option<Vec<u8>> = get(&settings[WIFI], "ssid");
    assert_eq!(ssid.as_deref(), Some(b"malaysia".as_slice()));
    say("ok: a hotspot turned on again keeps its name");
    check_agents(&bus, &keyring)?;

    let mut read = firewall::reader();
    let firewall::Firewall::On(rules) = read() else {
        panic!("firewalld runs");
    };
    assert!(rules.answers_ping && rules.offered.iter().any(|offered| offered.id == "samba"));
    firewall::allow(&bus, &rules.zone, "samba", true)?;
    firewall::answer_ping(&bus, &rules.zone, false)?;
    let firewall::Firewall::On(rules) = read() else {
        panic!("firewalld runs");
    };
    assert!(!rules.answers_ping && rules.allowed.iter().any(|allowed| allowed.id == "samba"));
    firewall::turn(&bus, false)?;
    assert!(read() == firewall::Firewall::Off);
    firewall::turn(&bus, true)?;
    assert!(read().is_on());
    say("ok: the firewall allows, hides, stops and starts");

    let bluetooth = bluez::read(&bus)?;
    let keyboard = bluetooth
        .devices
        .iter()
        .find(|device| device.paired && device.connected)
        .expect("a keyboard");
    bluez::rename(&bus, &keyboard.path, "Mi teclado")?;
    bluez::set_trusted(&bus, &keyboard.path, false)?;
    let again = bluez::read(&bus)?;
    let keyboard = again
        .devices
        .iter()
        .find(|device| device.name == "Mi teclado")
        .expect("renamed");
    assert!(!keyboard.trusted && keyboard.battery == Some(80));
    say("ok: a device is renamed and stops connecting by itself");
    Ok(())
}

fn main() -> zbus::Result<()> {
    if std::env::args().nth(1).as_deref() != Some("check") {
        return serve(|| say("serving"));
    }
    let (ready, is_ready): (_, Receiver<()>) = channel();
    std::thread::spawn(move || serve(move || _ = ready.send(())));
    is_ready.recv().expect("the stand-in serves");
    check()
}
