use std::collections::HashMap;
use std::path::PathBuf;

use futures_channel::mpsc::UnboundedSender;
use zbus::blocking::Connection;
use zbus::export::serde::Serialize;
use zbus::zvariant::{DynamicType, OwnedValue, Value};

use crate::bus::{Feed, Properties, follow_on, get, properties, session};

const NAME: &str = "rs.sergioribera.ferricast.Service";
const RECEIVER: &str = "rs.sergioribera.ferricast.Receiver1";
const RECEIVER_PATH: &str = "/rs/sergioribera/ferricast/Receiver";
const MANAGER: &str = "rs.sergioribera.ferricast.Manager1";
const MANAGER_PATH: &str = "/rs/sergioribera/ferricast";

const USER_OPTIONS: &str = "rs.sergioribera.ferricast/service.toml";
const SYSTEM_OPTIONS: [&str; 2] = [
    "/etc/ferricast/service.toml",
    "/etc/ferricast/settings.toml",
];

pub struct Protocol {
    pub id: &'static str,
    pub name: &'static str,
    pub property: &'static str,
}

pub const PROTOCOLS: [Protocol; 3] = [
    Protocol {
        id: "airplay",
        name: "AirPlay",
        property: "AirPlay",
    },
    Protocol {
        id: "chromecast",
        name: "Google Cast",
        property: "Chromecast",
    },
    Protocol {
        id: "miracast",
        name: "Miracast",
        property: "Miracast",
    },
];

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub sending: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub id: String,
    pub name: String,
    pub primary: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sender {
    pub id: String,
    pub name: String,
    pub protocol: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mirroring {
    pub devices: Vec<Device>,
    pub monitors: Vec<Monitor>,
    pub monitor: String,
    pub sends_sound: bool,
    pub receives: bool,
    pub name: String,
    pub shown_name: String,
    pub accepts: Vec<&'static str>,
    pub offers: Vec<&'static str>,
    pub asks_first: bool,
    pub needs_code: bool,
    pub waiting: Vec<Sender>,
    pub sessions: Vec<Sender>,
}

impl Mirroring {
    fn source(&self) -> (&'static str, HashMap<&'static str, Value<'_>>) {
        let mut source = HashMap::from([("audio", self.sends_sound.into())]);
        let monitor = self
            .monitors
            .iter()
            .find(|monitor| monitor.id == self.monitor)
            .or_else(|| self.monitors.iter().find(|monitor| monitor.primary))
            .or(self.monitors.first());
        match monitor {
            Some(monitor) => {
                source.insert("id", monitor.id.as_str().into());
                ("monitor", source)
            }
            None => ("", source),
        }
    }
}

fn protocol_name(id: &str) -> String {
    PROTOCOLS
        .iter()
        .find(|protocol| protocol.id == id)
        .map_or(id, |protocol| protocol.name)
        .to_owned()
}

type DeviceOnBus = (
    String,
    String,
    String,
    String,
    Vec<String>,
    HashMap<String, OwnedValue>,
);
type MonitorOnBus = (
    String,
    String,
    String,
    String,
    i32,
    i32,
    u32,
    u32,
    f64,
    u32,
    bool,
    HashMap<String, OwnedValue>,
);

pub fn receives_from_login() -> bool {
    let folder = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")));
    let files = folder
        .map(|folder| folder.join(USER_OPTIONS))
        .into_iter()
        .chain(SYSTEM_OPTIONS.map(PathBuf::from));
    let options: Vec<String> = files
        .filter_map(|file| std::fs::read_to_string(file).ok())
        .collect();
    receives(&options)
}

fn receives(options: &[String]) -> bool {
    options
        .iter()
        .find_map(|text| {
            let options: toml::Table = text.parse().ok()?;
            options.get("general")?.get("start_receiver")?.as_bool()
        })
        .unwrap_or(!options.is_empty())
}

pub fn watch(sender: UnboundedSender<Feed<Mirroring>>) {
    let mut last = Mirroring::default();
    follow_on(
        session(),
        NAME,
        move |bus, messages| {
            let only_windows = !messages.is_empty()
                && messages.iter().all(|message| {
                    message
                        .header()
                        .member()
                        .is_some_and(|member| member == "WindowsChanged")
                });
            if !only_windows {
                last = read(bus)?;
            }
            Ok(last.clone())
        },
        sender,
    );
}

fn read(bus: &Connection) -> zbus::Result<Mirroring> {
    let settings = properties(bus, NAME, RECEIVER_PATH, RECEIVER)?;
    let found: Vec<DeviceOnBus> = manage(bus, "ListDevices", &())?.body().deserialize()?;
    let sending: Vec<(String, String)> = manage(bus, "ListActiveStreams", &())?
        .body()
        .deserialize()?;
    let monitors: Vec<MonitorOnBus> = manage(bus, "ListMonitors", &())
        .and_then(|reply| reply.body().deserialize())
        .unwrap_or_default();
    Ok(Mirroring {
        devices: devices(found, sending),
        monitors: monitors
            .into_iter()
            .map(|(id, name, _, model, .., primary, _)| Monitor {
                name: [model, name, id.clone()]
                    .into_iter()
                    .find(|name| !name.is_empty())
                    .unwrap_or_default(),
                id,
                primary,
            })
            .collect(),
        monitor: get(&settings, "CaptureMonitor").unwrap_or_default(),
        sends_sound: on(&settings, "CaptureAudio"),
        receives: on(&settings, "Advertising"),
        name: get(&settings, "DisplayName").unwrap_or_default(),
        shown_name: get(&settings, "AdvertisedName").unwrap_or_default(),
        accepts: chosen(|protocol| on(&settings, protocol.property)),
        offers: {
            let offered: Vec<String> = get(&settings, "Protocols").unwrap_or_default();
            chosen(|protocol| offered.iter().any(|id| id == protocol.id))
        },
        asks_first: on(&settings, "ConfirmIncoming"),
        needs_code: on(&settings, "AirPlayPin"),
        waiting: get::<Vec<(String, String, String, String, u32)>>(&settings, "Pending")
            .unwrap_or_default()
            .into_iter()
            .map(|(id, name, protocol, ..)| sender(id, name, &protocol))
            .collect(),
        sessions: get::<Vec<(String, String, String, String)>>(&settings, "Sessions")
            .unwrap_or_default()
            .into_iter()
            .map(|(id, name, protocol, _)| sender(id, name, &protocol))
            .collect(),
    })
}

fn on(settings: &Properties, property: &str) -> bool {
    get(settings, property).unwrap_or_default()
}

fn chosen(wanted: impl Fn(&Protocol) -> bool) -> Vec<&'static str> {
    PROTOCOLS
        .iter()
        .filter(|protocol| wanted(protocol))
        .map(|protocol| protocol.id)
        .collect()
}

