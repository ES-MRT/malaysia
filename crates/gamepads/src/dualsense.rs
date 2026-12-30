use std::fs;
use std::io::{self, Write};

use config::{Adaptive, Profile};

use crate::Kind;
use crate::devices::Controller;

pub const BUS_BLUETOOTH: u16 = 0x05;
pub const USB_OUTPUT: u8 = 0x02;
pub const BLUETOOTH_OUTPUT: u8 = 0x31;
pub const USB_OUTPUT_SIZE: usize = 63;
pub const BLUETOOTH_OUTPUT_SIZE: usize = 78;
const BLUETOOTH_TAG: u8 = 0x10;
const OUTPUT_SEED: u8 = 0xa2;
const STATE_SIZE: usize = 47;
const TRIGGER_EFFECTS: u8 = 0x04 | 0x08;
const MOTOR_POWER: u8 = 0x40;
const RIGHT_EFFECT: usize = 10;
const LEFT_EFFECT: usize = 21;
const POWER_LEVEL: usize = 36;
const EFFECT_OFF: u8 = 0x05;
const REDUCTION_STEPS: f32 = 8.0;
const SOFT_REDUCTION: u8 = 4;
const MOST_REDUCTION: u8 = 7;

pub fn set(controller: &Controller, profile: &Profile) -> io::Result<()> {
    if controller.kind != Kind::DualSense {
        return Ok(());
    }
    let node = fs::read_dir(format!("/sys{}/device/hidraw", controller.main.sysfs))?
        .flatten()
        .next()
        .ok_or(io::ErrorKind::NotFound)?;
    let bluetooth = controller.main.id.bus == BUS_BLUETOOTH;
    let report = report(profile.triggers.adaptive, profile.rumble.haptics, bluetooth);
    fs::OpenOptions::new()
        .write(true)
        .open(format!("/dev/{}", node.file_name().to_string_lossy()))?
        .write_all(&report)
}

pub fn report(adaptive: Adaptive, haptics: f32, bluetooth: bool) -> Vec<u8> {
    let mut state = [0u8; STATE_SIZE];
    state[1] = MOTOR_POWER;
    let trigger_reduction = match adaptive {
        Adaptive::ByGame => 0,
        Adaptive::Soft => SOFT_REDUCTION,
        Adaptive::Off => {
            state[0] = TRIGGER_EFFECTS;
            state[RIGHT_EFFECT] = EFFECT_OFF;
            state[LEFT_EFFECT] = EFFECT_OFF;
            MOST_REDUCTION
        }
    };
    let rumble_reduction = ((1.0 - haptics.clamp(0.0, 1.0)) * REDUCTION_STEPS)
        .round()
        .min(f32::from(MOST_REDUCTION)) as u8;
    state[POWER_LEVEL] = rumble_reduction << 4 | trigger_reduction;
    let mut report = match bluetooth {
        true => vec![BLUETOOTH_OUTPUT, 0, BLUETOOTH_TAG],
        false => vec![USB_OUTPUT],
    };
    report.extend(state);
    if !bluetooth {
        report.resize(USB_OUTPUT_SIZE, 0);
        return report;
    }
    report.resize(BLUETOOTH_OUTPUT_SIZE - 4, 0);
    let crc = crc32(OUTPUT_SEED, &report);
    report.extend(crc.to_le_bytes());
    report
}

pub fn crc32(seed: u8, bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in std::iter::once(&seed).chain(bytes) {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = crc >> 1 ^ 0xedb8_8320 & (crc & 1).wrapping_neg();
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checksum_is_the_ieee_crc32_with_the_seed_in_front() {
        assert_eq!(crc32(b'1', b"23456789"), 0xcbf4_3926);
    }

    #[test]
    fn off_triggers_send_the_off_effect_to_both_and_leave_lights_and_rumble_alone() {
        let usb = report(Adaptive::Off, 1.0, false);
        assert_eq!(usb.len(), USB_OUTPUT_SIZE);
        assert_eq!(usb[..3], [USB_OUTPUT, TRIGGER_EFFECTS, MOTOR_POWER]);
        assert_eq!(
            [usb[11], usb[22], usb[37]],
            [EFFECT_OFF, EFFECT_OFF, MOST_REDUCTION]
        );
        assert_eq!(usb[39], 0);
    }

    #[test]
    fn soft_triggers_and_weaker_haptics_lower_the_motor_power_without_touching_effects() {
        let usb = report(Adaptive::Soft, 0.5, false);
        assert_eq!([usb[1], usb[11], usb[37]], [0, 0, 4 << 4 | SOFT_REDUCTION]);
        assert_eq!(report(Adaptive::ByGame, 1.0, false)[37], 0);
    }

    #[test]
    fn over_bluetooth_the_report_is_tagged_and_ends_with_its_checksum() {
        let bluetooth = report(Adaptive::Off, 0.7, true);
        assert_eq!(bluetooth.len(), BLUETOOTH_OUTPUT_SIZE);
        assert_eq!(
            bluetooth[..4],
            [BLUETOOTH_OUTPUT, 0, BLUETOOTH_TAG, TRIGGER_EFFECTS]
        );
        let (body, crc) = bluetooth.split_at(BLUETOOTH_OUTPUT_SIZE - 4);
        assert_eq!(crc, crc32(OUTPUT_SEED, body).to_le_bytes());
    }
}
