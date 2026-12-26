use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};

use zbus::blocking::Connection;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zeroize::Zeroizing;

use crate::bus::{Properties, get, properties};
use crate::nm::{
    ACTIVE, DEVICE, NM, NM_PATH, PROFILE, SECURITY, SETTINGS, SETTINGS_PATH, WIFI_TYPE, WIREGUARD,
};

pub type Settings = HashMap<String, Properties>;

pub const CONNECTION: &str = "connection";
pub const IPV4: &str = "ipv4";
pub const IPV6: &str = "ipv6";
pub const ENTERPRISE: &str = "802-1x";
pub const ETHERNET_TYPE: &str = "802-3-ethernet";
pub const PLUGIN_VPN: &str = "vpn";
const WITH_SECRETS: [&str; 4] = [SECURITY, ENTERPRISE, PLUGIN_VPN, WIREGUARD];
const NOTES: &str = "user";
const AUTOMATIC_NOTE: &str = "org.malaysia.connect-automatically";
const REPLACED: [(&str, &str); 6] = [
    (IPV4, "addresses"),
    (IPV4, "dns"),
    (IPV4, "routes"),
    (IPV6, "addresses"),
    (IPV6, "dns"),
    (IPV6, "routes"),
];
const MODIFY_SYSTEM: &str = "org.freedesktop.NetworkManager.settings.modify.system";
const TO_DISK: u32 = 0x1;
const METERED: i32 = 1;
const FIRST_METRIC: i64 = 100;
const METRIC_STEP: i64 = 10;
pub const SAVED: u32 = 0;
pub const KEYRING: u32 = 1;
pub const ASKED: u32 = 2;

pub fn owned(value: impl Into<Value<'static>>) -> OwnedValue {
    OwnedValue::try_from(value.into()).expect("settings hold no file descriptors")
}

pub fn text(settings: &Settings, setting: &str, key: &str) -> String {
    settings
        .get(setting)
        .and_then(|values| get(values, key))
        .unwrap_or_default()
}

pub fn put(settings: &mut Settings, setting: &str, key: &str, value: impl Into<Value<'static>>) {
    settings
        .entry(setting.to_owned())
        .or_default()
        .insert(key.to_owned(), owned(value));
}

pub fn put_or_clear(settings: &mut Settings, setting: &str, key: &str, value: &str) {
    match value.trim() {
        "" => _ = settings.entry(setting.to_owned()).or_default().remove(key),
        value => put(settings, setting, key, value.to_owned()),
    }
}

fn call<R>(
    bus: &Connection,
    path: &str,
    interface: &str,
    method: &str,
    body: &(impl zbus::export::serde::Serialize + zbus::zvariant::DynamicType),
) -> zbus::Result<R>
where
    R: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
{
    bus.call_method(Some(NM), path, Some(interface), method, body)?
        .body()
        .deserialize()
}

pub fn read(bus: &Connection, profile: &str) -> zbus::Result<Settings> {
    call(bus, profile, PROFILE, "GetSettings", &())
}

pub fn secrets(bus: &Connection, profile: &str, setting: &str) -> zbus::Result<Settings> {
    call(bus, profile, PROFILE, "GetSecrets", &(setting,))
}

fn without_replaced(mut settings: Settings) -> Settings {
    for (setting, key) in REPLACED {
        if let Some(values) = settings.get_mut(setting) {
            values.remove(key);
        }
    }
    settings
}

pub fn keep_other_secrets(settings: &mut Settings, kept: Settings) {
    for (setting, secrets) in kept {
        let Some(values) = settings.get_mut(&setting) else {
            continue;
        };
        for (key, secret) in secrets {
            match key.as_str() {
                "secrets" => {
                    let mut all: HashMap<String, String> = secret.try_into().unwrap_or_default();
                    all.extend(
                        get::<HashMap<String, String>>(values, "secrets").unwrap_or_default(),
                    );
                    values.insert(key, owned(all));
                }
                "peers" => keep_shared_keys(values, secret),
                _ => _ = values.entry(key).or_insert(secret),
            }
        }
    }
}

