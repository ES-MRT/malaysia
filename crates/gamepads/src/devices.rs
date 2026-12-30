use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::codes::{ABS_MT_POSITION_X, BTN_SOUTH, INPUT_PROP_ACCELEROMETER, INPUT_PROP_BUTTONPAD};
use crate::evdev::Id;
use crate::kind::{Kind, recognise};

pub const DEVICES: &str = "/proc/bus/input/devices";
pub use config::GAMEPAD_LAYER_PHYS as OWN_PHYS;

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct Found {
    pub name: String,
    pub id: Id,
    pub phys: String,
    pub uniq: String,
    pub sysfs: String,
    pub event: String,
    pub keys: Vec<u16>,
    pub axes: Vec<u16>,
    pub properties: u64,
    pub vibrates: bool,
    pub forces: Vec<u16>,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct Controller {
    pub kind: Kind,
    pub key: String,
    pub main: Found,
    pub touchpad: Option<Found>,
    pub motion: Option<Found>,
}

impl Found {
    pub fn path(&self) -> String {
        format!("/dev/input/{}", self.event)
    }

    pub fn hidraw(&self) -> io::Result<PathBuf> {
        let node = fs::read_dir(format!("/sys{}/device/hidraw", self.sysfs))?
            .flatten()
            .next()
            .ok_or(io::ErrorKind::NotFound)?;
        Ok(Path::new("/dev").join(node.file_name()))
    }

    pub fn set_rotation(&self, degrees: u16) -> std::io::Result<()> {
        std::fs::write(
            format!("/sys{}/device/range", self.sysfs),
            degrees.to_string(),
        )
    }

    pub fn rotation(&self) -> Option<u16> {
        std::fs::read_to_string(format!("/sys{}/device/range", self.sysfs))
            .ok()?
            .trim()
            .parse()
            .ok()
    }

    fn sensor(&self) -> bool {
        self.properties >> INPUT_PROP_ACCELEROMETER & 1 == 1
    }

    fn touchpad(&self) -> bool {
        self.properties >> INPUT_PROP_BUTTONPAD & 1 == 1
            || self.axes.contains(&ABS_MT_POSITION_X) && !self.keys.contains(&BTN_SOUTH)
    }

    fn group(&self) -> &str {
        [&self.uniq, &self.phys, &self.sysfs]
            .into_iter()
            .find(|text| !text.is_empty())
            .map_or("", |text| text.split('/').next().unwrap_or(text))
    }
}

impl Controller {
    pub fn name(&self) -> &str {
        &self.main.name
    }
}

pub fn found(devices: &str) -> Vec<Found> {
    devices.split("\n\n").filter_map(parsed).collect()
}

pub fn controllers(devices: &str) -> Vec<Controller> {
    let found = found(devices);
    let mut controllers: Vec<Controller> = found
        .iter()
        .filter(|device| {
            !device.sensor() && !device.touchpad() && !device.phys.starts_with(OWN_PHYS)
        })
        .filter_map(|device| {
            let kind = recognise(device.id, &device.name, &device.keys, &device.axes)?;
            Some(Controller {
                kind,
                key: key_of(device),
                main: device.clone(),
                touchpad: None,
                motion: None,
            })
        })
        .collect();
    for device in found
        .iter()
        .filter(|device| device.sensor() || device.touchpad())
    {
        let sibling = controllers.iter_mut().find(|controller| {
            controller.main.group() == device.group() && controller.main.id == device.id
        });
        if let Some(controller) = sibling {
            match device.sensor() {
                true => controller.motion = Some(device.clone()),
                false => controller.touchpad = Some(device.clone()),
            }
        }
    }
    controllers
}

fn key_of(device: &Found) -> String {
    let own = match device.uniq.is_empty() {
        true => &device.phys,
        false => &device.uniq,
    };
    format!("{:04x}:{:04x}:{own}", device.id.vendor, device.id.product)
}

fn parsed(device: &str) -> Option<Found> {
    let field = |name: &str| device.lines().find_map(|line| line.strip_prefix(name));
    let words = |name: &str| field(name).map(bits).unwrap_or_default();
    let phys = field("P: Phys=").unwrap_or("").trim().to_owned();
    let number = |part: &str| {
        field("I: ")?
            .split_whitespace()
            .find_map(|word| word.strip_prefix(part))
            .and_then(|value| u16::from_str_radix(value, 16).ok())
    };
    Some(Found {
        name: field("N: Name=")?.trim().trim_matches('"').to_owned(),
        id: Id {
            bus: number("Bus=")?,
            vendor: number("Vendor=")?,
            product: number("Product=")?,
            version: number("Version=").unwrap_or(0),
        },
        phys,
        uniq: field("U: Uniq=").unwrap_or("").trim().to_owned(),
        sysfs: field("S: Sysfs=").unwrap_or("").trim().to_owned(),
        event: field("H: Handlers=")?
            .split_whitespace()
            .find(|handler| handler.starts_with("event"))?
            .to_owned(),
        keys: words("B: KEY="),
        axes: words("B: ABS="),
        properties: words("B: PROP=").iter().fold(0, |all, bit| all | 1 << bit),
        vibrates: field("B: FF=").is_some(),
        forces: words("B: FF="),
    })
}

fn bits(words: &str) -> Vec<u16> {
    words
        .split_whitespace()
        .rev()
        .enumerate()
        .flat_map(|(index, word)| {
            let word = u64::from_str_radix(word, 16).unwrap_or(0);
            (0..64u16)
                .filter(move |bit| word >> bit & 1 == 1)
                .map(move |bit| index as u16 * 64 + bit)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codes::*;

    const KEYBOARD: &str = "I: Bus=0011 Vendor=0001 Product=0001 Version=ab41\nN: Name=\"AT Translated Set 2 keyboard\"\nS: Sysfs=/devices/platform/i8042/serio0/input/input3\nH: Handlers=sysrq kbd leds event3 \nB: KEY=402000000 3803078f800d001 feffffdfffefffff fffffffffffffffe\n";
    const TRACKPAD: &str = "I: Bus=0011 Vendor=0002 Product=0007 Version=01b1\nN: Name=\"SynPS/2 Synaptics TouchPad\"\nS: Sysfs=/devices/platform/i8042/serio1/input/input5\nH: Handlers=mouse0 event5 js0 \nB: PROP=5\nB: KEY=e520 10000 0 0 0 0\nB: ABS=660800011000003\n";
    const XBOX: &str = "I: Bus=0003 Vendor=045e Product=028e Version=0114\nN: Name=\"Microsoft X-Box 360 pad\"\nP: Phys=usb-0000:00:14.0-2/input0\nS: Sysfs=/devices/usb1/1-2/1-2:1.0/input/input20\nH: Handlers=event20 js0 \nB: KEY=7cdb000000000000 0 0 0 0\nB: ABS=3003f\nB: FF=107030000 0\n";
    const DUALSENSE: &str = "I: Bus=0005 Vendor=054c Product=0ce6 Version=8100\nN: Name=\"DualSense Wireless Controller\"\nP: Phys=a0:b1:c2:d3:e4:f5\nS: Sysfs=/devices/virtual/misc/uhid/0005:054C:0CE6.0004/input/input21\nU: Uniq=10:18:49:aa:bb:cc\nH: Handlers=js1 event21 \nB: KEY=7fdb000000000000 0 0 0 0\nB: ABS=3003f\n";
    const DUALSENSE_TOUCHPAD: &str = "I: Bus=0005 Vendor=054c Product=0ce6 Version=8100\nN: Name=\"DualSense Wireless Controller Touchpad\"\nP: Phys=a0:b1:c2:d3:e4:f5\nS: Sysfs=/devices/virtual/misc/uhid/0005:054C:0CE6.0004/input/input23\nU: Uniq=10:18:49:aa:bb:cc\nH: Handlers=mouse2 event23 \nB: PROP=5\nB: KEY=2420 10000 0 0 0 0\nB: ABS=260800000000003\n";
    const DUALSENSE_MOTION: &str = "I: Bus=0005 Vendor=054c Product=0ce6 Version=8100\nN: Name=\"DualSense Wireless Controller Motion Sensors\"\nP: Phys=a0:b1:c2:d3:e4:f5\nS: Sysfs=/devices/virtual/misc/uhid/0005:054C:0CE6.0004/input/input22\nU: Uniq=10:18:49:aa:bb:cc\nH: Handlers=event22 js2 \nB: PROP=40\nB: ABS=3f\n";
    const OWN: &str = "I: Bus=0003 Vendor=045e Product=028e Version=0114\nN: Name=\"Microsoft X-Box 360 pad\"\nP: Phys=malaysia-gamepads/1\nS: Sysfs=/devices/virtual/input/input30\nH: Handlers=event30 js3 \nB: KEY=7cdb000000000000 0 0 0 0\n";

    #[test]
    fn controllers_are_told_from_other_devices_and_keep_their_touchpad_and_motion_sensors() {
        let devices = [
            KEYBOARD,
            TRACKPAD,
            XBOX,
            DUALSENSE_TOUCHPAD,
            DUALSENSE,
            DUALSENSE_MOTION,
            OWN,
        ]
        .join("\n");
        let controllers = controllers(&devices);
        assert_eq!(
            controllers
                .iter()
                .map(|controller| controller.kind)
                .collect::<Vec<_>>(),
            [Kind::Xbox360, Kind::DualSense]
        );
        let xbox = &controllers[0];
        assert_eq!(xbox.key, "045e:028e:usb-0000:00:14.0-2/input0");
        assert!(
            xbox.main.vibrates
                && xbox.main.keys.contains(&BTN_SOUTH)
                && xbox.main.axes.contains(&ABS_RZ)
        );
        let dualsense = &controllers[1];
        assert_eq!(
            dualsense.touchpad.as_ref().map(|pad| pad.event.as_str()),
            Some("event23")
        );
        assert_eq!(
            dualsense.motion.as_ref().map(|pad| pad.event.as_str()),
            Some("event22")
        );
        assert_eq!(dualsense.key, "054c:0ce6:10:18:49:aa:bb:cc");
    }
}
