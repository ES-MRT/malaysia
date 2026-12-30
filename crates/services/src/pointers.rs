use std::collections::HashMap;
use std::time::Duration;

use config::FoundMouse;
use freya_core::prelude::State;
use gamepads::devices::controllers;
use zbus::blocking::Connection;

use crate::poll::{readiness, use_awaited, use_polled};

const DEVICES: &str = "/proc/bus/input/devices";
const PROPERTY_POINTER: u64 = 1;
const PROPERTY_POINTING_STICK: u64 = 1 << 5;
const BUTTON_TOOL_FINGER: usize = 0x145;
const WORD_BITS: usize = 64;
const MOUSE_NAME: &str = "org.malaysia.Mouse";
const MOUSE_PATH: &str = "/org/malaysia/Mouse";
const MOUSE_INTERFACE: &str = "org.malaysia.Mouse1";
const LISTEN: Duration = Duration::from_millis(50);
const KEPT_HEARD: usize = 256;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pointers {
    pub mouse: bool,
    pub trackpad: bool,
}

pub fn pointers() -> Pointers {
    listed(&std::fs::read_to_string(DEVICES).unwrap_or_default())
}

pub fn use_pointers() -> State<Pointers> {
    use_awaited(|| readiness(DEVICES), pointers, pointers)
}

pub fn use_mice() -> State<Vec<FoundMouse>> {
    let mut asked = HashMap::new();
    use_awaited(
        || readiness(DEVICES),
        listed_mice,
        move || asked_mice(&mut asked),
    )
}

fn listed_mice() -> Vec<FoundMouse> {
    config::mice(&std::fs::read_to_string(DEVICES).unwrap_or_default())
}

fn asked_mice(asked: &mut HashMap<String, FoundMouse>) -> Vec<FoundMouse> {
    listed_mice()
        .into_iter()
        .map(|mut mouse| {
            let key = format!("{} {}", mouse.sysfs, mouse.event);
            if let Some(told) = asked.get(&key) {
                return told.clone();
            }
            config::ask_mouse(&mut mouse);
            if mouse.told.is_some() {
                asked.insert(key, mouse.clone());
            }
            mouse
        })
        .collect()
}

