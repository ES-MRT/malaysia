use futures_channel::mpsc::UnboundedSender;
use zbus::blocking::Connection;
use zbus::zvariant::OwnedObjectPath;

use malaysia_config::{Energy, LowPowerMode};

use crate::bus::{Feed, follow, get, properties, set};

const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const UPOWER_DEVICE: &str = "org.freedesktop.UPower.Device";
const BATTERY_TYPE: u32 = 2;
const PROFILES: &str = "net.hadess.PowerProfiles";
const PROFILES_PATH: &str = "/net/hadess/PowerProfiles";
pub const POWER_SAVER: &str = "power-saver";
const BALANCED: &str = "balanced";

#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    pub percentage: f64,
    pub capacity: f64,
    pub state: u32,
    pub seconds_to_empty: i64,
    pub seconds_to_full: i64,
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
    pub offered: Vec<String>,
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

pub fn read_supply(bus: &Connection) -> zbus::Result<Supply> {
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
            state: get(&device, "State").unwrap_or_default(),
            seconds_to_empty: get(&device, "TimeToEmpty").unwrap_or_default(),
            seconds_to_full: get(&device, "TimeToFull").unwrap_or_default(),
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

pub fn read_profiles(bus: &Connection) -> zbus::Result<Profiles> {
    let profiles = properties(bus, PROFILES, PROFILES_PATH, PROFILES)?;
    let offered: Vec<std::collections::HashMap<String, zbus::zvariant::OwnedValue>> =
        get(&profiles, "Profiles").unwrap_or_default();
    let offered: Vec<String> = offered
        .iter()
        .filter_map(|profile| get(profile, "Profile"))
        .collect();
    Ok(Profiles {
        active: get(&profiles, "ActiveProfile").unwrap_or_default(),
        power_saver: offered.iter().any(|profile| profile == POWER_SAVER),
        offered,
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

fn profile_change(
    mode: LowPowerMode,
    on_battery: bool,
    active: &str,
    before: Option<&str>,
) -> Option<(String, Option<String>)> {
    match (mode.applies(on_battery), active == POWER_SAVER) {
        (true, false) => Some((POWER_SAVER.to_owned(), Some(active.to_owned()))),
        (false, true) => Some((before.unwrap_or(BALANCED).to_owned(), None)),
        _ => None,
    }
}

pub fn choose_low_power(mode: LowPowerMode, on_battery: bool, active: &str) -> Option<String> {
    if let Err(error) = malaysia_config::store("energy", "low-power-mode", mode.key()) {
        eprintln!("low-power-mode was not saved: {error}");
    }
    let before = Energy::load().profile_before_low_power;
    let (profile, remembered) = profile_change(mode, on_battery, active, before.as_deref())?;
    if let Some(remembered) = remembered
        && let Err(error) = malaysia_config::store("energy", "profile-before-low-power", remembered)
    {
        eprintln!("the power profile was not saved: {error}");
    }
    Some(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_power_saves_the_profile_it_replaces_and_turning_it_off_restores_it() {
        assert_eq!(
            profile_change(LowPowerMode::Always, false, "performance", None),
            Some((POWER_SAVER.to_owned(), Some("performance".to_owned())))
        );
        assert_eq!(
            profile_change(LowPowerMode::Never, false, POWER_SAVER, Some("performance")),
            Some(("performance".to_owned(), None))
        );
        assert_eq!(
            profile_change(LowPowerMode::Never, false, POWER_SAVER, None),
            Some((BALANCED.to_owned(), None))
        );
        assert_eq!(
            profile_change(LowPowerMode::OnBattery, false, BALANCED, None),
            None
        );
        assert_eq!(
            profile_change(LowPowerMode::OnAdapter, true, POWER_SAVER, Some(BALANCED)),
            Some((BALANCED.to_owned(), None))
        );
    }
}
