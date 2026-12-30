use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::thread::sleep;
use std::time::Duration;

use crate::codes::ABS_PROFILE;
use crate::devices::{Controller, Found};
use crate::dualsense::BUS_BLUETOOTH;
use crate::evdev::Device;

const MICROSOFT: u16 = 0x045e;
const LINKED_BY_BLUETOOTH: [u16; 5] = [0x02fd, 0x0b05, 0x0b13, 0x0b20, 0x0b22];
const RUMBLE_REPORT: u8 = 0x03;
const TRIGGER_MOTORS: u8 = 0x04 | 0x08;
const MOST: f32 = 100.0;
const LASTS: u8 = 0xff;
const REPEATS: u8 = 0xeb;

pub struct TriggerMotors(File);

impl TriggerMotors {
    pub fn reachable(found: &Found) -> bool {
        (found.id.bus, found.id.vendor) == (BUS_BLUETOOTH, MICROSOFT)
            && LINKED_BY_BLUETOOTH.contains(&found.id.product)
    }

    pub fn open(found: &Found) -> io::Result<TriggerMotors> {
        OpenOptions::new()
            .write(true)
            .open(found.hidraw()?)
            .map(TriggerMotors)
    }

    pub fn set(&mut self, levels: [u8; 2]) -> io::Result<()> {
        self.0.write_all(&report(levels))
    }
}

pub fn vibrate_triggers(
    controller: &Controller,
    strength: f32,
    length: Duration,
) -> io::Result<()> {
    let mut motors = TriggerMotors::open(&controller.main)?;
    motors.set([magnitude(strength); 2])?;
    sleep(length);
    motors.set([0; 2])
}

pub fn magnitude(strength: f32) -> u8 {
    (strength.clamp(0.0, 1.0) * MOST).round() as u8
}

pub fn report([left, right]: [u8; 2]) -> [u8; 9] {
    [
        RUMBLE_REPORT,
        TRIGGER_MOTORS,
        left,
        right,
        0,
        0,
        LASTS,
        0,
        REPEATS,
    ]
}

pub fn profile_in_use(controller: &Controller) -> Option<u8> {
    if !controller.main.axes.contains(&ABS_PROFILE) {
        return None;
    }
    let axis = Device::open(controller.main.path(), false)
        .and_then(|device| device.axis(ABS_PROFILE))
        .ok()?;
    u8::try_from(axis.value).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evdev::Id;

    #[test]
    fn the_trigger_report_turns_on_only_the_trigger_motors_left_first() {
        assert_eq!(
            report([magnitude(1.0), magnitude(0.25)]),
            [0x03, 0x0c, 100, 25, 0, 0, 0xff, 0x00, 0xeb]
        );
    }

    #[test]
    fn only_a_controller_the_microsoft_driver_links_by_bluetooth_moves_its_triggers() {
        let reachable = |bus, vendor, product| {
            TriggerMotors::reachable(&Found {
                id: Id {
                    bus,
                    vendor,
                    product,
                    version: 0,
                },
                ..Found::default()
            })
        };
        assert!(reachable(5, 0x045e, 0x0b13));
        assert!(!reachable(3, 0x045e, 0x0b12));
        assert!(!reachable(5, 0x045e, 0x028e));
        assert!(!reachable(5, 0x054c, 0x0b13));
    }
}