fn keep_shared_keys(values: &mut Properties, kept: OwnedValue) {
    let kept: Vec<Properties> = kept.try_into().unwrap_or_default();
    let mut peers: Vec<Properties> = get(values, "peers").unwrap_or_default();
    for peer in &mut peers {
        let key: Option<String> = get(peer, "public-key");
        let shared = kept
            .iter()
            .find(|kept| get(kept, "public-key") == key)
            .and_then(|kept| kept.get("preshared-key")?.try_clone().ok());
        if let Some(shared) = shared {
            peer.entry("preshared-key".to_owned()).or_insert(shared);
        }
    }
    values.insert("peers".to_owned(), owned(peers));
}

pub fn save(bus: &Connection, profile: &str, settings: Settings) -> zbus::Result<()> {
    call::<Properties>(
        bus,
        profile,
        PROFILE,
        "Update2",
        &(
            without_replaced(settings),
            TO_DISK,
            HashMap::<&str, Value>::new(),
        ),
    )
    .map(drop)
}

pub fn save_with_secret(
    bus: &Connection,
    profile: &str,
    setting: &str,
    mut settings: Settings,
) -> zbus::Result<()> {
    let kept = secrets(bus, profile, setting)?;
    keep_other_secrets(&mut settings, kept);
    save(bus, profile, settings)
}

pub fn add(bus: &Connection, mut settings: Settings) -> zbus::Result<OwnedObjectPath> {
    keep_for_this_user(bus, &mut settings)?;
    call(
        bus,
        SETTINGS_PATH,
        SETTINGS,
        "AddConnection",
        &(without_replaced(settings),),
    )
}

pub fn keep_for_this_user(bus: &Connection, settings: &mut Settings) -> zbus::Result<()> {
    let allowed: HashMap<String, String> = call(bus, NM_PATH, NM, "GetPermissions", &())?;
    if allowed
        .get(MODIFY_SYSTEM)
        .is_none_or(|answer| answer != "yes")
        && let Ok(user) = std::env::var("USER")
    {
        put(
            settings,
            CONNECTION,
            "permissions",
            vec![format!("user:{user}:")],
        );
    }
    Ok(())
}

pub fn new(name: &str, kind: &str) -> Settings {
    let mut settings = Settings::from([(kind.to_owned(), Properties::new())]);
    put(&mut settings, CONNECTION, "id", name.to_owned());
    put(&mut settings, CONNECTION, "type", kind.to_owned());
    settings
}

pub fn duplicate(bus: &Connection, profile: &str, name: &str) -> zbus::Result<()> {
    let mut settings = read(bus, profile)?;
    for setting in WITH_SECRETS {
        if settings.contains_key(setting) {
            let kept = secrets(bus, profile, setting)?;
            keep_other_secrets(&mut settings, kept);
        }
    }
    put(&mut settings, CONNECTION, "id", name.to_owned());
    if let Some(connection) = settings.get_mut(CONNECTION) {
        connection.remove("uuid");
        connection.remove("timestamp");
    }
    add(bus, settings).map(drop)
}

pub fn rename(bus: &Connection, profile: &str, name: &str) -> zbus::Result<()> {
    let mut settings = read(bus, profile)?;
    put(&mut settings, CONNECTION, "id", name.to_owned());
    save(bus, profile, settings)
}

pub fn is_automatic(settings: &Settings) -> bool {
    let values = |setting| settings.get(setting);
    match settings.contains_key(PLUGIN_VPN) {
        true => values(NOTES)
            .and_then(|notes| get::<HashMap<String, String>>(notes, "data"))
            .is_some_and(|notes| notes.contains_key(AUTOMATIC_NOTE)),
        false => values(CONNECTION)
            .and_then(|connection| get(connection, "autoconnect"))
            .unwrap_or(true),
    }
}

pub fn put_automatic(settings: &mut Settings, on: bool) {
    if !settings.contains_key(PLUGIN_VPN) {
        return put(settings, CONNECTION, "autoconnect", on);
    }
    let mut notes: HashMap<String, String> = settings
        .get(NOTES)
        .and_then(|notes| get(notes, "data"))
        .unwrap_or_default();
    match on {
        true => _ = notes.insert(AUTOMATIC_NOTE.to_owned(), "yes".to_owned()),
        false => _ = notes.remove(AUTOMATIC_NOTE),
    }
    put(settings, NOTES, "data", notes);
}

pub fn set_automatic(bus: &Connection, profile: &str, on: bool) -> zbus::Result<()> {
    let mut settings = read(bus, profile)?;
    put_automatic(&mut settings, on);
    save(bus, profile, settings)
}

