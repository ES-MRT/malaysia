use std::collections::HashMap;

use futures_channel::mpsc::UnboundedSender;
use zbus::Message;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zeroize::Zeroizing;

use crate::bus::{Feed, Properties, follow, get, managed_objects, properties, set};

pub(crate) const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const IP4: &str = "org.freedesktop.NetworkManager.IP4Config";
const WIFI_TYPE: &str = "802-11-wireless";
const SECURITY: &str = "802-11-wireless-security";
const VPN_TYPES: [&str; 2] = ["vpn", "wireguard"];
pub(crate) const ETHERNET: u32 = 1;
pub const WIFI: u32 = 2;
pub const BLUETOOTH: u32 = 5;
pub const MODEM: u32 = 8;
pub const BRIDGE: u32 = 13;
const SERVICE_KINDS: [u32; 5] = [ETHERNET, WIFI, BLUETOOTH, MODEM, BRIDGE];
const DEVICE_ACTIVATED: u32 = 100;
const DEVICE_PREPARING: u32 = 40;
const ACTIVE_ACTIVATED: u32 = 2;
const ACTIVE_DEACTIVATED: u32 = 4;
const REASON_NO_SECRETS: u32 = 9;
const REASON_LOGIN_FAILED: u32 = 10;
const AP_PRIVACY: u32 = 0x1;
const UPDATE_TO_DISK: u32 = 0x1;
const STRENGTH_PER_BAR: u8 = 34;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Connected,
    Connecting,
    Disconnected,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub address: Option<String>,
    pub router: Option<String>,
    pub hardware: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub name: String,
    pub ssid: Vec<u8>,
    pub bars: u8,
    pub locked: bool,
    pub access_point: OwnedObjectPath,
    pub profile: Option<OwnedObjectPath>,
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
    pub ordinal: usize,
    pub device: OwnedObjectPath,
    pub link: Link,
    pub details: Details,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vpn {
    pub name: String,
    pub profile: OwnedObjectPath,
    pub active: Option<OwnedObjectPath>,
    pub link: Link,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub name: String,
    pub profile: OwnedObjectPath,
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
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Wifi(Vec<u8>),
    Vpn,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
struct Profile {
    uuid: String,
    name: String,
    kind: Kind,
}

type ProfileSettings = HashMap<String, HashMap<String, OwnedValue>>;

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

fn profile_settings(bus: &Connection, path: &ObjectPath) -> zbus::Result<ProfileSettings> {
    bus.call_method(Some(NM), path, Some(PROFILE), "GetSettings", &())?
        .body()
        .deserialize()
}

fn profile(bus: &Connection, path: &ObjectPath) -> Option<Profile> {
    let settings = profile_settings(bus, path).ok()?;
    let connection = settings.get("connection")?;
    let kind: String = get(connection, "type")?;
    Some(Profile {
        uuid: get(connection, "uuid")?,
        name: get(connection, "id")?,
        kind: match kind.as_str() {
            WIFI_TYPE => Kind::Wifi(get(settings.get(WIFI_TYPE)?, "ssid")?),
            kind if VPN_TYPES.contains(&kind) => Kind::Vpn,
            _ => Kind::Other,
        },
    })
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
    let details = |device: &Properties| Details {
        address: get::<OwnedObjectPath>(device, "Ip4Config")
            .and_then(|config| interface(&config, IP4))
            .and_then(|config| get::<Vec<HashMap<String, OwnedValue>>>(config, "AddressData"))
            .and_then(|addresses| get(addresses.first()?, "address")),
        router: get::<OwnedObjectPath>(device, "Ip4Config")
            .and_then(|config| interface(&config, IP4))
            .and_then(|config| get::<String>(config, "Gateway"))
            .filter(|router| !router.is_empty()),
        hardware: interface_hardware(device),
    };
    let mut ordinals: HashMap<u32, usize> = HashMap::new();
    let services = devices
        .iter()
        .map(|(path, device)| {
            let kind = get(device, "DeviceType").unwrap_or_default();
            let ordinal = ordinals.entry(kind).or_default();
            *ordinal += 1;
            Service {
                kind,
                ordinal: *ordinal,
                device: (*path).clone(),
                link: link(get(device, "State").unwrap_or_default()),
                details: details(device),
            }
        })
        .collect();
    let wifi = devices
        .iter()
        .find(|(_, device)| get::<u32>(device, "DeviceType") == Some(WIFI));
    let wireless = wifi.and_then(|(path, _)| interface(path, WIRELESS));
    let active_profile: Option<OwnedObjectPath> = wifi
        .and_then(|(_, device)| get::<OwnedObjectPath>(device, "ActiveConnection"))
        .and_then(|active| interface(&active, ACTIVE))
        .and_then(|active| get(active, "Connection"));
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
    let current = wifi.and_then(|(_, device)| {
        let active: OwnedObjectPath = get(device, "ActiveConnection")?;
        let active = interface(&active, ACTIVE)?;
        let point: OwnedObjectPath =
            wireless.and_then(|wireless| get(wireless, "ActiveAccessPoint"))?;
        let mut network = network(interface(&point, ACCESS_POINT)?, point, &known_profile)?;
        network.profile = get(active, "Connection");
        Some(Current {
            network,
            link: link(get(device, "State").unwrap_or_default()),
            details: details(device),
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
        .filter(|(_, profile)| profile.kind == Kind::Vpn)
        .map(|(path, profile)| {
            let active = active_connections.iter().find(|(_, active)| {
                get::<String>(active, "Uuid").as_deref() == Some(&profile.uuid)
            });
            Vpn {
                name: profile.name.clone(),
                profile: path.clone(),
                active: active.map(|(path, _)| (*path).clone()),
                link: match active.and_then(|(_, active)| get::<u32>(active, "State")) {
                    Some(ACTIVE_ACTIVATED) => Link::Connected,
                    Some(state) if state < ACTIVE_ACTIVATED => Link::Connecting,
                    _ => Link::Disconnected,
                },
            }
        })
        .collect();
    vpns.sort_by_cached_key(|item| item.name.to_lowercase());
    Ok(Nm {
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

fn interface_hardware(device: &Properties) -> Option<String> {
    get::<String>(device, "HwAddress").filter(|address| !address.is_empty())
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
        locked: flags & AP_PRIVACY != 0 || keys != 0,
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

pub struct Join {
    pub device: OwnedObjectPath,
    pub ssid: Vec<u8>,
    pub access_point: Option<OwnedObjectPath>,
    pub profile: Option<OwnedObjectPath>,
    pub password: Option<Zeroizing<String>>,
}

pub fn join(bus: &Connection, join: Join) -> zbus::Result<Joined> {
    let rule = zbus::MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(ACTIVE)?
        .member("StateChanged")?
        .build();
    let mut changes = MessageIterator::for_match_rule(rule, bus, None)?;
    let point = match &join.access_point {
        Some(point) => point.as_ref(),
        None => ObjectPath::try_from("/")?,
    };
    let (active, created) = match (&join.profile, &join.password) {
        (Some(profile), None) => (
            call(
                bus,
                NM_PATH,
                NM,
                "ActivateConnection",
                &(profile, &join.device, &point),
            )?
            .body()
            .deserialize::<OwnedObjectPath>()?,
            None,
        ),
        (Some(profile), Some(password)) => {
            let mut settings = profile_settings(bus, profile)?;
            settings
                .entry(SECURITY.to_owned())
                .or_default()
                .insert("psk".to_owned(), Value::from(password.as_str()).try_into()?);
            call(
                bus,
                profile.as_str(),
                PROFILE,
                "Update2",
                &(settings, UPDATE_TO_DISK, HashMap::<&str, Value>::new()),
            )?;
            (
                call(
                    bus,
                    NM_PATH,
                    NM,
                    "ActivateConnection",
                    &(profile, &join.device, &point),
                )?
                .body()
                .deserialize::<OwnedObjectPath>()?,
                None,
            )
        }
        (None, password) => {
            let mut wireless: HashMap<&str, Value> =
                HashMap::from([("ssid", Value::from(join.ssid.as_slice()))]);
            if join.access_point.is_none() {
                wireless.insert("hidden", Value::from(true));
            }
            let mut settings: HashMap<&str, HashMap<&str, Value>> = HashMap::from([
                (
                    "connection",
                    HashMap::from([
                        (
                            "id",
                            Value::from(String::from_utf8_lossy(&join.ssid).into_owned()),
                        ),
                        ("type", Value::from(WIFI_TYPE)),
                    ]),
                ),
                (WIFI_TYPE, wireless),
            ]);
            if let Some(password) = password {
                settings.insert(
                    SECURITY,
                    HashMap::from([
                        ("key-mgmt", Value::from("wpa-psk")),
                        ("psk", Value::from(password.as_str())),
                    ]),
                );
            }
            let (profile, active, _): (
                OwnedObjectPath,
                OwnedObjectPath,
                HashMap<String, OwnedValue>,
            ) = call(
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
    let outcome = loop {
        let Some(Ok(change)) = changes.next() else {
            break Joined::Failed;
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
            break outcome;
        }
    };
    if outcome != Joined::Connected
        && let Some(profile) = created
    {
        forget(bus, profile.as_str())?;
    }
    Ok(outcome)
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

pub fn import(file: &std::path::Path, kind: &str) -> std::io::Result<std::process::ExitStatus> {
    std::process::Command::new("nmcli")
        .args(["connection", "import", "type", kind, "file"])
        .arg(file)
        .status()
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
}
