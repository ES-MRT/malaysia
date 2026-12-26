use std::fs::{self, File, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::time::Duration;

use freya_core::prelude::State;

use crate::poll::{readiness, use_awaited, use_polled};

const DEVICES: &str = "/proc/bus/input/devices";
const LOOK_AGAIN: Duration = Duration::from_secs(3);
const READ_INPUT: Duration = Duration::from_millis(16);
const WORD_BITS: usize = 64;
const POSITIONAL_VENDORS: [&str; 2] = ["054c", "057e"];

const KEY_WORDS: usize = 24;
const HELD_KEYS: u32 = 0x18;
const AXIS_WORDS: usize = 6;
const AXES: u32 = 0x40;
const X: u32 = 0x00;
const Y: u32 = 0x01;
const Z: u32 = 0x02;
const RX: u32 = 0x03;
const RY: u32 = 0x04;
const RZ: u32 = 0x05;
const GAS: u32 = 0x09;
const BRAKE: u32 = 0x0a;
const HAT_X: u32 = 0x10;
const HAT_Y: u32 = 0x11;
const HAT_2_X: u32 = 0x14;
const HAT_2_Y: u32 = 0x15;

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct Gamepad {
    pub name: String,
    event: String,
    sysfs: String,
    north_and_west_swapped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    pub percentage: u8,
    pub charging: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    South = 0x130,
    East = 0x131,
    North = 0x133,
    West = 0x134,
    LeftShoulder = 0x136,
    RightShoulder = 0x137,
    LeftTrigger = 0x138,
    RightTrigger = 0x139,
    Select = 0x13a,
    Start = 0x13b,
    Mode = 0x13c,
    LeftStick = 0x13d,
    RightStick = 0x13e,
    Up = 0x220,
    Down = 0x221,
    Left = 0x222,
    Right = 0x223,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Keys([u32; KEY_WORDS]);

impl Keys {
    fn held(&self, button: Button) -> bool {
        let code = button as usize;
        self.0[code / 32] >> (code % 32) & 1 == 1
    }

    fn set(&mut self, button: Button, held: bool) {
        let code = button as usize;
        self.0[code / 32] &= !(1 << (code % 32));
        self.0[code / 32] |= u32::from(held) << (code % 32);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    keys: Keys,
    pub left_stick: (f32, f32),
    pub right_stick: (f32, f32),
    pub left_trigger: f32,
    pub right_trigger: f32,
}

impl Input {
    pub fn held(&self, button: Button) -> bool {
        self.keys.held(button)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Axis {
    value: f32,
    minimum: f32,
    maximum: f32,
    flat: f32,
}

impl Axis {
    fn offset(self) -> f32 {
        let half = (self.maximum - self.minimum) / 2.0;
        let offset = self.value - self.minimum - half;
        let beyond_flat = (offset.abs() - self.flat).max(0.0);
        (beyond_flat / (half - self.flat).max(f32::EPSILON)).min(1.0) * offset.signum()
    }

    fn level(self) -> f32 {
        ((self.value - self.minimum) / (self.maximum - self.minimum)).clamp(0.0, 1.0)
    }
}

pub fn use_gamepads() -> State<Vec<Gamepad>> {
    use_awaited(|| readiness(DEVICES), gamepads, gamepads)
}

pub fn use_battery(gamepad: &Gamepad) -> State<Option<Battery>> {
    let supplies = format!("/sys{}/device/power_supply", gamepad.sysfs);
    use_polled(LOOK_AGAIN, || None, move || battery(&supplies))
}

pub fn use_input(gamepad: &Gamepad) -> State<Option<Input>> {
    let gamepad = gamepad.clone();
    let mut device = None;
    use_polled(
        READ_INPUT,
        || Some(Input::default()),
        move || {
            if device.is_none() {
                device = open(&gamepad.event);
            }
            read_input(device.as_ref()?, gamepad.north_and_west_swapped)
        },
    )
}

pub fn gamepads() -> Vec<Gamepad> {
    listed(&fs::read_to_string(DEVICES).unwrap_or_default())
}

fn listed(devices: &str) -> Vec<Gamepad> {
    devices.split("\n\n").filter_map(gamepad).collect()
}

fn gamepad(device: &str) -> Option<Gamepad> {
    let field = |name: &str| device.lines().find_map(|line| line.strip_prefix(name));
    let south = Button::South as usize;
    let word = field("B: KEY=")?
        .split_whitespace()
        .rev()
        .nth(south / WORD_BITS)?;
    if u64::from_str_radix(word, 16).ok()? >> (south % WORD_BITS) & 1 == 0 {
        return None;
    }
    let vendor = field("I: ")?
        .split_whitespace()
        .find_map(|part| part.strip_prefix("Vendor="))?;
    Some(Gamepad {
        name: field("N: Name=")?.trim().trim_matches('"').to_owned(),
        event: field("H: Handlers=")?
            .split_whitespace()
            .find(|handler| handler.starts_with("event"))?
            .to_owned(),
        sysfs: field("S: Sysfs=")?.trim().to_owned(),
        north_and_west_swapped: !POSITIONAL_VENDORS.contains(&vendor),
    })
}

fn battery(supplies: &str) -> Option<Battery> {
    fs::read_dir(supplies).ok()?.flatten().find_map(|supply| {
        let read = |file| fs::read_to_string(supply.path().join(file)).ok();
        Some(Battery {
            percentage: read("capacity")?.trim().parse().ok()?,
            charging: read("status").is_some_and(|status| status.trim() == "Charging"),
        })
    })
}

fn open(event: &str) -> Option<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(format!("/dev/input/{event}"))
        .ok()
}

fn read_input(device: &File, north_and_west_swapped: bool) -> Option<Input> {
    let mut keys = Keys(read_words(device, HELD_KEYS)?);
    if north_and_west_swapped {
        let (north, west) = (keys.held(Button::North), keys.held(Button::West));
        keys.set(Button::North, west);
        keys.set(Button::West, north);
    }
    for (code, before, after) in [
        (HAT_X, Button::Left, Button::Right),
        (HAT_Y, Button::Up, Button::Down),
    ] {
        if let Some(hat) = axis(device, code) {
            keys.set(before, keys.held(before) || hat.value < 0.0);
            keys.set(after, keys.held(after) || hat.value > 0.0);
        }
    }
    let offset = |code| axis(device, code).map_or(0.0, Axis::offset);
    let level = |codes: &[u32], button| {
        codes
            .iter()
            .find_map(|code| axis(device, *code))
            .map_or(f32::from(u8::from(keys.held(button))), Axis::level)
    };
    let (right_stick, left_trigger, right_trigger): (_, &[u32], &[u32]) =
        match axis(device, RX).is_some() {
            true => ((RX, RY), &[Z, HAT_2_Y], &[RZ, HAT_2_X]),
            false => ((Z, RZ), &[BRAKE, HAT_2_Y], &[GAS, HAT_2_X]),
        };
    Some(Input {
        keys,
        left_stick: (offset(X), offset(Y)),
        right_stick: (offset(right_stick.0), offset(right_stick.1)),
        left_trigger: level(left_trigger, Button::LeftTrigger),
        right_trigger: level(right_trigger, Button::RightTrigger),
    })
}

fn axis(device: &File, code: u32) -> Option<Axis> {
    let [value, minimum, maximum, _, flat, _] =
        read_words::<AXIS_WORDS>(device, AXES + code)?.map(|word| word as i32 as f32);
    (maximum > minimum).then_some(Axis {
        value,
        minimum,
        maximum,
        flat,
    })
}

fn read_words<const WORDS: usize>(device: &File, number: u32) -> Option<[u32; WORDS]> {
    let mut words = [0u32; WORDS];
    let request = libc::_IOR::<[u32; WORDS]>(u32::from(b'E'), number);
    let read = unsafe { libc::ioctl(device.as_raw_fd(), request, words.as_mut_ptr()) };
    (read >= 0).then_some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYBOARD: &str = "I: Bus=0011 Vendor=0001 Product=0001 Version=ab41\nN: Name=\"AT Translated Set 2 keyboard\"\nS: Sysfs=/devices/platform/i8042/serio0/input/input3\nH: Handlers=sysrq kbd leds event3 \nB: KEY=402000000 3803078f800d001 feffffdfffefffff fffffffffffffffe\n";
    const TRACKPAD: &str = "I: Bus=0011 Vendor=0002 Product=0007 Version=01b1\nN: Name=\"SynPS/2 Synaptics TouchPad\"\nS: Sysfs=/devices/platform/i8042/serio1/input/input5\nH: Handlers=mouse0 event5 js0 \nB: KEY=e520 10000 0 0 0 0\n";
    const MOUSE: &str = "I: Bus=0003 Vendor=046d Product=c52b Version=0111\nN: Name=\"Logitech USB Receiver\"\nS: Sysfs=/devices/usb1/input/input7\nH: Handlers=sysrq kbd mouse2 event7 \nB: KEY=ffff0000 0 0 0 0\n";
    const XBOX: &str = "I: Bus=0003 Vendor=045e Product=028e Version=0114\nN: Name=\"Microsoft X-Box 360 pad\"\nS: Sysfs=/devices/usb1/1-2/1-2:1.0/input/input20\nH: Handlers=event20 js0 \nB: KEY=7cdb000000000000 0 0 0 0\n";
    const DUALSENSE: &str = "I: Bus=0005 Vendor=054c Product=0ce6 Version=8100\nN: Name=\"DualSense Wireless Controller\"\nS: Sysfs=/devices/virtual/misc/uhid/0005:054C:0CE6.0004/input/input21\nH: Handlers=js1 event21 \nB: KEY=7fdb000000000000 0 0 0 0\n";
    const DUALSENSE_MOTION: &str = "I: Bus=0005 Vendor=054c Product=0ce6 Version=8100\nN: Name=\"DualSense Wireless Controller Motion Sensors\"\nS: Sysfs=/devices/virtual/misc/uhid/0005:054C:0CE6.0004/input/input22\nH: Handlers=event22 js2 \nB: PROP=40\n";

    fn axis_at(value: f32, minimum: f32, maximum: f32, flat: f32) -> Axis {
        Axis {
            value,
            minimum,
            maximum,
            flat,
        }
    }

    #[test]
    fn a_gamepad_is_told_from_a_keyboard_a_mouse_a_trackpad_and_its_own_motion_sensors() {
        let devices = [KEYBOARD, TRACKPAD, MOUSE, XBOX, DUALSENSE, DUALSENSE_MOTION];
        assert_eq!(
            listed(&devices.join("\n")),
            [
                Gamepad {
                    name: "Microsoft X-Box 360 pad".to_owned(),
                    event: "event20".to_owned(),
                    sysfs: "/devices/usb1/1-2/1-2:1.0/input/input20".to_owned(),
                    north_and_west_swapped: true,
                },
                Gamepad {
                    name: "DualSense Wireless Controller".to_owned(),
                    event: "event21".to_owned(),
                    sysfs: "/devices/virtual/misc/uhid/0005:054C:0CE6.0004/input/input21"
                        .to_owned(),
                    north_and_west_swapped: false,
                },
            ]
        );
    }

    #[test]
    fn a_stick_goes_from_minus_one_to_one_and_rests_inside_its_flat_zone() {
        assert_eq!(axis_at(-32768.0, -32768.0, 32767.0, 128.0).offset(), -1.0);
        assert_eq!(axis_at(32767.0, -32768.0, 32767.0, 128.0).offset(), 1.0);
        assert_eq!(axis_at(100.0, -32768.0, 32767.0, 128.0).offset(), 0.0);
        assert_eq!(axis_at(255.0, 0.0, 255.0, 0.0).offset(), 1.0);
        assert_eq!(axis_at(0.0, 0.0, 255.0, 0.0).offset(), -1.0);
    }

    #[test]
    fn a_trigger_goes_from_zero_to_one() {
        assert_eq!(axis_at(0.0, 0.0, 1023.0, 0.0).level(), 0.0);
        assert_eq!(axis_at(1023.0, 0.0, 1023.0, 0.0).level(), 1.0);
        assert_eq!(axis_at(50.0, 0.0, 200.0, 0.0).level(), 0.25);
    }

    #[test]
    fn a_held_button_is_the_bit_of_its_code() {
        let mut words = [0; KEY_WORDS];
        words[9] = 1 << 16;
        words[17] = 1 << 3;
        let keys = Keys(words);
        assert!(keys.held(Button::South) && keys.held(Button::Right));
        assert!(!keys.held(Button::East) && !keys.held(Button::Up));
    }
}
