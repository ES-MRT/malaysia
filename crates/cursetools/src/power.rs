use futures_channel::mpsc::UnboundedSender;
use zbus::blocking::Connection;
use zbus::zvariant::OwnedObjectPath;

use crate::bus::{Feed, follow, get, properties, set};

const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const UPOWER_DEVICE: &str = "org.freedesktop.UPower.Device";
const BATTERY_TYPE: u32 = 2;
const PROFILES: &str = "net.hadess.PowerProfiles";
const PROFILES_PATH: &str = "/net/hadess/PowerProfiles";
pub const POWER_SAVER: &str = "power-saver";

#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    pub percentage: f64,
    pub capacity: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Supply {
    pub on_battery: bool,
    pub battery: Option<Battery>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profiles {
    pub active: String,
    pub power_saver: bool,
}

pub fn has_battery() -> bool {
    std::fs::read_dir("/sys/class/power_supply")
        .into_iter()
        .flatten()
        .flatten()
        .any(|supply| {
            std::fs::read_to_string(supply.path().join("type"))
                .is_ok_and(|kind| kind.trim() == "Battery")
        })
}

pub fn watch_supply(sender: UnboundedSender<Feed<Supply>>) {
    follow(UPOWER, |bus, _| read_supply(bus), sender);
}

fn read_supply(bus: &Connection) -> zbus::Result<Supply> {
    let devices: Vec<OwnedObjectPath> = bus
        .call_method(
            Some(UPOWER),
            UPOWER_PATH,
            Some(UPOWER),
            "EnumerateDevices",
            &(),
        )?
        .body()
        .deserialize()?;
    let battery = devices
        .iter()
        .filter_map(|path| properties(bus, UPOWER, path, UPOWER_DEVICE).ok())
        .find(|device| {
            get::<u32>(device, "Type") == Some(BATTERY_TYPE)
                && get::<bool>(device, "PowerSupply") == Some(true)
                && get::<bool>(device, "IsPresent") == Some(true)
        })
        .map(|device| Battery {
            percentage: get(&device, "Percentage").unwrap_or_default(),
            capacity: get(&device, "Capacity").unwrap_or_default(),
        });
    Ok(Supply {
        on_battery: get(&properties(bus, UPOWER, UPOWER_PATH, UPOWER)?, "OnBattery")
            .unwrap_or_default(),
        battery,
    })
}

pub fn watch_profiles(sender: UnboundedSender<Feed<Profiles>>) {
    follow(PROFILES, |bus, _| read_profiles(bus), sender);
}

fn read_profiles(bus: &Connection) -> zbus::Result<Profiles> {
    let profiles = properties(bus, PROFILES, PROFILES_PATH, PROFILES)?;
    let offered: Vec<std::collections::HashMap<String, zbus::zvariant::OwnedValue>> =
        get(&profiles, "Profiles").unwrap_or_default();
    Ok(Profiles {
        active: get(&profiles, "ActiveProfile").unwrap_or_default(),
        power_saver: offered
            .iter()
            .any(|profile| get::<String>(profile, "Profile").as_deref() == Some(POWER_SAVER)),
    })
}

pub fn set_profile(bus: &Connection, profile: String) -> zbus::Result<()> {
    set(
        bus,
        PROFILES,
        PROFILES_PATH,
        PROFILES,
        "ActiveProfile",
        profile,
    )
}
