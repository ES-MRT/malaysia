use std::process::Command;

use serde_json::{Value, json};
use services::backlight::{self, Backlight};
use services::bus::system;
use services::nm::Link;
use services::sound::{self, Output, pactl};
use services::{bluez, nm, power};
use simple::disks::{self, Disk};
use tools::{number, switch, text};
use zbus::blocking::Connection;

use super::{hundredths, level, told};
use crate::menubar::bus::session;
use crate::menubar::mpris::{self, PATH as PLAYER_PATH, PLAYER, PREFIX as PLAYERS};

const BATTERY_STATES: [&str; 7] = [
    "unknown",
    "charging",
    "discharging",
    "empty",
    "full",
    "waiting to charge",
    "waiting to discharge",
];
const PLAYER_ACTIONS: [(&str, &str); 6] = [
    ("play", "Play"),
    ("pause", "Pause"),
    ("play_pause", "PlayPause"),
    ("stop", "Stop"),
    ("next", "Next"),
    ("previous", "Previous"),
];

fn backlight_listed(backlight: &Backlight) -> Value {
    let kind = match backlight.subsystem {
        "leds" => "keyboard",
        _ => "display",
    };
    let level = hundredths(backlight.level as f32 / backlight.max as f32);
    json!({"backlight": backlight.name, "kind": kind, "level": level})
}

pub(super) fn backlights() -> Value {
    let listed: Vec<Value> = backlight::all().iter().map(backlight_listed).collect();
    json!({"backlights": listed})
}

pub(super) fn set_backlight(arguments: &Value) -> Result<Value, String> {
    let name = text(arguments, "backlight")?;
    let level = level(arguments)?;
    let backlight = backlight::all()
        .into_iter()
        .find(|backlight| backlight.name == name)
        .ok_or_else(|| format!("there is no backlight named {name}"))?;
    let wanted = (level * f64::from(backlight.max)).round() as u32;
    told(backlight::store(
        backlight.subsystem,
        &backlight.name,
        wanted,
    ))?;
    Ok(backlights())
}

fn audio_listed(device: &Output) -> Value {
    json!({
        "device": device.name,
        "label": device.label,
        "volume": hundredths(device.level),
        "muted": device.muted,
        "default": device.current,
    })
}

pub(super) fn audio() -> Value {
    let outputs: Vec<Value> = sound::outputs().iter().map(audio_listed).collect();
    let inputs: Vec<Value> = sound::inputs().iter().map(audio_listed).collect();
    json!({"outputs": outputs, "inputs": inputs})
}

pub(super) fn set_audio(arguments: &Value) -> Result<Value, String> {
    let name = text(arguments, "device")?;
    let kind = match () {
        () if sound::outputs().iter().any(|output| output.name == name) => sound::SINK,
        () if sound::inputs().iter().any(|input| input.name == name) => sound::SOURCE,
        () => return Err(format!("there is no sound device named {name}")),
    };
    let volume = match arguments["volume"].is_null() {
        true => None,
        false => Some(number(arguments, "volume")?)
            .filter(|volume| (0.0..=1.0).contains(volume))
            .ok_or("volume must be from 0 to 1")
            .map(Some)?,
    };
    let muted = match arguments["muted"].is_null() {
        true => None,
        false => Some(switch(arguments, "muted")?),
    };
    let refused = "the sound server did not take the change";
    if let Some(volume) = volume {
        sound::set_volume(kind, name, volume as f32).ok_or(refused)?;
    }
    if let Some(muted) = muted {
        let muted = if muted { "1" } else { "0" };
        pactl(&[&format!("set-{kind}-mute"), name, muted]).ok_or(refused)?;
    }
    if arguments["default"] == true {
        pactl(&[&format!("set-default-{kind}"), name]).ok_or(refused)?;
    }
    Ok(audio())
}

pub(super) fn players() -> Result<Value, String> {
    let listed: Vec<Value> = told(mpris::listed())?
        .into_iter()
        .map(|(status, playing)| {
            json!({
                "player": playing.player,
                "status": status,
                "title": playing.title,
                "artist": playing.subtitle,
                "position": playing.position.as_secs(),
                "length": playing.length.as_secs(),
            })
        })
        .collect();
    Ok(json!({"players": listed}))
}

