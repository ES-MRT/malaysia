use std::collections::BTreeSet;
use std::fs::{File, read_dir, read_link, read_to_string};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};
use std::thread::sleep;
use std::time::Duration;

use config::{offers, runtime_path};
use ctappearance::replace_file;

use crate::backlight::{Backlight, built_in};

pub const SUBSYSTEM: &str = "ddc";

const CONNECTORS: &str = "/sys/class/drm";
const BUSES: &str = "/sys/class/i2c-dev";
const NVIDIA_BUS: &str = "NVIDIA i2c adapter";
const I2C_SLAVE: libc::c_ulong = 0x0703;
const EDID_ADDRESS: libc::c_ulong = 0x50;
const EDID_LENGTH: usize = 128;
const MONITOR_ADDRESS: libc::c_ulong = 0x37;

const HOST: u8 = 0x51;
const MONITOR: u8 = 0x6E;
const REPLY_CHECK: u8 = 0x50;
const LENGTH_MARK: u8 = 0x80;
const GET: u8 = 0x01;
const GET_REPLY: u8 = 0x02;
const SET: u8 = 0x03;
const BRIGHTNESS: u8 = 0x10;
const REPLY_LENGTH: usize = 11;

const REPLY_WAIT: Duration = Duration::from_millis(40);
const COMMAND_WAIT: Duration = Duration::from_millis(50);
const WRITES_APART: Duration = Duration::from_millis(500);
const ATTEMPTS: usize = 4;
const LOOKS: [u64; 4] = [0, 1, 2, 3];

struct Light {
    bus: String,
    max: u32,
    level: u32,
}

fn state_path(connector: &str) -> Option<PathBuf> {
    Some(runtime_path("brightness")?.join(connector))
}

impl Light {
    fn of(connector: &str) -> Option<Light> {
        Light::parse(&read_to_string(state_path(connector)?).ok()?)
    }

    fn parse(text: &str) -> Option<Light> {
        let mut parts = text.split_whitespace();
        Some(Light {
            bus: parts.next()?.to_owned(),
            max: parts.next()?.parse().ok().filter(|max| *max > 0)?,
            level: parts.next()?.parse().ok()?,
        })
    }

    fn keep(&self, connector: &str) -> io::Result<()> {
        let path = state_path(connector).ok_or(io::ErrorKind::NotFound)?;
        let text = format!("{} {} {}", self.bus, self.max, self.level);
        replace_file(&path, text.as_bytes(), 0o600)
    }
}

pub fn backlight(connector: &str) -> Option<Backlight> {
    let light = Light::of(connector)?;
    Some(Backlight {
        subsystem: SUBSYSTEM,
        name: connector.to_owned(),
        max: light.max,
        level: light.level.min(light.max),
    })
}

pub fn all() -> impl Iterator<Item = Backlight> {
    offers()
        .into_keys()
        .filter_map(|connector| backlight(&connector))
}

pub fn store(connector: &str, level: u32) -> io::Result<()> {
    static CHANGED: OnceLock<Sender<String>> = OnceLock::new();
    let light = Light::of(connector).ok_or(io::ErrorKind::NotFound)?;
    Light {
        level: level.min(light.max),
        ..light
    }
    .keep(connector)?;
    let changed = CHANGED.get_or_init(|| {
        let (sender, changed) = channel::<String>();
        std::thread::spawn(move || {
            while let Ok(first) = changed.recv() {
                let connectors: BTreeSet<String> =
                    std::iter::once(first).chain(changed.try_iter()).collect();
                for connector in connectors {
                    if let Err(error) = send_level(&connector) {
                        eprintln!("{connector} did not take its brightness: {error}");
                    }
                }
                sleep(WRITES_APART);
            }
        });
        sender
    });
    changed.send(connector.to_owned()).map_err(io::Error::other)
}

fn send_level(connector: &str) -> io::Result<()> {
    let light = Light::of(connector).ok_or(io::ErrorKind::NotFound)?;
    let level = u16::try_from(light.level).map_err(io::Error::other)?;
    let mut monitor = open(&light.bus, MONITOR_ADDRESS)?;
    set_level(&mut monitor, level)
}

