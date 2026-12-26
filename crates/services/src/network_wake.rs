use std::collections::HashMap;
use std::path::Path;

use futures_channel::mpsc::UnboundedSender;
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::bus::{Feed, Properties, call_authorized, follow, get, managed_objects};

const NM: &str = "org.freedesktop.NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const WIRED: &str = "802-3-ethernet";
const SIGN_IN: &str = "802-1x";
const WAKE_ON_LAN: &str = "wake-on-lan";
const ETHERNET: u32 = 1;
const ACTIVATED: u32 = 100;
const TO_DISK: u32 = 0x1;
const OFF: u32 = 0;
const DRIVER_CHOOSES: u32 = 0x1;
const MAGIC_PACKET: u32 = 0x40;

type Settings = HashMap<String, HashMap<String, OwnedValue>>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetworkWake(pub Option<bool>);

struct Card {
    path: OwnedObjectPath,
    wakes: bool,
    active: bool,
}

pub fn watch(sender: UnboundedSender<Feed<NetworkWake>>) {
    follow(
        NM,
        |bus, _| {
            let cards = cards(bus)?;
            let by_driver = cards.iter().any(|card| card.wakes);
            let profiles = wired_profiles(bus)?;
            let offered = !cards.is_empty() && !profiles.is_empty();
            Ok(NetworkWake(offered.then(|| {
                profiles
                    .iter()
                    .all(|(_, settings)| wakes(settings, by_driver))
            })))
        },
        sender,
    );
}

fn cards(bus: &Connection) -> zbus::Result<Vec<Card>> {
    Ok(managed_objects(bus, NM, "/org/freedesktop")?
        .into_iter()
        .filter_map(|(path, interfaces)| {
            let device: &Properties = interfaces.get(DEVICE)?;
            let name: String = get(device, "Interface")?;
            let wakeup = Path::new("/sys/class/net")
                .join(name)
                .join("device/power/wakeup");
            let wakeup = std::fs::read_to_string(wakeup).ok()?;
            let can_wake = matches!(wakeup.trim(), "enabled" | "disabled");
            (get(device, "DeviceType") == Some(ETHERNET) && can_wake).then(|| Card {
                path,
                wakes: wakeup.trim() == "enabled",
                active: get(device, "State") == Some(ACTIVATED),
            })
        })
        .collect())
}

fn wired_profiles(bus: &Connection) -> zbus::Result<Vec<(OwnedObjectPath, Settings)>> {
    let profiles: Vec<OwnedObjectPath> = bus
        .call_method(
            Some(NM),
            SETTINGS_PATH,
            Some(SETTINGS),
            "ListConnections",
            &(),
        )?
        .body()
        .deserialize()?;
    Ok(profiles
        .into_iter()
        .filter_map(|path| {
            let settings: Settings = bus
                .call_method(Some(NM), &path, Some(PROFILE), "GetSettings", &())
                .and_then(|reply| reply.body().deserialize())
                .ok()?;
            let kind: String = get(settings.get("connection")?, "type")?;
            (kind == WIRED).then_some((path, settings))
        })
        .collect())
}

fn wakes(settings: &Settings, by_driver: bool) -> bool {
    match settings
        .get(WIRED)
        .and_then(|wired| get::<u32>(wired, WAKE_ON_LAN))
    {
        None | Some(DRIVER_CHOOSES) => by_driver,
        Some(chosen) => chosen & MAGIC_PACKET != 0,
    }
}

pub fn set(bus: &Connection, on: bool) -> zbus::Result<()> {
    let wanted = match on {
        true => MAGIC_PACKET,
        false => OFF,
    };
    for (path, mut settings) in wired_profiles(bus)? {
        if settings.contains_key(SIGN_IN) {
            let secrets: Settings =
                call_authorized(bus, NM, path.as_str(), PROFILE, "GetSecrets", &(SIGN_IN,))?;
            for (group, kept) in secrets {
                settings.entry(group).or_default().extend(kept);
            }
        }
        settings
            .entry(WIRED.to_owned())
            .or_default()
            .insert(WAKE_ON_LAN.to_owned(), wanted.into());
        call_authorized::<_, HashMap<String, OwnedValue>>(
            bus,
            NM,
            path.as_str(),
            PROFILE,
            "Update2",
            &(settings, TO_DISK, HashMap::<&str, Value>::new()),
        )?;
    }
    for card in cards(bus)?.iter().filter(|card| card.active) {
        call_authorized::<_, ()>(
            bus,
            NM,
            card.path.as_str(),
            DEVICE,
            "Reapply",
            &(Settings::new(), 0u64, 0u32),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_that_leaves_waking_to_the_driver_shows_what_the_driver_does() {
        let profile = |wake: Option<u32>| -> Settings {
            let wired = wake.map(|wake| (WAKE_ON_LAN.to_owned(), wake.into()));
            HashMap::from([(WIRED.to_owned(), wired.into_iter().collect())])
        };
        for by_driver in [true, false] {
            assert_eq!(wakes(&profile(None), by_driver), by_driver);
            assert_eq!(wakes(&profile(Some(DRIVER_CHOOSES)), by_driver), by_driver);
            assert!(wakes(&profile(Some(MAGIC_PACKET | 0x2)), by_driver));
            assert!(!wakes(&profile(Some(OFF)), by_driver));
        }
    }
}