pub fn set_order(bus: &Connection, services: &[Vec<OwnedObjectPath>]) -> zbus::Result<()> {
    for (place, profiles) in services.iter().enumerate() {
        let metric = FIRST_METRIC + METRIC_STEP * place as i64;
        for profile in profiles {
            let mut settings = read(bus, profile)?;
            put(&mut settings, IPV4, "route-metric", metric);
            put(&mut settings, IPV6, "route-metric", metric);
            save(bus, profile, settings)?;
            use_now(bus, profile)?;
        }
    }
    Ok(())
}

pub fn use_now(bus: &Connection, profile: &str) -> zbus::Result<()> {
    let manager = properties(bus, NM, NM_PATH, NM)?;
    let root = ObjectPath::try_from("/")?;
    for active in get::<Vec<OwnedObjectPath>>(&manager, "ActiveConnections").unwrap_or_default() {
        let Ok(active) = properties(bus, NM, &active, ACTIVE) else {
            continue;
        };
        if get::<OwnedObjectPath>(&active, "Connection").is_none_or(|used| used.as_str() != profile)
        {
            continue;
        }
        let devices: Vec<OwnedObjectPath> = get(&active, "Devices").unwrap_or_default();
        let is_vpn = get::<bool>(&active, "Vpn").unwrap_or_default();
        let device = devices.first().filter(|_| !is_vpn);
        let applied = device.is_some_and(|device| {
            let unchanged = (Settings::new(), 0u64, 0u32);
            call::<()>(bus, device, DEVICE, "Reapply", &unchanged).is_ok()
        });
        if !applied {
            let device = device.map_or(root.clone(), |device| device.as_ref());
            call::<OwnedObjectPath>(
                bus,
                NM_PATH,
                NM,
                "ActivateConnection",
                &(ObjectPath::try_from(profile)?, device, &root),
            )?;
        }
    }
    Ok(())
}

