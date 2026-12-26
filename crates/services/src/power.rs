use futures_channel::mpsc::UnboundedSender;
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

pub use config::has_battery;
use config::{Energy, EnergyMode, GameMode};

use crate::bus::{Feed, Properties, follow, get, properties, set};

const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const UPOWER_DEVICE: &str = "org.freedesktop.UPower.Device";
const ALL_BATTERIES: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const LINE_POWER_TYPE: u32 = 1;
const BATTERY_TYPE: u32 = 2;
const MOUSE_TYPE: u32 = 5;
const KEYBOARD_TYPE: u32 = 6;
const PHONE_TYPE: u32 = 8;
const MEDIA_PLAYER_TYPE: u32 = 9;
const TABLET_TYPE: u32 = 10;
const APPLE: &str = "Apple";
const OVER_BLUETOOTH: &str = "/org/bluez";
const TOUCHPAD_TYPE: u32 = 14;
const HEADSET_TYPE: u32 = 17;
const HEADPHONES_TYPE: u32 = 19;

pub const CHARGING: u32 = 1;
pub const FULLY_CHARGED: u32 = 4;
pub const WARNING_LOW: u32 = 3;
pub const WARNING_CRITICAL: u32 = 4;
const PROFILES: &str = "net.hadess.PowerProfiles";
const PROFILES_PATH: &str = "/net/hadess/PowerProfiles";
pub const POWER_SAVER: &str = "power-saver";
const BALANCED: &str = "balanced";
pub const PERFORMANCE: &str = "performance";
const MOST_SAMPLES: u32 = 10_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    pub percentage: f64,
    pub capacity: Option<f64>,
    pub cycles: Option<i32>,
    pub state: u32,
    pub warning: u32,
    pub seconds_to_empty: i64,
    pub seconds_to_full: i64,
    pub charge_limit: Option<ChargeLimit>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChargeLimit {
    pub on: bool,
    pub percent: Option<u32>,
}

