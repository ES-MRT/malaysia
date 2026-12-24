use std::time::Duration;

use freya_core::prelude::State;

use crate::poll::use_polled;

const DEVICES: &str = "/proc/bus/input/devices";
const LOOK_AGAIN: Duration = Duration::from_secs(3);
const PROPERTY_POINTER: u64 = 1;
const PROPERTY_POINTING_STICK: u64 = 1 << 5;
const BUTTON_TOOL_FINGER: usize = 0x145;
const WORD_BITS: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pointers {
    pub mouse: bool,
    pub trackpad: bool,
}

pub fn pointers() -> Pointers {
    listed(&std::fs::read_to_string(DEVICES).unwrap_or_default())
}

pub fn use_pointers() -> State<Pointers> {
    use_polled(LOOK_AGAIN, pointers, pointers)
}

fn listed(devices: &str) -> Pointers {
    let mut found = Pointers::default();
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
            && fingers;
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