pub fn renew_lease(bus: &Connection, profile: &str, device: &str) -> zbus::Result<()> {
    call::<OwnedObjectPath>(
        bus,
        NM_PATH,
        NM,
        "ActivateConnection",
        &(
            ObjectPath::try_from(profile)?,
            ObjectPath::try_from(device)?,
            ObjectPath::try_from("/")?,
        ),
    )
    .map(drop)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ip {
    pub method: String,
    pub address: String,
    pub prefix: Option<u32>,
    pub router: String,
    pub dns: Vec<String>,
    pub search: Vec<String>,
    pub client_id: String,
    pub only_its_network: bool,
}

impl Ip {
    pub fn read(settings: &Settings, family: &str) -> Ip {
        let values = settings.get(family);
        let list = |key| -> Vec<String> {
            values
                .and_then(|values| get(values, key))
                .unwrap_or_default()
        };
        let first = values
            .and_then(|values| get::<Vec<HashMap<String, OwnedValue>>>(values, "address-data"))
            .and_then(|addresses| addresses.into_iter().next())
            .unwrap_or_default();
        Ip {
            method: match text(settings, family, "method") {
                method if method.is_empty() => "auto".to_owned(),
                method => method,
            },
            address: get(&first, "address").unwrap_or_default(),
            prefix: get(&first, "prefix"),
            router: text(settings, family, "gateway"),
            dns: list("dns-data"),
            search: list("dns-search"),
            client_id: text(settings, family, "dhcp-client-id"),
            only_its_network: values
                .and_then(|values| get(values, "never-default"))
                .unwrap_or_default(),
        }
    }

    pub fn write(&self, settings: &mut Settings, family: &str) {
        let mut addresses: Vec<HashMap<String, OwnedValue>> = settings
            .get(family)
            .and_then(|values| get(values, "address-data"))
            .unwrap_or_default();
        if !addresses.is_empty() {
            addresses.remove(0);
        }
        let manual = self.method == "manual";
        if let Some(prefix) = self.prefix.filter(|_| manual) {
            let own = HashMap::from([
                ("address".to_owned(), owned(self.address.trim().to_owned())),
                ("prefix".to_owned(), owned(prefix)),
            ]);
            addresses.insert(0, own);
        }
        if !manual {
            addresses.clear();
        }
        put(settings, family, "method", self.method.clone());
        put(settings, family, "address-data", addresses);
        put_or_clear(
            settings,
            family,
            "gateway",
            match manual && !self.only_its_network {
                true => &self.router,
                false => "",
            },
        );
        let resolves = self.resolves_names();
        let list = |list: &[String]| if resolves { list.to_vec() } else { Vec::new() };
        put(settings, family, "dns-data", list(&self.dns));
        put(settings, family, "dns-search", list(&self.search));
        put(
            settings,
            family,
            "ignore-auto-dns",
            resolves && !self.dns.is_empty(),
        );
        put(settings, family, "never-default", self.only_its_network);
        if family == IPV4 {
            put_or_clear(settings, family, "dhcp-client-id", &self.client_id);
        }
    }

    pub fn resolves_names(&self) -> bool {
        ["auto", "manual", "dhcp"].contains(&self.method.as_str())
    }

    pub fn is_valid(&self, family: &str) -> bool {
        let is_address = |text: &str| match family {
            IPV4 => text.trim().parse::<Ipv4Addr>().is_ok(),
            _ => text.trim().parse::<Ipv6Addr>().is_ok(),
        };
        self.method != "manual"
            || (is_address(&self.address)
                && self.prefix.is_some()
                && (self.router.trim().is_empty() || is_address(&self.router)))
    }
}

pub fn prefix(text: &str, family: &str) -> Option<u32> {
    let text = text.trim();
    let longest = if family == IPV4 { 32 } else { 128 };
    match text.parse::<u32>() {
        Ok(length) => (1..=longest).contains(&length).then_some(length),
        Err(_) if family == IPV4 => {
            let mask = u32::from(text.parse::<Ipv4Addr>().ok()?);
            let length = mask.leading_ones();
            (length > 0 && mask.checked_shl(length).unwrap_or(0) == 0).then_some(length)
        }
        Err(_) => None,
    }
}

pub fn mask(prefix: u32) -> String {
    let bits = u32::MAX.checked_shl(32 - prefix.min(32)).unwrap_or(0);
    Ipv4Addr::from(bits).to_string()
}

#[derive(Clone, Default, PartialEq)]
pub struct Edits {
    pub v4: Ip,
    pub v6: Ip,
    pub automatic: bool,
    pub saves_data: bool,
    pub assigned_hardware: String,
    pub mtu: u32,
    pub enterprise: Option<Eap>,
}

impl Edits {
    pub fn read(settings: &Settings) -> Edits {
        let hardware = hardware_setting(settings);
        Edits {
            v4: Ip::read(settings, IPV4),
            v6: Ip::read(settings, IPV6),
            automatic: is_automatic(settings),
            saves_data: metered(settings) == METERED,
            assigned_hardware: hardware
                .map(|setting| text(settings, setting, "assigned-mac-address"))
                .unwrap_or_default(),
            mtu: hardware
                .and_then(|setting| get(&settings[setting], "mtu"))
                .unwrap_or_default(),
            enterprise: settings
                .contains_key(ENTERPRISE)
                .then(|| Eap::read(settings)),
        }
    }

    pub fn write(&self, settings: &mut Settings) {
        self.v4.write(settings, IPV4);
        self.v6.write(settings, IPV6);
        put_automatic(settings, self.automatic);
        if self.saves_data != (metered(settings) == METERED) {
            let metered = if self.saves_data { METERED } else { 0 };
            put(settings, CONNECTION, "metered", metered);
        }
        if let Some(setting) = hardware_setting(settings) {
            put_or_clear(
                settings,
                setting,
                "assigned-mac-address",
                &self.assigned_hardware,
            );
            put(settings, setting, "mtu", self.mtu);
        }
        match &self.enterprise {
            Some(enterprise) => enterprise.write(settings),
            None => _ = settings.remove(ENTERPRISE),
        }
    }
}

fn metered(settings: &Settings) -> i32 {
    settings
        .get(CONNECTION)
        .and_then(|connection| get(connection, "metered"))
        .unwrap_or_default()
}

fn hardware_setting(settings: &Settings) -> Option<&'static str> {
    [WIFI_TYPE, ETHERNET_TYPE]
        .into_iter()
        .find(|setting| settings.contains_key(*setting))
}

pub fn is_hardware_address(text: &str) -> bool {
    let bytes: Vec<&str> = text.trim().split(':').collect();
    bytes.len() == 6
        && bytes
            .iter()
            .all(|byte| byte.len() == 2 && u8::from_str_radix(byte, 16).is_ok())
}

pub const EAP: [&str; 4] = ["peap", "ttls", "tls", "pwd"];