pub fn finder() -> impl FnMut() + Send {
    let mut known = BTreeSet::new();
    move || {
        let plugged: BTreeSet<(String, String)> = offers()
            .into_iter()
            .filter(|(connector, _)| !built_in(connector))
            .map(|(connector, offer)| (connector, offer.identity))
            .collect();
        for (connector, _) in known.difference(&plugged) {
            forget(connector);
        }
        for (connector, _) in plugged.difference(&known) {
            match find(connector) {
                Some(light) => {
                    if let Err(error) = light.keep(connector) {
                        eprintln!("the brightness of {connector} was not kept: {error}");
                    }
                }
                None => forget(connector),
            }
        }
        known = plugged;
    }
}

fn forget(connector: &str) {
    if let Some(path) = state_path(connector) {
        let _ = std::fs::remove_file(path);
    }
}

fn find(connector: &str) -> Option<Light> {
    let buses = buses(connector);
    if buses.is_empty() {
        return None;
    }
    LOOKS.into_iter().find_map(|seconds| {
        sleep(Duration::from_secs(seconds));
        buses.iter().find_map(|bus| {
            let mut monitor = open(bus, MONITOR_ADDRESS).ok()?;
            let (max, level) = level(&mut monitor)?;
            Some(Light {
                bus: bus.clone(),
                max: u32::from(max),
                level: u32::from(level),
            })
        })
    })
}

fn names_in(folder: PathBuf) -> impl Iterator<Item = String> {
    read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
}

fn is_of(card: &str, connector: &str) -> bool {
    card.strip_prefix("card")
        .and_then(|card| card.split_once('-'))
        .is_some_and(|(_, known)| known == connector)
}

fn buses(connector: &str) -> Vec<String> {
    let Some(card) = names_in(CONNECTORS.into()).find(|card| is_of(card, connector)) else {
        return Vec::new();
    };
    let card = PathBuf::from(CONNECTORS).join(card);
    let auxiliary = names_in(card.clone())
        .filter(|name| name.starts_with("drm_dp_aux"))
        .flat_map(|name| names_in(card.join(name)));
    let linked = read_link(card.join("ddc"))
        .ok()
        .and_then(|bus| Some(bus.file_name()?.to_string_lossy().into_owned()));
    let found: Vec<String> = names_in(card.clone())
        .chain(auxiliary)
        .chain(linked)
        .filter(|name| name.starts_with("i2c-"))
        .collect();
    if !found.is_empty() {
        return found;
    }
    let Ok(edid) = std::fs::read(card.join("edid")) else {
        return Vec::new();
    };
    names_in(BUSES.into())
        .filter(|bus| {
            let name = PathBuf::from(BUSES).join(bus).join("name");
            read_to_string(name).is_ok_and(|name| name.starts_with(NVIDIA_BUS))
        })
        .filter(|bus| {
            edid.len() >= EDID_LENGTH && read_edid(bus).is_ok_and(|read| edid.starts_with(&read))
        })
        .collect()
}

fn read_edid(bus: &str) -> io::Result<[u8; EDID_LENGTH]> {
    let mut monitor = open(bus, EDID_ADDRESS)?;
    let mut edid = [0; EDID_LENGTH];
    monitor.write_all(&[0])?;
    monitor.read_exact(&mut edid)?;
    Ok(edid)
}

fn open(bus: &str, address: libc::c_ulong) -> io::Result<File> {
    let file = File::options()
        .read(true)
        .write(true)
        .open(PathBuf::from("/dev").join(bus))?;
    file.lock()?;
    match unsafe { libc::ioctl(file.as_raw_fd(), I2C_SLAVE as _, address) } {
        0 => Ok(file),
        _ => Err(io::Error::last_os_error()),
    }
}

fn check(first: u8, bytes: &[u8]) -> u8 {
    bytes.iter().fold(first, |check, byte| check ^ byte)
}

fn packet(command: &[u8]) -> Vec<u8> {
    let mut packet = vec![HOST, LENGTH_MARK | command.len() as u8];
    packet.extend(command);
    packet.push(check(MONITOR, &packet));
    packet
}