pub fn mouse_battery(mouse: &FoundMouse) -> Option<u8> {
    std::fs::read_dir(format!("/sys{}/device/power_supply", mouse.sysfs))
        .ok()?
        .flatten()
        .find_map(|supply| {
            std::fs::read_to_string(supply.path().join("capacity"))
                .ok()?
                .trim()
                .parse()
                .ok()
        })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    pub vendor: u16,
    pub product: u16,
    pub code: u16,
    pub value: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hearing {
    pub heard: Vec<Heard>,
    pub total: usize,
    pub moved: f64,
}

pub fn use_hearing() -> State<Hearing> {
    let (mut bus, mut since, mut start, mut kept) = (None, None, 0.0, Hearing::default());
    use_polled(LISTEN, Hearing::default, move || {
        if bus.is_none() {
            bus = Connection::session().ok();
        }
        let told = bus.as_ref().and_then(|bus| {
            bus.call_method(
                Some(MOUSE_NAME),
                MOUSE_PATH,
                Some(MOUSE_INTERFACE),
                "Heard",
                &(since.unwrap_or(u64::MAX),),
            )
            .ok()?
            .body()
            .deserialize::<(u64, Vec<(u64, u16, u16, u16, i32)>, f64)>()
            .ok()
        });
        let Some((next, heard, moved)) = told else {
            bus = None;
            return kept.clone();
        };
        if since.replace(next).is_none() {
            start = moved;
        }
        kept.moved = moved - start;
        kept.total += heard.len();
        kept.heard.extend(
            heard
                .into_iter()
                .map(|(_, vendor, product, code, value)| Heard {
                    vendor,
                    product,
                    code,
                    value,
                }),
        );
        let extra = kept.heard.len().saturating_sub(KEPT_HEARD);
        kept.heard.drain(..extra);
        kept.clone()
    })
}

fn listed(devices: &str) -> Pointers {
    let mut found = Pointers::default();
    let of_controllers: Vec<String> = controllers(devices)
        .into_iter()
        .filter_map(|controller| Some(controller.touchpad?.sysfs))
        .collect();
    for device in devices.split("\n\n") {
        let field = |name: &str| device.lines().find_map(|line| line.strip_prefix(name));
        let drives_pointer = field("H: Handlers=").is_some_and(|handlers| {
            handlers
                .split_whitespace()
                .any(|handler| handler.starts_with("mouse"))
        });
        if !drives_pointer {
            continue;
        }
        let properties = field("B: PROP=").map_or(0, hexadecimal);
        let fingers = field("B: KEY=")
            .and_then(|keys| {
                keys.split_whitespace()
                    .rev()
                    .nth(BUTTON_TOOL_FINGER / WORD_BITS)
            })
            .is_some_and(|word| hexadecimal(word) >> (BUTTON_TOOL_FINGER % WORD_BITS) & 1 == 1);
        found.mouse |= properties == 0;
        found.trackpad |= properties & PROPERTY_POINTER != 0
            && properties & PROPERTY_POINTING_STICK == 0
            && fingers
            && !field("S: Sysfs=").is_some_and(|sysfs| of_controllers.iter().any(|of| of == sysfs));
    }
    found
}

fn hexadecimal(word: &str) -> u64 {
    u64::from_str_radix(word.trim(), 16).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYBOARD: &str = "N: Name=\"AT Translated Set 2 keyboard\"\nH: Handlers=sysrq kbd leds event3 \nB: PROP=0\nB: EV=120013\nB: KEY=402000000 3803078f800d001 feffffdfffefffff fffffffffffffffe\n";
    const TRACKPAD: &str = "N: Name=\"SynPS/2 Synaptics TouchPad\"\nH: Handlers=mouse0 event5 \nB: PROP=5\nB: EV=b\nB: KEY=e520 10000 0 0 0 0\n";
    const TRACKPOINT: &str = "N: Name=\"TPPS/2 IBM TrackPoint\"\nH: Handlers=mouse1 event6 \nB: PROP=21\nB: EV=7\nB: KEY=70000 0 0 0 0\n";
    const MOUSE: &str = "N: Name=\"Logitech USB Receiver\"\nH: Handlers=sysrq kbd mouse2 event7 \nB: PROP=0\nB: EV=17\nB: KEY=ffff0000 0 0 0 0\n";
    const PEN: &str = "N: Name=\"Wacom Intuos Pen\"\nH: Handlers=mouse3 event8 \nB: PROP=1\nB: EV=b\nB: KEY=c03 0 0 0 0 0\n";

    const DUALSENSE: &str = "I: Bus=0003 Vendor=054c Product=0ce6 Version=8111\nN: Name=\"Sony Interactive Entertainment DualSense Wireless Controller\"\nP: Phys=\nS: Sysfs=/devices/usb1/1-2/1-2:1.3/0003:054C:0CE6.0004/input/input21\nU: Uniq=10:18:49:aa:bb:cc\nH: Handlers=event21 js0 \nB: PROP=0\nB: KEY=7fdb000000000000 0 0 0 0\nB: ABS=3003f\n";
    const DUALSENSE_TOUCHPAD: &str = "I: Bus=0003 Vendor=054c Product=0ce6 Version=8111\nN: Name=\"Sony Interactive Entertainment DualSense Wireless Controller Touchpad\"\nP: Phys=\nS: Sysfs=/devices/usb1/1-2/1-2:1.3/0003:054C:0CE6.0004/input/input23\nU: Uniq=10:18:49:aa:bb:cc\nH: Handlers=mouse2 event23 \nB: PROP=5\nB: KEY=2420 10000 0 0 0 0\nB: ABS=260800000000003\n";
    const MAGIC_TRACKPAD: &str = "I: Bus=0005 Vendor=004c Product=0265 Version=0100\nN: Name=\"Magic Trackpad\"\nP: Phys=a0:b1:c2:d3:e4:f5\nS: Sysfs=/devices/virtual/misc/uhid/0005:004C:0265.0005/input/input24\nU: Uniq=aa:bb:cc:dd:ee:ff\nH: Handlers=mouse3 event24 \nB: PROP=5\nB: KEY=e520 10000 0 0 0 0\nB: ABS=673800001000003\n";

    #[test]
    fn the_touchpad_of_a_controller_is_not_a_trackpad() {
        let trackpad = |devices: &[&str]| listed(&devices.join("\n")).trackpad;
        assert!(!trackpad(&[DUALSENSE_TOUCHPAD, DUALSENSE]));
        assert!(trackpad(&[DUALSENSE, DUALSENSE_TOUCHPAD, MAGIC_TRACKPAD]));
        assert!(trackpad(&[DUALSENSE, DUALSENSE_TOUCHPAD, TRACKPAD]));
    }

    #[test]
    fn a_trackpad_and_a_mouse_are_told_from_a_trackpoint_a_pen_and_a_keyboard() {
        let of = |devices: &[&str]| listed(&devices.join("\n"));
        assert_eq!(of(&[KEYBOARD, TRACKPOINT, PEN]), Pointers::default());
        assert_eq!(
            of(&[KEYBOARD, TRACKPAD, TRACKPOINT]),
            Pointers {
                mouse: false,
                trackpad: true
            }
        );
        assert_eq!(
            of(&[MOUSE]),
            Pointers {
                mouse: true,
                trackpad: false
            }
        );
    }
}