#[derive(Clone, Default, PartialEq)]
pub struct Eap {
    pub method: String,
    pub inner: String,
    pub identity: String,
    pub anonymous: String,
    pub domain: String,
    pub checks_server: bool,
    pub authority: Option<PathBuf>,
    pub certificate: Option<PathBuf>,
    pub key: Option<PathBuf>,
    pub secret: Option<Zeroizing<String>>,
}

impl Eap {
    pub fn read(settings: &Settings) -> Eap {
        let values = settings.get(ENTERPRISE);
        let file = |key| {
            let bytes: Vec<u8> = values.and_then(|values| get(values, key))?;
            let path = bytes.strip_prefix(b"file://")?;
            let path = path.strip_suffix(b"\0").unwrap_or(path);
            Some(PathBuf::from(String::from_utf8_lossy(path).into_owned()))
        };
        let methods: Vec<String> = values
            .and_then(|values| get(values, "eap"))
            .unwrap_or_default();
        let authority = file("ca-cert");
        Eap {
            method: methods
                .into_iter()
                .next()
                .unwrap_or_else(|| EAP[0].to_owned()),
            inner: match text(settings, ENTERPRISE, "phase2-auth") {
                inner if inner.is_empty() => "mschapv2".to_owned(),
                inner => inner,
            },
            identity: text(settings, ENTERPRISE, "identity"),
            anonymous: text(settings, ENTERPRISE, "anonymous-identity"),
            domain: text(settings, ENTERPRISE, "domain-suffix-match"),
            checks_server: values.is_none()
                || authority.is_some()
                || values
                    .and_then(|values| get(values, "system-ca-certs"))
                    .unwrap_or_default(),
            authority,
            certificate: file("client-cert"),
            key: file("private-key"),
            secret: None,
        }
    }

    pub fn secret_key(&self) -> &'static str {
        match self.method.as_str() {
            "tls" => "private-key-password",
            _ => "password",
        }
    }

    pub fn write(&self, settings: &mut Settings) {
        let file = |settings: &mut Settings, key: &str, path: Option<&PathBuf>| match path {
            Some(path) => put(settings, ENTERPRISE, key, certificate(path)),
            None => {
                _ = settings
                    .entry(ENTERPRISE.to_owned())
                    .or_default()
                    .remove(key)
            }
        };
        let tls = self.method == "tls";
        let tunnelled = ["peap", "ttls"].contains(&self.method.as_str());
        let certified = tls || tunnelled;
        put(settings, ENTERPRISE, "eap", vec![self.method.clone()]);
        put_or_clear(settings, ENTERPRISE, "identity", &self.identity);
        for (key, value, used) in [
            ("phase2-auth", &self.inner, tunnelled),
            ("anonymous-identity", &self.anonymous, tunnelled),
            ("domain-suffix-match", &self.domain, certified),
        ] {
            put_or_clear(settings, ENTERPRISE, key, if used { value } else { "" });
        }
        let authority = self
            .authority
            .as_ref()
            .filter(|_| certified && self.checks_server);
        put(
            settings,
            ENTERPRISE,
            "system-ca-certs",
            certified && self.checks_server && authority.is_none(),
        );
        file(settings, "ca-cert", authority);
        file(
            settings,
            "client-cert",
            self.certificate.as_ref().filter(|_| tls),
        );
        file(settings, "private-key", self.key.as_ref().filter(|_| tls));
        if let Some(secret) = &self.secret {
            put(
                settings,
                ENTERPRISE,
                self.secret_key(),
                secret.as_str().to_owned(),
            );
        }
    }

    pub fn is_complete(&self) -> bool {
        !self.identity.trim().is_empty()
            && (self.method != "tls" || (self.certificate.is_some() && self.key.is_some()))
    }
}

