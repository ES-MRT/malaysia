use std::path::Path;
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};

use config::offers;

use crate::bus::system;
use crate::ddc;

const BACKLIGHT: &str = "/sys/class/backlight";
const LEDS: &str = "/sys/class/leds";
const KEYBOARD_LED: &str = "kbd_backlight";
const BUILT_IN_PANELS: [&str; 3] = ["eDP-", "LVDS-", "DSI-"];

#[derive(Clone, PartialEq)]
pub struct Backlight {
    pub subsystem: &'static str,
    pub name: String,
    pub max: u32,
    pub level: u32,
}

pub fn display() -> Option<Backlight> {
    offers()
        .into_iter()
        .find(|(_, offer)| offer.main)
        .and_then(|(connector, _)| of_connector(&connector))
        .or_else(|| devices(BACKLIGHT, "backlight", "").next())
}

pub fn keyboard() -> Option<Backlight> {
    devices(LEDS, "leds", KEYBOARD_LED).next()
}

pub fn all() -> Vec<Backlight> {
    devices(BACKLIGHT, "backlight", "")
        .chain(ddc::all())
        .chain(devices(LEDS, "leds", KEYBOARD_LED))
        .collect()
}

pub fn of_connector(connector: &str) -> Option<Backlight> {
    let own = devices(BACKLIGHT, "backlight", "").find(|backlight| {
        let parent = Path::new(BACKLIGHT).join(&backlight.name).join("device");
        let parent = std::fs::canonicalize(parent).unwrap_or_default();
        let parent = parent.file_name().unwrap_or_default().to_string_lossy();
        lights(&parent, connector)
    });
    own.or_else(|| ddc::backlight(connector))
}

fn lights(parent: &str, connector: &str) -> bool {
    match parent
        .strip_prefix("card")
        .and_then(|card| card.split_once('-'))
    {
        Some((_, lit)) => lit == connector,
        None => built_in(connector),
    }
}

pub fn built_in(connector: &str) -> bool {
    BUILT_IN_PANELS
        .iter()
        .any(|panel| connector.starts_with(panel))
}

fn devices(class: &str, subsystem: &'static str, named: &str) -> impl Iterator<Item = Backlight> {
    let named = named.to_owned();
    std::fs::read_dir(class)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(move |path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().contains(&named))
        })
        .filter_map(move |device| {
            let read = |file: &str| -> Option<u32> {
                std::fs::read_to_string(device.join(file))
                    .ok()?
                    .trim()
                    .parse()
                    .ok()
            };
            Some(Backlight {
                subsystem,
                name: device.file_name()?.to_string_lossy().into_owned(),
                max: read("max_brightness").filter(|max| *max > 0)?,
                level: read("brightness")?,
            })
        })
}

pub fn store(subsystem: &str, name: &str, level: u32) -> zbus::Result<()> {
    if subsystem == ddc::SUBSYSTEM {
        return ddc::store(name, level).map_err(|error| zbus::Error::Failure(error.to_string()));
    }
    system()?
        .call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1/session/auto",
            Some("org.freedesktop.login1.Session"),
            "SetBrightness",
            &(subsystem, name, level),
        )
        .map(drop)
}

pub fn set(subsystem: &'static str, name: String, level: u32) {
    type Wanted = (&'static str, String, u32);
    static LEVELS: OnceLock<Sender<Wanted>> = OnceLock::new();
    let levels = LEVELS.get_or_init(|| {
        let (levels, wanted) = channel::<Wanted>();
        std::thread::spawn(move || {
            while let Ok(first) = wanted.recv() {
                let mut latest = vec![first];
                while let Ok(newer) = wanted.try_recv() {
                    latest.retain(|(subsystem, name, _)| (*subsystem, name) != (newer.0, &newer.1));
                    latest.push(newer);
                }
                for (subsystem, name, level) in latest {
                    if let Err(error) = store(subsystem, &name, level) {
                        eprintln!("the brightness was not changed: {error}");
                    }
                }
            }
        });
        levels
    });
    let _ = levels.send((subsystem, name, level));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backlight_lights_the_connector_it_hangs_from_or_else_the_built_in_panel() {
        assert!(lights("card1-eDP-1", "eDP-1"));
        assert!(!lights("card1-eDP-1", "eDP-2"));
        assert!(!lights("card1-eDP-1", "HDMI-A-1"));
        assert!(lights("0000:00:02.0", "eDP-1"));
        assert!(!lights("0000:00:02.0", "DP-1"));
    }
}
