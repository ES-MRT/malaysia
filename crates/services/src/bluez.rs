use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, PoisonError};

use freya_core::prelude::Bytes;
use futures_channel::mpsc::UnboundedSender;
use zbus::blocking::Connection;
use zbus::zvariant::OwnedObjectPath;

use crate::apps::themed_icon;
use crate::bus::{Feed, call_authorized, follow, get, managed_objects, set};

const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub path: OwnedObjectPath,
    pub name: String,
    pub address: String,
    pub trusted: bool,
    pub icon: String,
    pub paired: bool,
    pub connected: bool,
    pub battery: Option<u8>,
}

impl Device {
    pub fn symbolic_icon(&self) -> Option<Bytes> {
        let kind = match self.icon.as_str() {
            "audio-card" => "audio-speakers",
            kind => kind,
        };
        static READ: LazyLock<Mutex<HashMap<PathBuf, Option<Bytes>>>> =
            LazyLock::new(Mutex::default);
        let icon = themed_icon(&format!("{kind}-symbolic"))?;
        let mut read = READ.lock().unwrap_or_else(PoisonError::into_inner);
        read.entry(icon)
            .or_insert_with_key(|icon| std::fs::read(icon).ok().map(Bytes::from))
            .clone()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bluetooth {
    pub adapter: Option<OwnedObjectPath>,
    pub alias: String,
    pub powered: bool,
    pub discovering: bool,
    pub devices: Vec<Device>,
}

pub fn watch(sender: UnboundedSender<Feed<Bluetooth>>) {
    follow(BLUEZ, |bus, _| read(bus), sender);
}

pub fn read(bus: &Connection) -> zbus::Result<Bluetooth> {
    let objects = managed_objects(bus, BLUEZ, "/")?;
    let mut bluetooth = Bluetooth::default();
    let mut adapters: Vec<_> = objects
        .iter()
        .filter_map(|(path, interfaces)| Some((path, interfaces.get(ADAPTER)?)))
        .collect();
    adapters.sort_by_key(|(path, _)| path.as_str());
    if let Some((path, adapter)) = adapters.first() {
        bluetooth.adapter = Some((*path).clone());
        bluetooth.alias = get(adapter, "Alias").unwrap_or_default();
        bluetooth.powered = get(adapter, "Powered").unwrap_or_default();
        bluetooth.discovering = get(adapter, "Discovering").unwrap_or_default();
    }
    bluetooth.devices = objects
        .iter()
        .filter_map(|(path, interfaces)| {
            let device = interfaces.get(DEVICE)?;
            let adapter: OwnedObjectPath = get(device, "Adapter")?;
            (Some(&adapter) == bluetooth.adapter.as_ref()).then_some(())?;
            Some(Device {
                path: path.clone(),
                name: get(device, "Alias").filter(|_| device.contains_key("Name"))?,
                address: get(device, "Address").unwrap_or_default(),
                trusted: get(device, "Trusted").unwrap_or_default(),
                icon: get(device, "Icon").unwrap_or_default(),
                paired: get(device, "Paired").unwrap_or_default(),
                connected: get(device, "Connected").unwrap_or_default(),
                battery: interfaces
                    .get(BATTERY)
                    .and_then(|battery| get(battery, "Percentage")),
            })
        })
        .collect();
    bluetooth
        .devices
        .sort_by_cached_key(|item| item.name.to_lowercase());
    Ok(bluetooth)
}

fn call(bus: &Connection, path: &str, interface: &str, method: &str) -> zbus::Result<()> {
    bus.call_method(Some(BLUEZ), path, Some(interface), method, &())
        .map(drop)
}

pub fn power(bus: &Connection, adapter: &str, on: bool) -> zbus::Result<()> {
    set(bus, BLUEZ, adapter, ADAPTER, "Powered", on)
}

pub fn toggle_power(bus: &Connection) -> zbus::Result<()> {
    let bluetooth = read(bus)?;
    match bluetooth.adapter {
        Some(adapter) => power(bus, &adapter, !bluetooth.powered),
        None => Ok(()),
    }
}

pub fn discover(bus: &Connection, adapter: &str, on: bool) -> zbus::Result<()> {
    set(bus, BLUEZ, adapter, ADAPTER, "Discoverable", on)?;
    call(
        bus,
        adapter,
        ADAPTER,
        if on {
            "StartDiscovery"
        } else {
            "StopDiscovery"
        },
    )
}

pub fn pair(bus: &Connection, device: &str) -> zbus::Result<()> {
    call_authorized::<_, ()>(bus, BLUEZ, device, DEVICE, "Pair", &())?;
    set(bus, BLUEZ, device, DEVICE, "Trusted", true)?;
    call(bus, device, DEVICE, "Connect")
}

pub fn cancel_pairing(bus: &Connection, device: &str) -> zbus::Result<()> {
    call(bus, device, DEVICE, "CancelPairing")
}

pub fn connect(bus: &Connection, device: &str, on: bool) -> zbus::Result<()> {
    call(
        bus,
        device,
        DEVICE,
        if on { "Connect" } else { "Disconnect" },
    )
}

pub fn forget(bus: &Connection, adapter: &str, device: &OwnedObjectPath) -> zbus::Result<()> {
    bus.call_method(
        Some(BLUEZ),
        adapter,
        Some(ADAPTER),
        "RemoveDevice",
        &(device,),
    )
    .map(drop)
}

pub fn rename(bus: &Connection, device: &str, name: &str) -> zbus::Result<()> {
    set(bus, BLUEZ, device, DEVICE, "Alias", name.to_owned())
}

pub fn set_trusted(bus: &Connection, device: &str, on: bool) -> zbus::Result<()> {
    set(bus, BLUEZ, device, DEVICE, "Trusted", on)
}