fn certificate(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    [b"file://", path.as_os_str().as_bytes(), b"\0"].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mask_is_a_length_or_an_unbroken_run_of_ones() {
        assert_eq!(prefix("255.255.255.0", IPV4), Some(24));
        assert_eq!(prefix("255.255.255.255", IPV4), Some(32));
        assert_eq!(prefix(" 24 ", IPV4), Some(24));
        for wrong in ["255.0.255.0", "0.0.0.0", "33", "0", "", "a"] {
            assert_eq!(prefix(wrong, IPV4), None, "{wrong}");
        }
        assert_eq!(prefix("64", IPV6), Some(64));
        assert_eq!(prefix("255.255.255.0", IPV6), None);
        assert_eq!(mask(24), "255.255.255.0");
        assert_eq!(mask(0), "0.0.0.0");
    }

    #[test]
    fn a_change_of_address_keeps_the_others_and_what_the_form_does_not_show() {
        let other = |address: &str| {
            HashMap::from([
                ("address".to_owned(), owned(address.to_owned())),
                ("prefix".to_owned(), owned(24u32)),
            ])
        };
        let mut settings = Settings::new();
        put(&mut settings, IPV4, "method", "manual".to_owned());
        put(
            &mut settings,
            IPV4,
            "address-data",
            vec![other("192.0.2.1"), other("192.0.2.2")],
        );
        put(&mut settings, IPV4, "may-fail", false);
        let mut ip = Ip::read(&settings, IPV4);
        assert_eq!((ip.address.as_str(), ip.prefix), ("192.0.2.1", Some(24)));
        ip.address = "192.0.2.9".into();
        ip.dns = vec!["192.0.2.53".into()];
        assert!(ip.is_valid(IPV4));
        ip.write(&mut settings, IPV4);
        let values = &settings[IPV4];
        let addresses: Vec<HashMap<String, OwnedValue>> = get(values, "address-data").unwrap();
        let addresses: Vec<String> = addresses
            .iter()
            .filter_map(|address| get(address, "address"))
            .collect();
        assert_eq!(addresses, ["192.0.2.9", "192.0.2.2"]);
        assert_eq!(get::<bool>(values, "may-fail"), Some(false));
        assert_eq!(get::<bool>(values, "ignore-auto-dns"), Some(true));
        ip.method = "auto".into();
        ip.dns.clear();
        ip.write(&mut settings, IPV4);
        let values = &settings[IPV4];
        assert_eq!(get::<bool>(values, "ignore-auto-dns"), Some(false));
        assert!(
            get::<Vec<HashMap<String, OwnedValue>>>(values, "address-data")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_new_secret_replaces_its_own_and_keeps_the_rest() {
        let vpn = |secrets: &[(&str, &str)]| {
            let secrets: HashMap<String, String> = secrets
                .iter()
                .map(|(key, secret)| ((*key).to_owned(), (*secret).to_owned()))
                .collect();
            let mut settings = Settings::new();
            put(&mut settings, "vpn", "secrets", secrets);
            settings
        };
        let mut settings = vpn(&[("password", "new")]);
        keep_other_secrets(
            &mut settings,
            vpn(&[("password", "old"), ("cert-pass", "kept")]),
        );
        let secrets: HashMap<String, String> = get(&settings["vpn"], "secrets").unwrap();
        assert_eq!(secrets["password"], "new");
        assert_eq!(secrets["cert-pass"], "kept");

        let peers = |peers: &[(&str, Option<&str>)]| {
            let peers: Vec<Properties> = peers
                .iter()
                .map(|(public, shared)| {
                    [("public-key", Some(*public)), ("preshared-key", *shared)]
                        .into_iter()
                        .filter_map(|(key, value)| Some((key.to_owned(), owned(value?.to_owned()))))
                        .collect()
                })
                .collect();
            let mut settings = Settings::new();
            put(&mut settings, "wireguard", "peers", peers);
            settings
        };
        let mut settings = peers(&[("b", None), ("c", None), ("a", Some("new"))]);
        keep_other_secrets(
            &mut settings,
            peers(&[("a", Some("old")), ("b", Some("kept"))]),
        );
        let peers: Vec<Properties> = get(&settings["wireguard"], "peers").unwrap();
        let shared: Vec<Option<String>> = peers
            .iter()
            .map(|peer| get(peer, "preshared-key"))
            .collect();
        assert_eq!(shared, [Some("kept".into()), None, Some("new".into())]);
    }

    #[test]
    fn an_enterprise_network_checks_its_server_unless_told_not_to() {
        let mut eap = Eap::read(&Settings::new());
        assert!(eap.checks_server && !eap.is_complete());
        eap.identity = "ana".into();
        eap.authority = Some("/etc/ca.pem".into());
        assert!(eap.is_complete());
        let mut settings = Settings::new();
        eap.write(&mut settings);
        assert!(Eap::read(&settings) == eap);
        eap.checks_server = false;
        eap.write(&mut settings);
        assert!(!settings[ENTERPRISE].contains_key("ca-cert"));
        assert!(!Eap::read(&settings).checks_server);
    }
}