pub(super) fn control_player(arguments: &Value) -> Result<Value, String> {
    let player = text(arguments, "player")?;
    if !player.starts_with(PLAYERS) {
        return Err(format!("{player} is not a media player"));
    }
    let action = text(arguments, "action")?;
    let sent = match action {
        "seek" => {
            let microseconds = (number(arguments, "seconds")? * 1_000_000.0).round() as i64;
            session().and_then(|bus| {
                bus.call_method(
                    Some(player),
                    PLAYER_PATH,
                    Some(PLAYER),
                    "Seek",
                    &(microseconds,),
                )
            })
        }
        _ => {
            let (_, method) = PLAYER_ACTIONS
                .iter()
                .find(|(name, _)| *name == action)
                .ok_or_else(|| format!("there is no action named {action}"))?;
            session().and_then(|bus| {
                bus.call_method(Some(player), PLAYER_PATH, Some(PLAYER), *method, &())
            })
        }
    };
    told(sent)?;
    players()
}

pub(super) fn power() -> Result<Value, String> {
    let bus = told(system())?;
    let supply = told(power::read_supply(&bus))?;
    let profiles = power::read_profiles(&bus).ok();
    let battery = supply.battery.map(|battery| {
        json!({
            "percentage": battery.percentage,
            "state": BATTERY_STATES.get(battery.state as usize).unwrap_or(&"unknown"),
            "seconds_to_empty": battery.seconds_to_empty,
            "seconds_to_full": battery.seconds_to_full,
        })
    });
    Ok(json!({
        "on_battery": supply.on_battery,
        "battery": battery,
        "profile": profiles.as_ref().map(|profiles| &profiles.active),
        "profiles": profiles.map(|profiles| profiles.offered).unwrap_or_default(),
    }))
}

pub(super) fn set_profile(profile: &str) -> Result<Value, String> {
    let bus = told(system())?;
    let offered = told(power::read_profiles(&bus))?.offered;
    if !offered.iter().any(|offer| offer == profile) {
        return Err(format!("{profile} is not one of {}", offered.join(", ")));
    }
    told(power::set_profile(&bus, profile.to_owned()))?;
    power()
}

pub(super) fn networks() -> Result<Value, String> {
    let nm = told(system().and_then(|bus| nm::now(&bus)))?;
    let current = nm
        .current
        .filter(|current| current.link == Link::Connected)
        .map(|current| current.network.name);
    let networks: Vec<Value> = nm
        .networks
        .iter()
        .map(|network| {
            json!({
                "network": network.name,
                "bars": network.bars,
                "locked": network.locked(),
                "known": network.profile.is_some(),
            })
        })
        .collect();
    let vpns: Vec<Value> = nm
        .vpns
        .iter()
        .map(|vpn| json!({"vpn": vpn.name, "connected": vpn.link == Link::Connected}))
        .collect();
    Ok(json!({"wifi_on": nm.wifi_enabled, "current": current, "networks": networks, "vpns": vpns}))
}

pub(super) fn connect_wifi(name: &str) -> Result<Value, String> {
    let bus = told(system())?;
    let nm = told(nm::now(&bus))?;
    let network = nm
        .networks
        .iter()
        .find(|network| network.name == name)
        .ok_or_else(|| format!("there is no Wi-Fi network named {name} in range"))?;
    let profile = network.profile.as_ref().ok_or_else(|| {
        format!("{name} has not been joined before; the person joins it from the menu bar")
    })?;
    told(nm::activate(&bus, profile))?;
    Ok(json!({"joining": name}))
}

pub(super) fn set_vpn(arguments: &Value) -> Result<Value, String> {
    let name = text(arguments, "vpn")?;
    let connected = switch(arguments, "connected")?;
    let bus = told(system())?;
    let nm = told(nm::now(&bus))?;
    let vpn = nm
        .vpns
        .iter()
        .find(|vpn| vpn.name == name)
        .ok_or_else(|| format!("there is no VPN named {name}"))?;
    if vpn.of_another_app {
        return Err(format!(
            "{name} belongs to another app, which turns it on and off"
        ));
    }
    match (connected, &vpn.active) {
        (true, None) => told(nm::activate(&bus, &vpn.profile).map(drop))?,
        (false, Some(active)) => told(nm::deactivate(&bus, active))?,
        _ => {}
    }
    networks()
}