fn level_in(reply: &[u8; REPLY_LENGTH]) -> Option<(u16, u16)> {
    let [body @ .., sum] = reply;
    let [
        MONITOR,
        length,
        GET_REPLY,
        0,
        BRIGHTNESS,
        _,
        max @ ..,
        high,
        low,
    ] = body
    else {
        return None;
    };
    let max = u16::from_be_bytes(*max);
    let valid = *length == LENGTH_MARK | 8 && check(REPLY_CHECK, body) == *sum && max > 0;
    valid.then_some((max, u16::from_be_bytes([*high, *low])))
}

fn level(monitor: &mut File) -> Option<(u16, u16)> {
    (0..ATTEMPTS).find_map(|_| {
        let asked = monitor.write_all(&packet(&[GET, BRIGHTNESS]));
        sleep(REPLY_WAIT);
        let mut reply = [0; REPLY_LENGTH];
        let level = asked
            .and_then(|()| monitor.read_exact(&mut reply))
            .ok()
            .and_then(|()| level_in(&reply));
        sleep(COMMAND_WAIT);
        level
    })
}

fn set_level(monitor: &mut File, level: u16) -> io::Result<()> {
    let [high, low] = level.to_be_bytes();
    let packet = packet(&[SET, BRIGHTNESS, high, low]);
    let mut sent = Ok(());
    for _ in 0..ATTEMPTS {
        sent = monitor.write_all(&packet);
        sleep(COMMAND_WAIT);
        if sent.is_ok() {
            break;
        }
    }
    sent
}

#[cfg(test)]
mod tests {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;

    use super::*;

    fn reply(max: u16, level: u16) -> Vec<u8> {
        let ([a, b], [c, d]) = (max.to_be_bytes(), level.to_be_bytes());
        let mut reply = vec![MONITOR, 0x88, GET_REPLY, 0, BRIGHTNESS, 0, a, b, c, d];
        reply.push(check(REPLY_CHECK, &reply));
        reply
    }

    #[test]
    fn the_packets_are_the_ones_ddc_ci_asks_for() {
        assert_eq!(packet(&[GET, BRIGHTNESS]), [0x51, 0x82, 0x01, 0x10, 0xAC]);
        assert_eq!(
            packet(&[SET, BRIGHTNESS, 0, 50]),
            [0x51, 0x84, 0x03, 0x10, 0x00, 0x32, 0x9A]
        );
    }

    #[test]
    fn a_monitor_that_first_answers_nonsense_is_asked_again_and_then_takes_a_level() {
        let (ours, mut monitor) = UnixStream::pair().unwrap();
        let mut ours = File::from(OwnedFd::from(ours));
        let answers = std::thread::spawn(move || {
            let mut asked = [0; 5];
            for answer in [vec![0; REPLY_LENGTH], reply(100, 70)] {
                monitor.read_exact(&mut asked).unwrap();
                monitor.write_all(&answer).unwrap();
            }
            let mut set = [0; 7];
            monitor.read_exact(&mut set).unwrap();
            u16::from_be_bytes([set[4], set[5]])
        });
        assert_eq!(level(&mut ours), Some((100, 70)));
        set_level(&mut ours, 300).unwrap();
        assert_eq!(answers.join().unwrap(), 300);
    }

    #[test]
    fn a_reply_with_a_wrong_sum_an_unknown_control_or_no_range_is_refused() {
        let read = |reply: Vec<u8>| level_in(&reply.try_into().unwrap());
        assert_eq!(read(reply(100, 70)), Some((100, 70)));
        assert_eq!(read(reply(0, 0)), None);
        for index in 0..REPLY_LENGTH {
            let mut wrong = reply(100, 70);
            wrong[index] ^= 1;
            assert_eq!(read(wrong), None, "byte {index}");
        }
    }

    #[test]
    fn a_kept_brightness_is_read_back_and_a_broken_one_is_none() {
        let light = Light::parse("i2c-7 100 70").unwrap();
        assert_eq!(
            (light.bus.as_str(), light.max, light.level),
            ("i2c-7", 100, 70)
        );
        assert!(Light::parse("i2c-7 0 0").is_none());
        assert!(Light::parse("i2c-7 100").is_none());
    }

    #[test]
    fn a_connector_is_found_by_its_whole_name() {
        assert!(is_of("card1-DP-1", "DP-1"));
        assert!(!is_of("card1-eDP-1", "DP-1"));
        assert!(!is_of("card1-DP-10", "DP-1"));
    }
}