fn sender(id: String, name: String, protocol: &str) -> Sender {
    Sender {
        id,
        name,
        protocol: protocol_name(protocol),
    }
}

fn devices(found: Vec<DeviceOnBus>, sending: Vec<(String, String)>) -> Vec<Device> {
    let mut devices: Vec<Device> = found
        .into_iter()
        .map(|(id, name, protocol, ..)| Device {
            sending: sending.iter().any(|(active, _)| *active == id),
            protocol: protocol_name(&protocol),
            id,
            name,
        })
        .collect();
    for (id, name) in sending {
        if devices.iter().all(|device| device.id != id) {
            devices.push(Device {
                id,
                name,
                protocol: String::new(),
                sending: true,
            });
        }
    }
    devices.sort_by_cached_key(|device| (device.name.to_lowercase(), device.protocol.clone()));
    devices
}

fn manage<B: Serialize + DynamicType>(
    bus: &Connection,
    method: &str,
    body: &B,
) -> zbus::Result<zbus::Message> {
    bus.call_method(Some(NAME), MANAGER_PATH, Some(MANAGER), method, body)
}

pub fn send(bus: &Connection, device: &str, mirroring: &Mirroring) -> zbus::Result<()> {
    manage(bus, "StartStream", &(device, mirroring.source())).map(drop)
}

pub fn stop(bus: &Connection, device: &str) -> zbus::Result<()> {
    manage(bus, "StopStream", &(device,)).map(drop)
}

pub fn answer(bus: &Connection, sender: &str, accepted: bool) -> zbus::Result<()> {
    receive(bus, if accepted { "Accept" } else { "Reject" }, sender)
}

pub fn end(bus: &Connection, session: &str) -> zbus::Result<()> {
    receive(bus, "StopSession", session)
}

fn receive(bus: &Connection, method: &str, id: &str) -> zbus::Result<()> {
    bus.call_method(Some(NAME), RECEIVER_PATH, Some(RECEIVER), method, &(id,))
        .map(drop)
}

pub fn set(bus: &Connection, property: &str, value: impl Into<Value<'static>>) -> zbus::Result<()> {
    crate::bus::set(bus, NAME, RECEIVER_PATH, RECEIVER, property, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(id: &str, name: &str) -> DeviceOnBus {
        let text = |text: &str| text.to_owned();
        (
            text(id),
            text(name),
            text("airplay"),
            String::new(),
            Vec::new(),
            HashMap::new(),
        )
    }

    #[test]
    fn a_device_in_use_stays_listed_after_the_search_forgets_it() {
        let listed = devices(
            vec![found("1", "Room"), found("2", "Attic")],
            vec![("2".into(), "Attic".into()), ("3".into(), "Hall".into())],
        );
        let shown: Vec<(&str, bool)> = listed
            .iter()
            .map(|device| (device.name.as_str(), device.sending))
            .collect();
        assert_eq!(shown, [("Attic", true), ("Hall", true), ("Room", false)]);
    }

    #[test]
    fn the_main_display_is_sent_when_the_chosen_one_is_gone() {
        let monitor = |id: &str, primary| Monitor {
            id: id.to_owned(),
            name: String::new(),
            primary,
        };
        let mirroring = Mirroring {
            monitors: vec![monitor("a", false), monitor("b", true)],
            monitor: "gone".into(),
            ..Mirroring::default()
        };
        let (kind, source) = mirroring.source();
        assert_eq!((kind, &source["id"]), ("monitor", &Value::from("b")));
    }

    #[test]
    fn the_first_file_that_says_whether_to_receive_decides_and_files_that_do_not_say_mean_on() {
        let on = "[general]\nstart_receiver = true\n";
        let off = "[general]\nstart_receiver = false\n";
        let silent = "[receiver]\ndisplay_name = \"Desk\"\n";
        let decided = |files: &[&str]| {
            receives(
                &files
                    .iter()
                    .map(|text| text.to_string())
                    .collect::<Vec<_>>(),
            )
        };
        assert!(decided(&[on, off]));
        assert!(!decided(&[off, on]));
        assert!(decided(&[silent, "not toml", on]));
        assert!(decided(&[silent]));
        assert!(!decided(&[]));
    }
}
