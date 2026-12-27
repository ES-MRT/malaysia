use std::collections::HashMap;
use std::net::Ipv6Addr;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use futures_channel::mpsc::UnboundedSender;
use zbus::Message;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, Value};
use zeroize::Zeroizing;

use crate::bus::{Feed, Properties, follow, get, managed_objects, properties, set};
use crate::nm_profile::{self, ASKED, Eap, Settings, keep_for_this_user, new, put, put_secret};

pub const NM: &str = "org.freedesktop.NetworkManager";
pub(crate) const NM_PATH: &str = "/org/freedesktop/NetworkManager";
pub(crate) const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
pub(crate) const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
pub(crate) const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
pub(crate) const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
pub(crate) const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const IP4: &str = "org.freedesktop.NetworkManager.IP4Config";
const IP6: &str = "org.freedesktop.NetworkManager.IP6Config";
const WIRED: &str = "org.freedesktop.NetworkManager.Device.Wired";
const AGENTS: &str = "org.freedesktop.NetworkManager.AgentManager";
const AGENTS_PATH: &str = "/org/freedesktop/NetworkManager/AgentManager";
pub const AGENT_PATH: &str = "/org/freedesktop/NetworkManager/SecretAgent";
pub(crate) const WIFI_TYPE: &str = "802-11-wireless";
pub const SECURITY: &str = "802-11-wireless-security";
pub const WIREGUARD: &str = "wireguard";
pub const TUNNEL: &str = "tun";
const ACCESS_POINT_MODE: &str = "ap";
pub const ETHERNET: u32 = 1;
pub const WIFI: u32 = 2;
pub const BLUETOOTH: u32 = 5;
pub const MODEM: u32 = 8;
pub const BRIDGE: u32 = 13;
pub const BOND: u32 = 10;
pub const VLAN: u32 = 11;
const SERVICE_KINDS: [u32; 7] = [ETHERNET, WIFI, BLUETOOTH, MODEM, BRIDGE, BOND, VLAN];
const SERVICE_TYPES: [(&str, u32); 7] = [
    ("802-3-ethernet", ETHERNET),
    ("bluetooth", BLUETOOTH),
    ("gsm", MODEM),
    ("cdma", MODEM),
    ("bridge", BRIDGE),
    ("bond", BOND),
    ("vlan", VLAN),
];
const DEVICE_ACTIVATED: u32 = 100;
const DEVICE_PREPARING: u32 = 40;
const ACTIVE_ACTIVATED: u32 = 2;
const ACTIVE_DEACTIVATED: u32 = 4;
const REASON_NO_SECRETS: u32 = 9;
const REASON_LOGIN_FAILED: u32 = 10;
const AP_PRIVACY: u32 = 0x1;
const KEYS_PERSONAL: u32 = 0x100;
const KEYS_ENTERPRISE: u32 = 0x200 | 0x2000;
const KEYS_SAE: u32 = 0x400;
const KEYS_OWE: u32 = 0x800;
const CAN_BE_ACCESS_POINT: u32 = 0x40;
const MADE_BY_NM: u32 = 0x2;
const MADE_ELSEWHERE: u32 = 0x8;
const CARRIES_IP: u32 = 1;
pub const OTHER_APPS: [(&str, &str, Option<&str>); 4] = [
    ("wg0-mullvad", "Mullvad VPN", Some("mullvad-vpn")),
    ("nordlynx", "NordVPN", Some("nordvpn-gui")),
    ("nordtun", "NordVPN", Some("nordvpn-gui")),
    ("tailscale0", "Tailscale", None),
];
const METERED: [u32; 2] = [1, 3];
const STRENGTH_PER_BAR: u8 = 34;
const AGENT_KNOWS_HINTS: u32 = 0x1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Connected,
    Connecting,
    Disconnected,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Security {
    #[default]
    Open,
    Enhanced,
    Wep,
    Personal,
    Sae,
    Enterprise,
}

impl Security {
    fn of(flags: u32, keys: u32) -> Security {
        let offers = |kind| keys & kind != 0;
        match () {
            _ if offers(KEYS_ENTERPRISE) => Security::Enterprise,
            _ if offers(KEYS_PERSONAL) => Security::Personal,
            _ if offers(KEYS_SAE) => Security::Sae,
            _ if offers(KEYS_OWE) => Security::Enhanced,
            _ if flags & AP_PRIVACY != 0 => Security::Wep,
            _ => Security::Open,
        }
    }

    fn keys(self) -> Option<(&'static str, &'static str)> {
        match self {
            Security::Open => None,
            Security::Enhanced => Some(("owe", "")),
            Security::Wep => Some(("none", "wep-key0")),
            Security::Personal => Some(("wpa-psk", "psk")),
            Security::Sae => Some(("sae", "psk")),
            Security::Enterprise => Some(("wpa-eap", "")),
        }
    }