pub(super) fn bluetooth() -> Result<Value, String> {
    let bluetooth = told(system().and_then(|bus| bluez::read(&bus)))?;
    let devices: Vec<Value> = bluetooth
        .devices
        .iter()
        .filter(|device| device.paired)
        .map(|device| {
            json!({
                "device": device.path.as_str(),
                "name": device.name,
                "kind": device.icon,
                "connected": device.connected,
                "battery": device.battery,
            })
        })
        .collect();
    Ok(json!({"on": bluetooth.powered, "devices": devices}))
}

pub(super) fn set_bluetooth(arguments: &Value) -> Result<Value, String> {
    let device = text(arguments, "device")?;
    let connected = switch(arguments, "connected")?;
    let bus = told(system())?;
    let paired = told(bluez::read(&bus))?
        .devices
        .iter()
        .any(|known| known.paired && known.path.as_str() == device);
    if !paired {
        return Err(format!("there is no paired Bluetooth device {device}"));
    }
    told(bluez::connect(&bus, device, connected))?;
    bluetooth()
}

fn removable(bus: &Connection) -> Result<Vec<Disk>, String> {
    let mut disks = told(disks::disks(bus))?;
    disks.retain(|disk| !disk.system);
    Ok(disks)
}

pub(super) fn disks() -> Result<Value, String> {
    let listed: Vec<Value> = removable(&told(system())?)?
        .iter()
        .map(|disk| {
            json!({
                "disk": disk.device,
                "label": disk.label,
                "filesystem": disk.filesystem,
                "size": disk.size,
                "mount_points": disk.mount_points.iter().map(|at| at.to_string_lossy()).collect::<Vec<_>>(),
                "ejectable": disk.ejectable,
            })
        })
        .collect();
    Ok(json!({"disks": listed}))
}

pub(super) fn change_disk(tool: &str, device: &str) -> Result<Value, String> {
    let bus = told(system())?;
    let disk = removable(&bus)?
        .into_iter()
        .find(|disk| disk.device == device)
        .ok_or_else(|| format!("there is no removable disk {device}"))?;
    match tool {
        "mount_disk" => {
            told(disks::mount(&bus, &disk.id)).map(|folder| json!({"mounted_at": folder}))
        }
        "unmount_disk" => told(disks::unmount(&bus, &disk.id, false)).and_then(|()| disks()),
        _ if !disk.ejectable => Err(format!("{device} cannot be ejected")),
        _ => told(disks::eject(&bus, &disk.id, false)).and_then(|()| disks()),
    }
}

pub(super) fn printers() -> Result<Value, String> {
    let output = Command::new("lpstat")
        .args(["-p", "-d"])
        .env("LC_ALL", "C")
        .output()
        .map_err(|_| "CUPS is not installed".to_owned())?;
    Ok(json!({"printers": listed_printers(&String::from_utf8_lossy(&output.stdout))}))
}

fn listed_printers(listed: &str) -> Vec<Value> {
    let default = listed
        .lines()
        .find_map(|line| line.strip_prefix("system default destination: "));
    listed
        .lines()
        .filter_map(|line| line.strip_prefix("printer "))
        .filter_map(|line| {
            let (printer, rest) = line.split_once(' ')?;
            let state = match () {
                () if rest.starts_with("disabled") => "disabled",
                () if rest.starts_with("now printing") => "printing",
                () => "idle",
            };
            Some(json!({"printer": printer, "state": state, "default": Some(printer) == default}))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_printer_lpstat_lists_has_its_state_and_the_system_default_is_marked() {
        let listed = "printer Laser is idle.  enabled since Mon\nprinter Photo now printing Photo-3.  enabled since Mon\nprinter Old disabled since Sun -\n\treason unknown\nsystem default destination: Photo\n";
        let shown: Vec<Value> = listed_printers(listed);
        assert_eq!(
            shown,
            [
                json!({"printer": "Laser", "state": "idle", "default": false}),
                json!({"printer": "Photo", "state": "printing", "default": true}),
                json!({"printer": "Old", "state": "disabled", "default": false}),
            ]
        );
    }
}
