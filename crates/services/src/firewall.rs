use std::collections::HashMap;

use zbus::blocking::Connection;
use zbus::zvariant::OwnedObjectPath;

use crate::bus::{Presence, Properties, call_authorized, get, presence, properties, system};

pub const FIREWALLD: &str = "org.fedoraproject.FirewallD1";
const PATH: &str = "/org/fedoraproject/FirewallD1";
const ZONES: &str = "org.fedoraproject.FirewallD1.zone";
const SAVED_PATH: &str = "/org/fedoraproject/FirewallD1/config";
const SAVED: &str = "org.fedoraproject.FirewallD1.config";
const SAVED_ZONE: &str = "org.fedoraproject.FirewallD1.config.zone";
pub(crate) const SYSTEMD: &str = "org.freedesktop.systemd1";
pub(crate) const SYSTEMD_PATH: &str = "/org/freedesktop/systemd1";
pub(crate) const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const UNIT: &str = "org.freedesktop.systemd1.Unit";
const FIREWALLD_UNIT: &str = "firewalld.service";
const OTHER_UNITS: [&str; 2] = ["firewall.service", "nftables.service"];
const UFW: &str = "/etc/ufw/ufw.conf";
const PING: &str = "echo-request";
pub const BLOCKS_ALL: &str = "drop";
const OFFERED: [&str; 14] = [
    "ssh",
    "samba",
    "nfs",
    "http",
    "https",
    "ipp",
    "mdns",
    "rdp",
    "vnc-server",
    "kdeconnect",
    "syncthing",
    "transmission-client",
    "steam-streaming",
    "minidlna",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Incoming {
    pub id: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    pub zone: String,
    pub zones: Vec<String>,
    pub allowed: Vec<Incoming>,
    pub offered: Vec<Incoming>,
    pub answers_ping: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Firewall {
    Loading,
    Missing,
    ReadOnly(bool),
    Off,
    On(Rules),
}

impl Firewall {
    pub fn is_on(&self) -> bool {
        matches!(self, Firewall::On(_) | Firewall::ReadOnly(true))
    }
}

pub fn reader() -> impl FnMut() -> Firewall + Send + 'static {
    let mut titles = HashMap::new();
    move || {
        system()
            .and_then(|bus| read(&bus, &mut titles))
            .unwrap_or(Firewall::Missing)
    }
}

fn read(bus: &Connection, titles: &mut HashMap<String, String>) -> zbus::Result<Firewall> {
    if presence(bus, FIREWALLD)? == Presence::Active {
        return rules(bus, titles).map(Firewall::On);
    }
    let ufw = std::fs::read_to_string(UFW).ok();
    if let Some(on) = ufw.map(|contents| ufw_is_on(&contents)) {
        return Ok(Firewall::ReadOnly(on));
    }
    if unit(bus, FIREWALLD_UNIT).is_some() {
        return Ok(Firewall::Off);
    }
    let others: Vec<bool> = OTHER_UNITS
        .iter()
        .filter_map(|name| unit(bus, name))
        .collect();
    Ok(match others.is_empty() {
        true => Firewall::Missing,
        false => Firewall::ReadOnly(others.contains(&true)),
    })
}

fn ufw_is_on(contents: &str) -> bool {
    contents
        .lines()
        .filter_map(|line| line.trim().split_once('='))
        .any(|(key, value)| key == "ENABLED" && value.trim_matches('"') == "yes")
}

pub(crate) fn unit(bus: &Connection, name: &str) -> Option<bool> {
    let path: OwnedObjectPath = bus
        .call_method(
            Some(SYSTEMD),
            SYSTEMD_PATH,
            Some(MANAGER),
            "LoadUnit",
            &(name,),
        )
        .ok()?
        .body()
        .deserialize()
        .ok()?;
    let unit = properties(bus, SYSTEMD, &path, UNIT).ok()?;
    (get::<String>(&unit, "LoadState")? == "loaded")
        .then(|| get::<String>(&unit, "ActiveState").as_deref() == Some("active"))
}

fn ask<R>(
    bus: &Connection,
    interface: &str,
    method: &str,
    body: &(impl zbus::export::serde::Serialize + zbus::zvariant::DynamicType),
) -> zbus::Result<R>
where
    R: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
{
    bus.call_method(Some(FIREWALLD), PATH, Some(interface), method, body)?
        .body()
        .deserialize()
}

fn rules(bus: &Connection, titles: &mut HashMap<String, String>) -> zbus::Result<Rules> {
    let zone: String = ask(bus, FIREWALLD, "getDefaultZone", &())?;
    let mut zones: Vec<String> = ask(bus, ZONES, "getZones", &())?;
    zones.sort();
    let mut allowed: Vec<String> = ask(bus, ZONES, "getServices", &(&zone,))?;
    allowed.sort();
    let known: Vec<String> = ask(bus, FIREWALLD, "listServices", &())?;
    let mut incoming = |id: &str| Incoming {
        id: id.to_owned(),
        title: titles
            .entry(id.to_owned())
            .or_insert_with(|| {
                ask::<Properties>(bus, FIREWALLD, "getServiceSettings2", &(id,))
                    .ok()
                    .and_then(|service| get(&service, "short"))
                    .unwrap_or_else(|| id.to_owned())
            })
            .clone(),
    };
    Ok(Rules {
        answers_ping: !ask::<bool>(bus, ZONES, "queryIcmpBlock", &(&zone, PING))?,
        offered: OFFERED
            .iter()
            .filter(|id| known.iter().any(|known| known == *id))
            .filter(|id| allowed.iter().all(|allowed| allowed != *id))
            .map(|id| incoming(id))
            .collect(),
        allowed: allowed.iter().map(|id| incoming(id)).collect(),
        zones,
        zone,
    })
}

pub fn turn(bus: &Connection, on: bool) -> zbus::Result<()> {
    let systemd = |method, body: &_| {
        call_authorized::<_, OwnedObjectPath>(bus, SYSTEMD, SYSTEMD_PATH, MANAGER, method, body)
    };
    let method = if on { "StartUnit" } else { "StopUnit" };
    systemd(method, &(FIREWALLD_UNIT, "replace"))?;
    let units = [FIREWALLD_UNIT];
    let authorized = zbus::proxy::MethodFlags::AllowInteractiveAuth.into();
    let manager = zbus::blocking::Proxy::new(bus, SYSTEMD, SYSTEMD_PATH, MANAGER)?;
    type Changes = Vec<(String, String, String)>;
    match on {
        true => manager
            .call_with_flags::<_, _, (bool, Changes)>(
                "EnableUnitFiles",
                authorized,
                &(units.as_slice(), false, true),
            )
            .map(drop),
        false => manager
            .call_with_flags::<_, _, Changes>(
                "DisableUnitFiles",
                authorized,
                &(units.as_slice(), false),
            )
            .map(drop),
    }
}

pub fn set_zone(bus: &Connection, zone: &str) -> zbus::Result<()> {
    call_authorized(bus, FIREWALLD, PATH, FIREWALLD, "setDefaultZone", &(zone,))
}

fn change_now_and_later(
    bus: &Connection,
    zone: &str,
    method: &str,
    item: &str,
    timeout: Option<i32>,
) -> zbus::Result<()> {
    let _: String = match timeout {
        Some(timeout) => {
            call_authorized(bus, FIREWALLD, PATH, ZONES, method, &(zone, item, timeout))?
        }
        None => call_authorized(bus, FIREWALLD, PATH, ZONES, method, &(zone, item))?,
    };
    let saved: OwnedObjectPath = bus
        .call_method(
            Some(FIREWALLD),
            SAVED_PATH,
            Some(SAVED),
            "getZoneByName",
            &(zone,),
        )?
        .body()
        .deserialize()?;
    call_authorized(bus, FIREWALLD, &saved, SAVED_ZONE, method, &(item,))
}

pub fn allow(bus: &Connection, zone: &str, service: &str, allowed: bool) -> zbus::Result<()> {
    match allowed {
        true => change_now_and_later(bus, zone, "addService", service, Some(0)),
        false => change_now_and_later(bus, zone, "removeService", service, None),
    }
}

pub fn answer_ping(bus: &Connection, zone: &str, answers: bool) -> zbus::Result<()> {
    match answers {
        true => change_now_and_later(bus, zone, "removeIcmpBlock", PING, None),
        false => change_now_and_later(bus, zone, "addIcmpBlock", PING, Some(0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ufw_is_on_only_when_its_file_says_yes() {
        assert!(ufw_is_on("# ENABLED=no\nENABLED=yes\nLOGLEVEL=low\n"));
        assert!(!ufw_is_on("ENABLED=no\n"));
        assert!(!ufw_is_on("# ENABLED=yes\n"));
    }
}