    pub fn write(self, settings: &mut Settings, password: Option<&str>) {
        let Some((management, secret)) = self.keys() else {
            return;
        };
        put(settings, SECURITY, "key-mgmt", management.to_owned());
        if let Some(password) = password.filter(|_| !secret.is_empty()) {
            put_secret(settings, SECURITY, secret, password);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub address: Option<String>,
    pub prefix: Option<u32>,
    pub router: Option<String>,
    pub addresses_v6: Vec<String>,
    pub router_v6: Option<String>,
    pub dns: Vec<String>,
    pub search: Vec<String>,
    pub hardware: Option<String>,
    pub interface: String,
    pub megabits: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub name: String,
    pub ssid: Vec<u8>,
    pub bars: u8,
    pub security: Security,
    pub access_point: OwnedObjectPath,
    pub profile: Option<OwnedObjectPath>,
}

impl Network {
    pub fn locked(&self) -> bool {
        ![Security::Open, Security::Enhanced].contains(&self.security)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Current {
    pub network: Network,
    pub link: Link,
    pub details: Details,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Service {
    pub kind: u32,
    pub name: Option<String>,
    pub driver: String,
    pub ordinal: usize,
    pub device: Option<OwnedObjectPath>,
    pub profiles: Vec<OwnedObjectPath>,
    pub link: Link,
    pub automatic: bool,
    pub details: Details,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vpn {
    pub name: String,
    pub uuid: String,
    pub kind: String,
    pub automatic: bool,
    pub since: Option<SystemTime>,
    pub details: Details,
    pub profile: OwnedObjectPath,
    pub active: Option<OwnedObjectPath>,
    pub link: Link,
    pub of_another_app: bool,
    pub app: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub name: String,
    pub profile: OwnedObjectPath,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hotspot {
    pub name: String,
    pub profile: OwnedObjectPath,
    pub active: Option<OwnedObjectPath>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nm {
    pub wifi_enabled: bool,
    pub wifi: Option<OwnedObjectPath>,
    pub last_scan: i64,
    pub current: Option<Current>,
    pub networks: Vec<Network>,
    pub known: Vec<Known>,
    pub services: Vec<Service>,
    pub vpns: Vec<Vpn>,
    pub can_share: bool,
    pub hotspot: Option<Hotspot>,
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Wifi(Vec<u8>),
    Hotspot(Vec<u8>),
    Vpn(String),
    Service(u32),
    Other,
}

#[derive(Clone, Debug, PartialEq)]
struct Profile {
    uuid: String,
    name: String,
    kind: Kind,
    interface: String,
    hardware: String,
    automatic: bool,
    metric: i64,
}

pub fn now(bus: &Connection) -> zbus::Result<Nm> {
    let mut profiles = HashMap::new();
    refresh_profiles(bus, &mut profiles, &[])?;
    read(bus, &profiles)
}

pub fn watch(sender: UnboundedSender<Feed<Nm>>) {
    let mut profiles = HashMap::new();
    follow(
        NM,
        move |bus, signals| {
            refresh_profiles(bus, &mut profiles, signals)?;
            read(bus, &profiles)
        },
        sender,
    );
}

fn refresh_profiles(
    bus: &Connection,
    profiles: &mut HashMap<OwnedObjectPath, Profile>,
    signals: &[Message],
) -> zbus::Result<()> {
    let changed: Vec<OwnedObjectPath> = if signals.is_empty() {
        profiles.clear();
        bus.call_method(
            Some(NM),
            SETTINGS_PATH,
            Some(SETTINGS),
            "ListConnections",
            &(),
        )?
        .body()
        .deserialize()?
    } else {
        signals.iter().filter_map(changed_profile).collect()
    };
    for path in changed {
        match profile(bus, &path) {
            Some(read) => profiles.insert(path, read),
            None => profiles.remove(&path),
        };
    }
    Ok(())
}

fn changed_profile(signal: &Message) -> Option<OwnedObjectPath> {
    let header = signal.header();
    match (header.interface()?.as_str(), header.member()?.as_str()) {
        (SETTINGS, "NewConnection" | "ConnectionRemoved") => signal.body().deserialize().ok(),
        (PROFILE, "Updated") => header.path().map(|path| path.to_owned().into()),
        _ => None,
    }
}

fn profile(bus: &Connection, path: &ObjectPath) -> Option<Profile> {
    let settings = nm_profile::read(bus, path).ok()?;
    let connection = settings.get("connection")?;
    let kind: String = get(connection, "type")?;
    let text = |setting: &str, key| nm_profile::text(&settings, setting, key);
    Some(Profile {
        uuid: get(connection, "uuid")?,
        name: get(connection, "id")?,
        interface: text("connection", "interface-name"),
        hardware: settings
            .get(&kind)
            .and_then(|values| get::<Vec<u8>>(values, "mac-address"))
            .map(|bytes| hardware_text(&bytes))
            .unwrap_or_default(),
        automatic: nm_profile::is_automatic(&settings),
        metric: settings
            .get("ipv4")
            .and_then(|values| get(values, "route-metric"))
            .unwrap_or(-1),
        kind: match kind.as_str() {
            WIFI_TYPE if text(WIFI_TYPE, "mode") == ACCESS_POINT_MODE => {
                Kind::Hotspot(ssid(&settings)?)
            }
            WIFI_TYPE => Kind::Wifi(ssid(&settings)?),
            WIREGUARD => Kind::Vpn(kind),
            TUNNEL if get(&settings[TUNNEL], "mode") == Some(CARRIES_IP) => Kind::Vpn(kind),
            "vpn" => Kind::Vpn(text("vpn", "service-type")),
            kind => SERVICE_TYPES
                .iter()
                .find(|(name, _)| *name == kind)
                .map_or(Kind::Other, |(_, kind)| Kind::Service(*kind)),
        },
    })
}

fn ssid(settings: &Settings) -> Option<Vec<u8>> {
    get(settings.get(WIFI_TYPE)?, "ssid")
}

fn hardware_text(bytes: &[u8]) -> String {
    let bytes: Vec<String> = bytes.iter().map(|byte| format!("{byte:02X}")).collect();
    bytes.join(":")
}

struct Port<'a> {
    path: &'a OwnedObjectPath,
    kind: u32,
    interface: String,
    hardware: String,
    active: Option<OwnedObjectPath>,
}

impl Port<'_> {
    fn takes(&self, profile: &Profile) -> bool {
        profile.kind == Kind::Service(self.kind)
            && (profile.interface.is_empty() || profile.interface == self.interface)
            && (profile.hardware.is_empty() || profile.hardware == self.hardware)
    }
}

fn placed<'a>(
    profiles: &[(&'a OwnedObjectPath, &'a Profile)],
    ports: &[Port],
) -> Vec<(&'a OwnedObjectPath, &'a Profile, Option<usize>)> {
    profiles
        .iter()
        .map(|(path, profile)| {
            let port = ports
                .iter()
                .position(|port| port.active.as_ref() == Some(*path))
                .or_else(|| ports.iter().position(|port| port.takes(profile)));
            (*path, *profile, port)
        })
        .collect()
}

fn usb_product(interface: &str) -> Option<String> {
    let device = Path::new("/sys/class/net").join(interface).join("device");
    let product = std::fs::read_to_string(device.join("../product")).ok()?;
    Some(product.trim().to_owned()).filter(|product| !product.is_empty())
}

fn connected_since(uuid: &str, active: Option<&str>) -> Option<SystemTime> {
    let folder = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("malaysia");
    let mark = folder.join(format!("vpn-{uuid}"));
    let Some(active) = active else {
        let _ = std::fs::remove_file(mark);
        return None;
    };
    if std::fs::read_to_string(&mark).ok().as_deref() != Some(active) {
        std::fs::create_dir_all(folder).ok()?;
        std::fs::write(&mark, active).ok()?;
    }
    std::fs::metadata(mark).ok()?.modified().ok()
}

fn read(bus: &Connection, profiles: &HashMap<OwnedObjectPath, Profile>) -> zbus::Result<Nm> {
    let objects = managed_objects(bus, NM, "/org/freedesktop")?;
    let manager = objects
        .get(&OwnedObjectPath::try_from(NM_PATH)?)
        .and_then(|interfaces| interfaces.get(NM));
    let interface = |path: &OwnedObjectPath, name: &str| {
        objects
            .get(path)
            .and_then(|interfaces| interfaces.get(name))
    };
    let mut devices: Vec<(&OwnedObjectPath, &Properties)> = objects
        .iter()
        .filter_map(|(path, interfaces)| Some((path, interfaces.get(DEVICE)?)))
        .filter(|(_, device)| {
            get::<u32>(device, "DeviceType").is_some_and(|kind| SERVICE_KINDS.contains(&kind))
        })
        .collect();
    devices.sort_by_key(|(path, _)| path.as_str().to_owned());
    let details = |path: &OwnedObjectPath, source: &Properties| {
        let config = |property: &str, kind: &str| {
            get::<OwnedObjectPath>(source, property).and_then(|config| interface(&config, kind))
        };
        let (v4, v6) = (config("Ip4Config", IP4), config("Ip6Config", IP6));
        let addresses = |config: Option<&Properties>| -> Vec<Properties> {
            config
                .and_then(|config| get(config, "AddressData"))
                .unwrap_or_default()
        };
        let router = |config: Option<&Properties>| {
            config
                .and_then(|config| get::<String>(config, "Gateway"))
                .filter(|router| !router.is_empty())
        };
        let own = addresses(v4).into_iter().next().unwrap_or_default();
        let servers = v4
            .and_then(|config| get::<Vec<Properties>>(config, "NameserverData"))
            .unwrap_or_default();
        let servers_v6 = v6
            .and_then(|config| get::<Vec<Vec<u8>>>(config, "Nameservers"))
            .unwrap_or_default();
        let mut search: Vec<String> = Vec::new();
        for config in [v4, v6].into_iter().flatten() {
            for key in ["Searches", "Domains"] {
                for domain in get::<Vec<String>>(config, key).unwrap_or_default() {
                    if !search.contains(&domain) {
                        search.push(domain);
                    }
                }
            }
        }
        Details {
            address: get(&own, "address"),
            prefix: get(&own, "prefix"),
            router: router(v4),
            addresses_v6: addresses(v6)
                .iter()
                .filter_map(|address| get(address, "address"))
                .collect(),
            router_v6: router(v6),
            dns: servers
                .iter()
                .filter_map(|server| get(server, "address"))
                .chain(servers_v6.into_iter().filter_map(|bytes| {
                    Some(Ipv6Addr::from(<[u8; 16]>::try_from(bytes).ok()?).to_string())
                }))
                .collect(),
            search,
            hardware: get::<String>(source, "HwAddress").filter(|address| !address.is_empty()),
            interface: get(source, "Interface").unwrap_or_default(),
            megabits: interface(path, WIRED)
                .and_then(|wired| get(wired, "Speed"))
                .or_else(|| {
                    let kilobits: u32 = get(interface(path, WIRELESS)?, "Bitrate")?;
                    Some(kilobits / 1000)
                })
                .filter(|megabits| *megabits > 0),
        }
    };
    let flags = |profile: &OwnedObjectPath| -> u32 {
        interface(profile, PROFILE)
            .and_then(|profile| get(profile, "Flags"))
            .unwrap_or_default()
    };
    let profile_of = |device: &Properties| -> Option<OwnedObjectPath> {
        let active: OwnedObjectPath = get(device, "ActiveConnection")?;
        get(interface(&active, ACTIVE)?, "Connection")
    };
    let services = {
        let mut ports: Vec<Port> = devices
            .iter()
            .filter_map(|(path, device)| {
                Some(Port {
                    path,
                    kind: get(device, "DeviceType")?,
                    interface: get(device, "Interface")?,
                    hardware: get(device, "HwAddress").unwrap_or_default(),
                    active: profile_of(device),
                })
            })
            .collect();
        ports.retain(|port| {
            port.active
                .as_ref()
                .is_none_or(|profile| flags(profile) & MADE_ELSEWHERE == 0)
        });
        let mut own: Vec<(&OwnedObjectPath, &Profile)> = profiles
            .iter()
            .filter(|(path, profile)| {
                matches!(profile.kind, Kind::Service(_)) && flags(path) & MADE_ELSEWHERE == 0
            })
            .collect();
        own.sort_by_key(|(path, profile)| (profile.name.to_lowercase(), path.as_str()));
        let mut found: Vec<(i64, Service)> = Vec::new();
        let mut add = |port: Option<&Port>, own: Option<(&OwnedObjectPath, &Profile)>| {
            let device = port.and_then(|port| Some((port.path, interface(port.path, DEVICE)?)));
            let runs = port.is_some_and(|port| {
                port.kind == WIFI || port.active.as_ref() == own.map(|(path, _)| path)
            });
            let wireless = port.is_some_and(|port| port.kind == WIFI);
            let of_wifi = profiles
                .iter()
                .filter(|(_, profile)| wireless && matches!(profile.kind, Kind::Wifi(_)));
            let metric = match own {
                Some((_, profile)) => profile.metric,
                None => of_wifi
                    .clone()
                    .map(|(_, profile)| profile.metric)
                    .max()
                    .unwrap_or(-1),
            };
            found.push((
                metric,
                Service {
                    kind: port.map(|port| port.kind).unwrap_or(match own {
                        Some((
                            _,
                            Profile {
                                kind: Kind::Service(kind),
                                ..
                            },
                        )) => *kind,
                        _ => ETHERNET,
                    }),
                    name: own
                        .filter(|(path, _)| flags(path) & MADE_BY_NM == 0)
                        .map(|(_, profile)| profile.name.clone())
                        .or_else(|| usb_product(&port?.interface)),
                    driver: device
                        .and_then(|(_, device)| get(device, "Driver"))
                        .unwrap_or_default(),
                    ordinal: 1,
                    device: port.map(|port| port.path.clone()),
                    profiles: match own {
                        Some((path, _)) => vec![path.clone()],
                        None => of_wifi.map(|(path, _)| path.clone()).collect(),
                    },
                    link: device
                        .filter(|_| runs)
                        .and_then(|(_, device)| get(device, "State"))
                        .map_or(Link::Disconnected, link),
                    automatic: own.is_none_or(|(_, profile)| profile.automatic),
                    details: device
                        .map(|(path, device)| match runs {
                            true => details(path, device),
                            false => Details {
                                hardware: get(device, "HwAddress"),
                                interface: get(device, "Interface").unwrap_or_default(),
                                ..Details::default()
                            },
                        })
                        .unwrap_or_default(),
                },
            ));
        };
        let placed = placed(&own, &ports);
        for (index, port) in ports.iter().enumerate() {
            if placed.iter().all(|(_, _, place)| *place != Some(index)) {
                add(Some(port), None);
            }
        }
        for (path, profile, port) in placed {
            add(port.map(|index| &ports[index]), Some((path, profile)));
        }
        found.sort_by_cached_key(|(metric, service)| {
            let device = service.device.as_ref().map(|path| path.to_string());
            (*metric < 0, *metric, device.is_none(), service.kind, device)
        });
        let mut ordinals: HashMap<(u32, Option<String>, String), usize> = HashMap::new();
        found
            .into_iter()
            .map(|(_, mut service)| {
                let alike = (service.kind, service.name.clone(), service.driver.clone());
                let ordinal = ordinals.entry(alike).or_default();
                *ordinal += 1;
                service.ordinal = *ordinal;
                service
            })
            .collect()
    };
    let wifi = devices
        .iter()
        .find(|(_, device)| get::<u32>(device, "DeviceType") == Some(WIFI));
    let wireless = wifi.and_then(|(path, _)| interface(path, WIRELESS));
    let active_profile = wifi.and_then(|(_, device)| profile_of(device));
    let shares = active_profile
        .as_ref()
        .and_then(|profile| profiles.get(profile))
        .is_some_and(|profile| matches!(profile.kind, Kind::Hotspot(_)));
    let known_profile = |ssid: &[u8]| {
        let mut matching = profiles
            .iter()
            .filter(|(_, profile)| profile.kind == Kind::Wifi(ssid.to_vec()))
            .map(|(path, _)| path);
        let first = matching.next()?;
        Some(
            matching
                .chain([first])
                .find(|path| Some(*path) == active_profile.as_ref())
                .unwrap_or(first)
                .clone(),
        )
    };
    let mut networks: Vec<Network> = Vec::new();
    for path in wireless
        .and_then(|wireless| get::<Vec<OwnedObjectPath>>(wireless, "AccessPoints"))
        .unwrap_or_default()
    {
        let Some(point) = interface(&path, ACCESS_POINT) else {
            continue;
        };
        let Some(network) = network(point, path, &known_profile) else {
            continue;
        };
        match networks.iter_mut().find(|seen| seen.ssid == network.ssid) {
            Some(seen) if seen.bars < network.bars => *seen = network,
            Some(_) => {}
            None => networks.push(network),
        }
    }
    networks.sort_by_cached_key(|item| item.name.to_lowercase());
    let active_connections: Vec<(&OwnedObjectPath, &Properties)> = objects
        .iter()
        .filter_map(|(path, interfaces)| Some((path, interfaces.get(ACTIVE)?)))
        .collect();
    let current = wifi.filter(|_| !shares).and_then(|(path, device)| {
        let active: OwnedObjectPath = get(device, "ActiveConnection")?;
        let active = interface(&active, ACTIVE)?;
        let point: OwnedObjectPath =
            wireless.and_then(|wireless| get(wireless, "ActiveAccessPoint"))?;
        let mut network = network(interface(&point, ACCESS_POINT)?, point, &known_profile)?;
        network.profile = get(active, "Connection");
        Some(Current {
            network,
            link: link(get(device, "State").unwrap_or_default()),
            details: details(path, device),
        })
    });
    let mut known: Vec<Known> = profiles
        .iter()
        .filter(|(_, profile)| matches!(profile.kind, Kind::Wifi(_)))
        .map(|(path, profile)| Known {
            name: profile.name.clone(),
            profile: path.clone(),
        })
        .collect();
    known.sort_by_cached_key(|item| item.name.to_lowercase());
    let mut vpns: Vec<Vpn> = profiles
        .iter()
        .filter_map(|(path, profile)| {
            let Kind::Vpn(kind) = &profile.kind else {
                return None;
            };
            let of_another_app = flags(path) & MADE_ELSEWHERE != 0;
            if kind == TUNNEL && !of_another_app {
                return None;
            }
            let maker = OTHER_APPS
                .iter()
                .find(|(interface, ..)| of_another_app && *interface == profile.interface);
            let active = active_connections.iter().find(|(_, active)| {
                get::<String>(active, "Uuid").as_deref() == Some(&profile.uuid)
            });
            let link = match active.and_then(|(_, active)| get::<u32>(active, "State")) {
                Some(ACTIVE_ACTIVATED) => Link::Connected,
                Some(state) if state < ACTIVE_ACTIVATED => Link::Connecting,
                _ => Link::Disconnected,
            };
            let connected = active.filter(|_| link == Link::Connected);
            Some(Vpn {
                name: maker.map_or(profile.name.clone(), |(_, name, _)| (*name).to_owned()),
                uuid: profile.uuid.clone(),
                kind: kind.clone(),
                automatic: profile.automatic,
                since: connected_since(&profile.uuid, connected.map(|(path, _)| path.as_str())),
                details: connected
                    .map(|(path, active)| details(path, active))
                    .unwrap_or_default(),
                profile: path.clone(),
                active: active.map(|(path, _)| (*path).clone()),
                link,
                of_another_app,
                app: maker.and_then(|(.., app)| *app),
            })
        })
        .collect();
    vpns.sort_by_cached_key(|item| item.name.to_lowercase());
    let hotspot = profiles
        .iter()
        .filter_map(|(path, profile)| match &profile.kind {
            Kind::Hotspot(ssid) => Some((path, ssid)),
            _ => None,
        })
        .min_by_key(|(path, _)| (Some(*path) != active_profile.as_ref(), path.as_str()))
        .map(|(path, ssid)| Hotspot {
            name: String::from_utf8_lossy(ssid).into_owned(),
            profile: path.clone(),
            active: wifi
                .filter(|_| shares)
                .and_then(|(_, device)| get(device, "ActiveConnection")),
        });
    Ok(Nm {
        can_share: wireless
            .and_then(|wireless| get::<u32>(wireless, "WirelessCapabilities"))
            .is_some_and(|abilities| abilities & CAN_BE_ACCESS_POINT != 0),
        hotspot,
        wifi_enabled: manager
            .and_then(|manager| get(manager, "WirelessEnabled"))
            .unwrap_or_default(),
        wifi: wifi.map(|(path, _)| (*path).clone()),
        last_scan: wireless
            .and_then(|wireless| get(wireless, "LastScan"))
            .unwrap_or_default(),
        current,
        networks,
        known,
        services,
        vpns,
    })
}

fn link(state: u32) -> Link {
    match state {
        DEVICE_ACTIVATED => Link::Connected,
        DEVICE_PREPARING..DEVICE_ACTIVATED => Link::Connecting,
        _ => Link::Disconnected,
    }
}

fn network(
    point: &Properties,
    path: OwnedObjectPath,
    known_profile: &impl Fn(&[u8]) -> Option<OwnedObjectPath>,
) -> Option<Network> {
    let ssid: Vec<u8> = get(point, "Ssid").filter(|ssid: &Vec<u8>| !ssid.is_empty())?;
    let strength: u8 = get(point, "Strength").unwrap_or_default();
    let flags: u32 = get(point, "Flags").unwrap_or_default();
    let keys = get::<u32>(point, "WpaFlags").unwrap_or_default()
        | get::<u32>(point, "RsnFlags").unwrap_or_default();
    Some(Network {
        name: String::from_utf8_lossy(&ssid).into_owned(),
        profile: known_profile(&ssid),
        ssid,
        bars: bars(strength),
        security: Security::of(flags, keys),
        access_point: path,
    })
}

pub(crate) fn bars(strength: u8) -> u8 {
    (strength / STRENGTH_PER_BAR + 1).min(3)
}

fn call(
    bus: &Connection,
    path: &str,
    interface: &str,
    method: &str,
    body: &(impl zbus::export::serde::Serialize + zbus::zvariant::DynamicType),
) -> zbus::Result<Message> {
    bus.call_method(Some(NM), path, Some(interface), method, body)
}

pub(crate) fn costs_money() -> bool {
    crate::bus::system()
        .and_then(|bus| properties(&bus, NM, NM_PATH, NM))
        .is_ok_and(|network| {
            get(&network, "Metered").is_some_and(|metered| METERED.contains(&metered))
        })
}

pub fn set_wifi_enabled(bus: &Connection, enabled: bool) -> zbus::Result<()> {
    set(bus, NM, NM_PATH, NM, "WirelessEnabled", enabled)
}

pub fn toggle_wifi(bus: &Connection) -> zbus::Result<()> {
    let manager = properties(bus, NM, NM_PATH, NM)?;
    set_wifi_enabled(
        bus,
        !get::<bool>(&manager, "WirelessEnabled").unwrap_or_default(),
    )
}

pub fn scan(bus: &Connection, device: &str) -> zbus::Result<()> {
    call(
        bus,
        device,
        WIRELESS,
        "RequestScan",
        &(HashMap::<&str, Value>::new(),),
    )
    .map(drop)
}

pub fn disconnect(bus: &Connection, device: &str) -> zbus::Result<()> {
    call(bus, device, DEVICE, "Disconnect", &()).map(drop)
}

pub fn forget(bus: &Connection, profile: &str) -> zbus::Result<()> {
    call(bus, profile, PROFILE, "Delete", &()).map(drop)
}

pub fn activate(bus: &Connection, profile: &str) -> zbus::Result<OwnedObjectPath> {
    let root = ObjectPath::try_from("/")?;
    call(
        bus,
        NM_PATH,
        NM,
        "ActivateConnection",
        &(ObjectPath::try_from(profile)?, &root, &root),
    )?
    .body()
    .deserialize()
}

pub fn deactivate(bus: &Connection, active: &str) -> zbus::Result<()> {
    call(
        bus,
        NM_PATH,
        NM,
        "DeactivateConnection",
        &(ObjectPath::try_from(active)?,),
    )
    .map(drop)
}

#[derive(Debug, PartialEq)]
pub enum Joined {
    Connected,
    WrongPassword,
    Failed,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Asks {
    ThisApp,
    TheDesktop,
}

pub struct Join {
    pub device: OwnedObjectPath,
    pub ssid: Vec<u8>,
    pub access_point: Option<OwnedObjectPath>,
    pub profile: Option<OwnedObjectPath>,
    pub security: Security,
    pub password: Option<Zeroizing<String>>,
    pub enterprise: Option<Eap>,
    pub asks: Asks,
}

pub fn first_time(device: OwnedObjectPath, network: &Network) -> Join {
    Join {
        device,
        ssid: network.ssid.clone(),
        access_point: Some(network.access_point.clone()),
        profile: None,
        security: network.security,
        password: None,
        enterprise: None,
        asks: Asks::TheDesktop,
    }
}

const WANTS_NEW: u32 = 0x2;

struct Declining;

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.NetworkManager.SecretAgent")]
pub enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    PermissionDenied(String),
    UserCanceled(String),
    NoSecrets(String),
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.SecretAgent")]
impl Declining {
    fn get_secrets(
        &self,
        _connection: Settings,
        _path: OwnedObjectPath,
        _setting: String,
        _hints: Vec<String>,
        flags: u32,
    ) -> Result<Settings, AgentError> {
        Err(match flags & WANTS_NEW {
            0 => not_here(),
            _ => AgentError::UserCanceled("the app asks by itself".into()),
        })
    }

    fn cancel_get_secrets(&self, _path: OwnedObjectPath, _setting: String) {}

    fn save_secrets(
        &self,
        _connection: Settings,
        _path: OwnedObjectPath,
    ) -> Result<(), AgentError> {
        Err(not_here())
    }

    fn delete_secrets(&self, _connection: Settings, _path: OwnedObjectPath) {}
}

fn not_here() -> AgentError {
    AgentError::NoSecrets("another agent keeps the secrets".into())
}

pub fn register_agent(bus: &Connection, id: &str) -> zbus::Result<()> {
    call(
        bus,
        AGENTS_PATH,
        AGENTS,
        "RegisterWithCapabilities",
        &(id, AGENT_KNOWS_HINTS),
    )
    .map(drop)
}

pub fn join(bus: &Connection, join: Join) -> zbus::Result<Joined> {
    let declines = join.asks == Asks::ThisApp
        && bus.object_server().at(AGENT_PATH, Declining)?
        && register_agent(bus, &format!("org.malaysia.join{}", std::process::id())).is_ok();
    let joined = join_now(bus, join);
    if declines {
        let _ = call(bus, AGENTS_PATH, AGENTS, "Unregister", &());
        let _ = bus.object_server().remove::<Declining, _>(AGENT_PATH);
    }
    joined
}

fn join_now(bus: &Connection, join: Join) -> zbus::Result<Joined> {
    let changes = state_changes(bus)?;
    let point = match &join.access_point {
        Some(point) => point.as_ref(),
        None => ObjectPath::try_from("/")?,
    };
    let secure = |settings: &mut Settings| {
        let password = join.password.as_ref().map(|password| password.as_str());
        join.security.write(settings, password);
        if let Some(enterprise) = &join.enterprise {
            enterprise.write(settings);
            if enterprise.secret.is_none() {
                let flags = format!("{}-flags", enterprise.secret_key());
                put(settings, nm_profile::ENTERPRISE, &flags, ASKED);
            }
        }
    };
    let (active, created) = match &join.profile {
        Some(profile) => {
            if join.password.is_some() || join.enterprise.is_some() {
                let mut settings = nm_profile::read(bus, profile)?;
                secure(&mut settings);
                nm_profile::save(bus, profile, settings)?;
            }
            let active = call(
                bus,
                NM_PATH,
                NM,
                "ActivateConnection",
                &(profile, &join.device, &point),
            )?
            .body()
            .deserialize::<OwnedObjectPath>()?;
            (active, None)
        }
        None => {
            let mut settings = new(&String::from_utf8_lossy(&join.ssid), WIFI_TYPE);
            put(&mut settings, WIFI_TYPE, "ssid", join.ssid.clone());
            if join.access_point.is_none() {
                put(&mut settings, WIFI_TYPE, "hidden", true);
            }
            if join.asks == Asks::ThisApp {
                secure(&mut settings);
            }
            keep_for_this_user(bus, &mut settings)?;
            let (profile, active, _): (OwnedObjectPath, OwnedObjectPath, Properties) = call(
                bus,
                NM_PATH,
                NM,
                "AddAndActivateConnection2",
                &(
                    settings,
                    &join.device,
                    &point,
                    HashMap::<&str, Value>::new(),
                ),
            )?
            .body()
            .deserialize()?;
            (active, Some(profile))
        }
    };
    let outcome = settled(changes, &active)?;
    if outcome != Joined::Connected
        && let Some(profile) = created
    {
        forget(bus, profile.as_str())?;
    }
    Ok(outcome)
}

fn state_changes(bus: &Connection) -> zbus::Result<MessageIterator> {
    let rule = zbus::MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(ACTIVE)?
        .member("StateChanged")?
        .build();
    MessageIterator::for_match_rule(rule, bus, None)
}

fn settled(mut changes: MessageIterator, active: &OwnedObjectPath) -> zbus::Result<Joined> {
    loop {
        let Some(Ok(change)) = changes.next() else {
            return Ok(Joined::Failed);
        };
        if change
            .header()
            .path()
            .is_none_or(|path| path.as_str() != active.as_str())
        {
            continue;
        }
        let (state, reason): (u32, u32) = change.body().deserialize()?;
        if let Some(outcome) = outcome(state, reason) {
            return Ok(outcome);
        }
    }
}

pub fn connect(bus: &Connection, profile: &str) -> zbus::Result<Joined> {
    let changes = state_changes(bus)?;
    settled(changes, &activate(bus, profile)?)
}

fn outcome(state: u32, reason: u32) -> Option<Joined> {
    match state {
        ACTIVE_ACTIVATED => Some(Joined::Connected),
        ACTIVE_DEACTIVATED if [REASON_NO_SECRETS, REASON_LOGIN_FAILED].contains(&reason) => {
            Some(Joined::WrongPassword)
        }
        ACTIVE_DEACTIVATED => Some(Joined::Failed),
        _ => None,
    }
}

pub fn share(
    bus: &Connection,
    device: &str,
    hotspot: Option<&str>,
    name: &str,
    password: Option<&str>,
) -> zbus::Result<()> {
    let profile = match hotspot {
        Some(profile) => {
            let mut settings = nm_profile::read(bus, profile)?;
            let kept = ssid(&settings).unwrap_or_default();
            if String::from_utf8_lossy(&kept) != name {
                put(&mut settings, WIFI_TYPE, "ssid", name.as_bytes().to_vec());
            }
            if let Some(password) = password {
                put_secret(&mut settings, SECURITY, "psk", password);
            }
            nm_profile::save(bus, profile, settings)?;
            ObjectPath::try_from(profile)?.to_owned().into()
        }
        None => {
            let mut settings = new(name, WIFI_TYPE);
            put(&mut settings, "connection", "autoconnect", false);
            let mode = ACCESS_POINT_MODE.to_owned();
            put(&mut settings, WIFI_TYPE, "mode", mode);
            put(&mut settings, WIFI_TYPE, "ssid", name.as_bytes().to_vec());
            put(&mut settings, "ipv4", "method", "shared".to_owned());
            Security::Personal.write(&mut settings, password);
            nm_profile::add(bus, settings)?
        }
    };
    nm_profile::renew_lease(bus, &profile, device)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_activation_ends_connected_refused_for_its_secret_or_failed_and_waits_otherwise() {
        assert_eq!(outcome(ACTIVE_ACTIVATED, 0), Some(Joined::Connected));
        assert_eq!(
            outcome(ACTIVE_DEACTIVATED, REASON_NO_SECRETS),
            Some(Joined::WrongPassword)
        );
        assert_eq!(
            outcome(ACTIVE_DEACTIVATED, REASON_LOGIN_FAILED),
            Some(Joined::WrongPassword)
        );
        assert_eq!(outcome(ACTIVE_DEACTIVATED, 1), Some(Joined::Failed));
        assert_eq!(outcome(1, 0), None);
    }

    #[test]
    fn a_network_that_offers_more_than_one_way_is_joined_by_the_one_every_card_knows() {
        assert_eq!(Security::of(0, 0), Security::Open);
        assert_eq!(Security::of(AP_PRIVACY, 0), Security::Wep);
        assert_eq!(
            Security::of(AP_PRIVACY, KEYS_PERSONAL | KEYS_SAE | 0x88),
            Security::Personal
        );
        assert_eq!(Security::of(AP_PRIVACY, KEYS_SAE), Security::Sae);
        assert_eq!(Security::of(0, KEYS_OWE), Security::Enhanced);
        assert_eq!(Security::of(AP_PRIVACY, 0x2000), Security::Enterprise);
    }

    #[test]
    fn a_profile_goes_to_the_port_that_runs_it_or_to_the_first_it_fits() {
        let path = |name: &str| OwnedObjectPath::try_from(format!("/{name}")).unwrap();
        let profile = |interface: &str, hardware: &str, kind| Profile {
            uuid: String::new(),
            name: String::new(),
            kind: Kind::Service(kind),
            interface: interface.into(),
            hardware: hardware.into(),
            automatic: true,
            metric: -1,
        };
        let (first, second) = (path("first"), path("second"));
        let port = |path, interface: &str, hardware: &str, active| Port {
            path,
            kind: ETHERNET,
            interface: interface.into(),
            hardware: hardware.into(),
            active,
        };
        let ports = [
            port(&first, "eth0", "02:00:00:00:00:01", None),
            port(&second, "eth1", "02:00:00:00:00:02", Some(path("runs"))),
        ];
        let cases = [
            ("anywhere", profile("", "", ETHERNET), Some(0)),
            ("runs", profile("", "", ETHERNET), Some(1)),
            ("named", profile("eth1", "", ETHERNET), Some(1)),
            ("bound", profile("", "02:00:00:00:00:02", ETHERNET), Some(1)),
            ("unplugged", profile("eth9", "", ETHERNET), None),
            ("vlan", profile("", "", VLAN), None),
        ];
        for (name, profile, port) in cases {
            let own = path(name);
            assert_eq!(placed(&[(&own, &profile)], &ports)[0].2, port, "{name}");
        }
    }
}