impl Battery {
    pub fn time_left(&self) -> Option<TimeLeft> {
        match self.state {
            FULLY_CHARGED => Some(TimeLeft::Full),
            CHARGING => {
                (self.seconds_to_full > 0).then_some(TimeLeft::ToFull(self.seconds_to_full))
            }
            _ => (self.seconds_to_empty > 0).then_some(TimeLeft::ToEmpty(self.seconds_to_empty)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TimeLeft {
    Full,
    ToFull(i64),
    ToEmpty(i64),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Supply {
    pub on_battery: bool,
    pub battery: Option<Battery>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DeviceKind {
    Computer,
    Mouse,
    Keyboard,
    Phone,
    Headphones,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub kind: DeviceKind,
    pub name: String,
    pub percentage: f64,
    pub charging: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profiles {
    pub active: String,
    pub power_saver: bool,
    pub performance: bool,
    pub offered: Vec<String>,
}

pub fn watch_supply(sender: UnboundedSender<Feed<Supply>>) {
    follow(UPOWER, |bus, _| read_supply(bus), sender);
}

fn present_devices(bus: &Connection) -> zbus::Result<Vec<(OwnedObjectPath, Properties)>> {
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
    Ok(devices
        .into_iter()
        .filter_map(|path| {
            let device = properties(bus, UPOWER, &path, UPOWER_DEVICE).ok()?;
            Some((path, device))
        })
        .filter(|(_, device)| get::<bool>(device, "IsPresent") == Some(true))
        .collect())
}

fn powers_the_computer(device: &Properties) -> bool {
    get::<u32>(device, "Type") == Some(BATTERY_TYPE)
        && get::<bool>(device, "PowerSupply") == Some(true)
}

fn batteries(bus: &Connection) -> zbus::Result<Vec<(OwnedObjectPath, Properties)>> {
    let mut devices = present_devices(bus)?;
    devices.retain(|(_, device)| powers_the_computer(device));
    Ok(devices)
}

fn health(batteries: &[Properties]) -> (Option<f64>, Option<i32>) {
    let capacities = batteries
        .iter()
        .filter_map(|battery| get::<f64>(battery, "Capacity"));
    let cycles = batteries
        .iter()
        .filter_map(|battery| get::<i32>(battery, "ChargeCycles"));
    (
        capacities.filter(|left| *left > 0.0).reduce(f64::min),
        cycles.filter(|cycles| *cycles > 0).max(),
    )
}

fn limits_charge(battery: &Properties) -> bool {
    get(battery, "ChargeThresholdSupported") == Some(true)
}

fn charge_limit(batteries: &[Properties]) -> Option<ChargeLimit> {
    let limited: Vec<&Properties> = batteries
        .iter()
        .filter(|battery| limits_charge(battery))
        .collect();
    let first = limited.first()?;
    Some(ChargeLimit {
        on: limited
            .iter()
            .all(|battery| get(battery, "ChargeThresholdEnabled") == Some(true)),
        percent: get::<u32>(first, "ChargeEndThreshold")
            .filter(|percent| (1..100).contains(percent)),
    })
}

pub fn set_charge_limit(bus: &Connection, on: bool) -> zbus::Result<()> {
    for (path, _) in batteries(bus)?
        .iter()
        .filter(|(_, battery)| limits_charge(battery))
    {
        bus.call_method(
            Some(UPOWER),
            path,
            Some(UPOWER_DEVICE),
            "EnableChargeThreshold",
            &(on,),
        )?;
    }
    Ok(())
}

pub fn can_sleep(bus: &Connection) -> zbus::Result<bool> {
    let answer: String = bus
        .call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            "CanSuspend",
            &(),
        )?
        .body()
        .deserialize()?;
    Ok(!matches!(answer.as_str(), "na" | "no"))
}

pub fn critical_action(bus: &Connection) -> zbus::Result<String> {
    bus.call_method(
        Some(UPOWER),
        UPOWER_PATH,
        Some(UPOWER),
        "GetCriticalAction",
        &(),
    )?
    .body()
    .deserialize()
}

pub(crate) fn charge_history(
    bus: &Connection,
    seconds: u32,
) -> zbus::Result<Vec<Vec<(u32, f64, u32)>>> {
    batteries(bus)?
        .iter()
        .filter(|(_, battery)| get(battery, "HasHistory") == Some(true))
        .map(|(path, _)| {
            bus.call_method(
                Some(UPOWER),
                path,
                Some(UPOWER_DEVICE),
                "GetHistory",
                &("charge", seconds, MOST_SAMPLES),
            )?
            .body()
            .deserialize()
        })
        .collect()
}

pub fn read_supply(bus: &Connection) -> zbus::Result<Supply> {
    let batteries: Vec<Properties> = batteries(bus)?
        .into_iter()
        .map(|(_, battery)| battery)
        .collect();
    let battery = match batteries.is_empty() {
        true => None,
        false => {
            let all = properties(bus, UPOWER, ALL_BATTERIES, UPOWER_DEVICE)?;
            let (capacity, cycles) = health(&batteries);
            Some(Battery {
                percentage: get(&all, "Percentage").unwrap_or_default(),
                capacity,
                cycles,
                state: get(&all, "State").unwrap_or_default(),
                warning: get(&all, "WarningLevel").unwrap_or_default(),
                seconds_to_empty: get(&all, "TimeToEmpty").unwrap_or_default(),
                seconds_to_full: get(&all, "TimeToFull").unwrap_or_default(),
                charge_limit: charge_limit(&batteries),
            })
        }
    };
    Ok(Supply {
        on_battery: get(&properties(bus, UPOWER, UPOWER_PATH, UPOWER)?, "OnBattery")
            .unwrap_or_default(),
        battery,
    })
}

pub fn watch_devices(sender: UnboundedSender<Feed<Vec<Device>>>) {
    follow(UPOWER, |bus, _| read_devices(bus), sender);
}

fn read_devices(bus: &Connection) -> zbus::Result<Vec<Device>> {
    let mut devices: Vec<Device> = present_devices(bus)?
        .iter()
        .map(|(_, device)| device)
        .filter(|device| get(device, "Type") != Some(LINE_POWER_TYPE))
        .map(|device| Device {
            kind: match get(device, "Type") {
                Some(BATTERY_TYPE) if powers_the_computer(device) => DeviceKind::Computer,
                Some(MOUSE_TYPE | TOUCHPAD_TYPE) => DeviceKind::Mouse,
                Some(KEYBOARD_TYPE) => DeviceKind::Keyboard,
                Some(PHONE_TYPE) => DeviceKind::Phone,
                Some(HEADSET_TYPE | HEADPHONES_TYPE) => DeviceKind::Headphones,
                _ => DeviceKind::Other,
            },
            name: get(device, "Model").unwrap_or_default(),
            percentage: get(device, "Percentage").unwrap_or_default(),
            charging: matches!(get(device, "State"), Some(CHARGING | FULLY_CHARGED)),
        })
        .collect();
    devices.sort_by_key(|device| device.kind != DeviceKind::Computer);
    Ok(devices)
}

#[derive(Clone, Debug, PartialEq)]
pub struct CabledDevice {
    pub name: String,
    pub is_tablet: bool,
}

pub fn watch_cabled_apple_devices(sender: UnboundedSender<Feed<Vec<CabledDevice>>>) {
    follow(
        UPOWER,
        |bus, _| {
            let devices = present_devices(bus)?;
            Ok(devices
                .iter()
                .filter_map(|(_, device)| cabled_apple_device(device))
                .collect())
        },
        sender,
    );
}

fn cabled_apple_device(device: &Properties) -> Option<CabledDevice> {
    let kind = get(device, "Type")?;
    let text = |key| get::<String>(device, key).unwrap_or_default();
    let found = matches!(kind, PHONE_TYPE | MEDIA_PLAYER_TYPE | TABLET_TYPE)
        && text("Vendor").starts_with(APPLE)
        && !text("NativePath").starts_with(OVER_BLUETOOTH);
    found.then(|| CabledDevice {
        name: text("Model"),
        is_tablet: kind == TABLET_TYPE,
    })
}

pub fn watch_profiles(sender: UnboundedSender<Feed<Profiles>>) {
    follow(PROFILES, |bus, _| read_profiles(bus), sender);
}

pub fn read_profiles(bus: &Connection) -> zbus::Result<Profiles> {
    let profiles = properties(bus, PROFILES, PROFILES_PATH, PROFILES)?;
    let offered: Vec<std::collections::HashMap<String, OwnedValue>> =
        get(&profiles, "Profiles").unwrap_or_default();
    let offered: Vec<String> = offered
        .iter()
        .filter_map(|profile| get(profile, "Profile"))
        .collect();
    Ok(Profiles {
        active: get(&profiles, "ActiveProfile").unwrap_or_default(),
        power_saver: offered.iter().any(|profile| profile == POWER_SAVER),
        performance: offered.iter().any(|profile| profile == PERFORMANCE),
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

pub fn hold_performance(bus: &Connection, reason: &str, app_id: &str) -> zbus::Result<u32> {
    bus.call_method(
        Some(PROFILES),
        PROFILES_PATH,
        Some(PROFILES),
        "HoldProfile",
        &(PERFORMANCE, reason, app_id),
    )?
    .body()
    .deserialize()
}

pub fn release_profile(bus: &Connection, hold: u32) -> zbus::Result<()> {
    bus.call_method(
        Some(PROFILES),
        PROFILES_PATH,
        Some(PROFILES),
        "ReleaseProfile",
        &(hold,),
    )
    .map(drop)
}

fn profile_of(mode: EnergyMode) -> Option<&'static str> {
    match mode {
        EnergyMode::Automatic => None,
        EnergyMode::LowPower => Some(POWER_SAVER),
        EnergyMode::HighPower => Some(PERFORMANCE),
    }
}

fn profile_change(
    from: EnergyMode,
    to: EnergyMode,
    active: &str,
    before: Option<&str>,
) -> Option<(String, Option<String>)> {
    match profile_of(to) {
        Some(profile) => (active != profile).then(|| {
            let chosen = (from == EnergyMode::Automatic).then(|| active.to_owned());
            (profile.to_owned(), chosen)
        }),
        None if active == POWER_SAVER || Some(active) == profile_of(from) => {
            Some((before.unwrap_or(BALANCED).to_owned(), None))
        }
        None => None,
    }
}

pub fn next_profile(from: EnergyMode, to: EnergyMode, active: &str) -> Option<String> {
    let before = Energy::load().profile_before_low_power;
    let (profile, remembered) = profile_change(from, to, active, before.as_deref())?;
    let held_by_a_game = active == PERFORMANCE && GameMode::load().active;
    if let Some(remembered) = remembered.filter(|_| !held_by_a_game) {
        keep("profile-before-low-power", remembered);
    }
    Some(profile)
}

pub fn choose_modes(wanted: Energy, on_battery: bool, active: &str) -> Option<String> {
    let current = Energy::load();
    keep("low-power-mode", wanted.low_power_mode.key());
    keep("high-power-mode", wanted.high_power_mode.key());
    next_profile(current.mode(on_battery), wanted.mode(on_battery), active)
}

pub fn keep(key: &str, value: impl Into<config::StoredValue>) {
    if let Err(error) = config::store("energy", key, value) {
        eprintln!("{key} was not saved: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use EnergyMode::{Automatic, HighPower, LowPower};

    #[test]
    fn a_mode_saves_the_profile_it_replaces_and_automatic_restores_it() {
        let saver = |before: Option<&str>| Some((POWER_SAVER.to_owned(), before.map(Into::into)));
        let back = |profile: &str| Some((profile.to_owned(), None));
        assert_eq!(
            profile_change(Automatic, LowPower, PERFORMANCE, None),
            saver(Some(PERFORMANCE))
        );
        assert_eq!(
            profile_change(LowPower, Automatic, POWER_SAVER, Some(PERFORMANCE)),
            back(PERFORMANCE)
        );
        assert_eq!(
            profile_change(Automatic, Automatic, POWER_SAVER, None),
            back(BALANCED)
        );
        assert_eq!(
            profile_change(Automatic, Automatic, PERFORMANCE, None),
            None
        );
        assert_eq!(
            profile_change(HighPower, LowPower, PERFORMANCE, Some(BALANCED)),
            saver(None)
        );
        assert_eq!(
            profile_change(HighPower, Automatic, PERFORMANCE, None),
            back(BALANCED)
        );
    }

    #[test]
    fn two_batteries_show_the_worst_health_and_most_cycles_and_limit_charge_together() {
        let battery = |capacity: f64, cycles: i32, limited: bool| -> Properties {
            [
                ("Capacity", OwnedValue::from(capacity)),
                ("ChargeCycles", OwnedValue::from(cycles)),
                ("ChargeThresholdSupported", OwnedValue::from(true)),
                ("ChargeThresholdEnabled", OwnedValue::from(limited)),
                ("ChargeEndThreshold", OwnedValue::from(u32::MAX)),
            ]
            .map(|(key, value)| (key.to_owned(), value))
            .into()
        };
        let two = [battery(91.0, 210, true), battery(74.5, -1, false)];
        assert_eq!(health(&two), (Some(74.5), Some(210)));
        assert_eq!(
            charge_limit(&two),
            Some(ChargeLimit {
                on: false,
                percent: None
            })
        );
        assert_eq!(charge_limit(&[Properties::new()]), None);
        assert_eq!(health(&[battery(0.0, 0, false)]), (None, None));
    }
}
