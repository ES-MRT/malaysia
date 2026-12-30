use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{JoinHandle, sleep, spawn};
use std::time::{Duration, Instant};

use gamepads::devices::{Controller, DEVICES, controllers};
use gamepads::dualsense::{BUS_BLUETOOTH, crc32};

const UHID: &str = "/dev/uhid";
const EVENT_SIZE: usize = 4380;
const DATA_SIZE: usize = 4096;
const OUTPUT: u32 = 6;
const GET_REPORT: u32 = 9;
const GET_REPORT_REPLY: u32 = 10;
const CREATE2: u32 = 11;
const INPUT2: u32 = 12;
const SET_REPORT: u32 = 13;
const SET_REPORT_REPLY: u32 = 14;
const REFUSED: u16 = 5;
const BUS_USB: u16 = 0x03;
const INPUT_SEED: u8 = 0xa1;
const FEATURE_SEED: u8 = 0xa3;
const EVERY: Duration = Duration::from_millis(4);
const NINTENDO_EVERY: Duration = Duration::from_millis(15);
const APPEAR: Duration = Duration::from_secs(8);
const SETTLE: Duration = Duration::from_millis(400);
const NINTENDO_SUBCOMMAND: u8 = 0x01;
const NINTENDO_REPLY: u8 = 0x21;
const NINTENDO_FULL: u8 = 0x30;
const NINTENDO_INFO: u8 = 0x02;
const NINTENDO_FLASH: u8 = 0x10;
const NINTENDO_PRO: u8 = 0x03;
const NINTENDO_LEVELS: [u8; 5] = [5, 10, 55, 70, 100];
const NINTENDO_STICK: [u8; 3] = [0x00, 0x06, 0x60];
const NINTENDO_HEADER: usize = 13;
const NINTENDO_SIZE: usize = 64;

const DUALSENSE_CALIBRATION: [u8; 41] = [
    0x05, 0xff, 0xff, 0xf2, 0xff, 0x04, 0x00, 0x9d, 0x22, 0x5e, 0xdd, 0x92, 0x22, 0x52, 0xdd, 0xba,
    0x22, 0x51, 0xdd, 0x1c, 0x02, 0x1c, 0x02, 0xfb, 0x1f, 0x05, 0xe0, 0x83, 0x1f, 0x99, 0xdf, 0x07,
    0x20, 0xfc, 0xdf, 0x05, 0x00, 0x00, 0x00, 0x00, 0x00,
];
const DUALSENSE_FIRMWARE: [u8; 64] = [
    0x20, 0x41, 0x75, 0x67, 0x20, 0x31, 0x38, 0x20, 0x32, 0x30, 0x32, 0x30, 0x30, 0x36, 0x3a, 0x32,
    0x30, 0x3a, 0x32, 0x39, 0x03, 0x00, 0x04, 0x00, 0x13, 0x03, 0x00, 0x00, 0x1e, 0x00, 0x00, 0x01,
    0x41, 0x0a, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x02, 0x00, 0x00,
    0x2a, 0x00, 0x01, 0x00, 0x06, 0x00, 0x01, 0x00, 0x06, 0x00, 0x00, 0x00, 0x98, 0xd8, 0xb3, 0xb7,
];
const DUALSHOCK4_CALIBRATION: [u8; 37] = [
    0x02, 0x1e, 0x00, 0x05, 0x00, 0xe2, 0xff, 0xf2, 0x22, 0x4f, 0xdd, 0xbe, 0x22, 0x4d, 0xdd, 0x8d,
    0x22, 0x39, 0xdd, 0x1c, 0x02, 0x1c, 0x02, 0xe3, 0x1f, 0x8b, 0xdf, 0x8c, 0x1e, 0xb4, 0xde, 0x30,
    0x20, 0x71, 0xe0, 0x10, 0x00,
];
const DUALSHOCK4_FIRMWARE: [u8; 49] = [
    0xa3, 0x41, 0x70, 0x72, 0x20, 0x20, 0x38, 0x20, 0x32, 0x30, 0x31, 0x34, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x30, 0x39, 0x3a, 0x34, 0x36, 0x3a, 0x30, 0x36, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x01, 0x00, 0x43, 0x03, 0x00, 0x00, 0x00, 0x51, 0x00, 0x05, 0x00, 0x00, 0x80, 0x03,
    0x00,
];
const SWITCH_PRO_DESCRIPTOR: [u8; 41] = [
    0x06, 0x01, 0xff, 0x09, 0x21, 0xa1, 0x01, 0x15, 0x00, 0x26, 0xff, 0x00, 0x75, 0x08, 0x85, 0x30,
    0x09, 0x30, 0x95, 0x3f, 0x81, 0x02, 0x85, 0x21, 0x09, 0x21, 0x81, 0x02, 0x85, 0x01, 0x09, 0x01,
    0x95, 0x30, 0x91, 0x02, 0x85, 0x10, 0x09, 0x10, 0xc0,
];
const XBOX_DESCRIPTOR: [u8; 73] = [
    0x05, 0x01, 0x09, 0x05, 0xa1, 0x01, 0x85, 0x01, 0x09, 0x30, 0x09, 0x31, 0x09, 0x32, 0x09, 0x35,
    0x15, 0x00, 0x27, 0xff, 0xff, 0x00, 0x00, 0x75, 0x10, 0x95, 0x04, 0x81, 0x02, 0x05, 0x02, 0x09,
    0xc5, 0x09, 0xc4, 0x26, 0xff, 0x03, 0x95, 0x02, 0x81, 0x02, 0x05, 0x09, 0x19, 0x01, 0x29, 0x10,
    0x25, 0x01, 0x75, 0x01, 0x95, 0x10, 0x81, 0x02, 0x85, 0x03, 0x06, 0x00, 0xff, 0x09, 0x01, 0x26,
    0xff, 0x00, 0x75, 0x08, 0x95, 0x08, 0x91, 0x02, 0xc0,
];
const XBOX_LEFT_TRIGGER_HALFWAY: [u8; 15] = [
    0x01, 0x00, 0x80, 0x00, 0x80, 0x00, 0x80, 0x00, 0x80, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hid {
    DualSense,
    DualSenseBluetooth,
    DualShock4,
    SwitchPro,
    XboxBluetooth,
}

impl Hid {
    pub const ALL: [(Hid, &'static str); 5] = [
        (Hid::DualSense, "ps5-usb"),
        (Hid::DualSenseBluetooth, "ps5-bt"),
        (Hid::DualShock4, "ps4-usb"),
        (Hid::SwitchPro, "swpro-bt"),
        (Hid::XboxBluetooth, "xone-bt"),
    ];

    pub fn named(name: &str) -> Option<Hid> {
        Self::ALL
            .into_iter()
            .find_map(|(hid, known)| (known == name).then_some(hid))
    }

    pub fn name(self) -> &'static str {
        Self::ALL
            .into_iter()
            .find_map(|(hid, name)| (hid == self).then_some(name))
            .unwrap_or_default()
    }

    pub fn kind(self) -> gamepads::Kind {
        match self {
            Hid::DualSense | Hid::DualSenseBluetooth => gamepads::Kind::DualSense,
            Hid::DualShock4 => gamepads::Kind::DualShock4,
            Hid::SwitchPro => gamepads::Kind::SwitchPro,
            Hid::XboxBluetooth => gamepads::Kind::XboxOne,
        }
    }

    fn bus(self) -> u16 {
        match self {
            Hid::DualSense | Hid::DualShock4 => BUS_USB,
            Hid::DualSenseBluetooth | Hid::SwitchPro | Hid::XboxBluetooth => BUS_BLUETOOTH,
        }
    }

    fn ids(self) -> (u16, u16) {
        match self {
            Hid::DualSense | Hid::DualSenseBluetooth => (0x054c, 0x0ce6),
            Hid::DualShock4 => (0x054c, 0x05c4),
            Hid::SwitchPro => (0x057e, 0x2009),
            Hid::XboxBluetooth => (0x045e, 0x0b13),
        }
    }

    fn product(self) -> &'static str {
        match self {
            Hid::DualSense | Hid::DualSenseBluetooth => "DualSense Wireless Controller",
            Hid::DualShock4 => "Wireless Controller",
            Hid::SwitchPro => "Pro Controller",
            Hid::XboxBluetooth => "Xbox Wireless Controller",
        }
    }

    fn descriptor(self) -> &'static [u8] {
        match self {
            Hid::DualSense => include_bytes!("uhid/dualsense-usb.bin"),
            Hid::DualSenseBluetooth => include_bytes!("uhid/dualsense-bluetooth.bin"),
            Hid::DualShock4 => include_bytes!("uhid/dualshock4-usb.bin"),
            Hid::SwitchPro => &SWITCH_PRO_DESCRIPTOR,
            Hid::XboxBluetooth => &XBOX_DESCRIPTOR,
        }
    }

    fn input(self, charge: u8) -> Vec<u8> {
        let mut report = match self {
            Hid::DualSense => vec![0x01, 0x80, 0x80, 0x80, 0x80],
            Hid::DualSenseBluetooth => vec![0x31, 0x00, 0x80, 0x80, 0x80, 0x80],
            Hid::DualShock4 => vec![0x01, 0x80, 0x80, 0x80, 0x80, 0x08],
            Hid::SwitchPro => vec![NINTENDO_FULL, 0, nintendo_battery(charge)],
            Hid::XboxBluetooth => XBOX_LEFT_TRIGGER_HALFWAY.to_vec(),
        };
        match self {
            Hid::DualSense | Hid::DualSenseBluetooth => {
                let shift = usize::from(self == Hid::DualSenseBluetooth);
                report.resize(64 + 14 * shift, 0);
                report[8 + shift] = 0x08;
                report[33 + shift] = 0x80;
                report[37 + shift] = 0x80;
                report[53 + shift] = charge;
            }
            Hid::DualShock4 => {
                report.resize(64, 0);
                report[30] = charge;
            }
            Hid::SwitchPro => {
                report.extend(NINTENDO_STICK.repeat(3));
                report.resize(NINTENDO_SIZE, 0);
            }
            Hid::XboxBluetooth => {}
        }
        report
    }

    pub fn percentage(self, charge: u8) -> u8 {
        match self {
            Hid::SwitchPro => NINTENDO_LEVELS[usize::from(nintendo_battery(charge) >> 5)],
            _ => (charge * 10 + 5).min(100),
        }
    }
}

fn nintendo_battery(charge: u8) -> u8 {
    (charge.min(10) * 4 / 10) << 5
}

pub struct Emulated {
    hid: Hid,
    mac: [u8; 6],
    outputs: Arc<Mutex<Vec<Vec<u8>>>>,
    running: Arc<AtomicBool>,
    server: Option<JoinHandle<()>>,
}

impl Emulated {
    pub fn create(hid: Hid, number: usize, charge: u8) -> io::Result<Emulated> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(UHID)?;
        let mac = [0xac, 0xde, 0x48, 0x00, 0x00, number as u8];
        let (vendor, product) = hid.ids();
        let descriptor = hid.descriptor();
        let mut payload = fixed(hid.product().as_bytes(), 128);
        payload.extend(fixed(
            format!("gamepad-lab-{}-uhid-{number}/input0", std::process::id()).as_bytes(),
            64,
        ));
        let address = match hid {
            Hid::XboxBluetooth => written(mac),
            _ => String::new(),
        };
        payload.extend(fixed(address.as_bytes(), 64));
        payload.extend((descriptor.len() as u16).to_le_bytes());
        payload.extend(hid.bus().to_le_bytes());
        payload.extend(u32::from(vendor).to_le_bytes());
        payload.extend(u32::from(product).to_le_bytes());
        payload.extend(0x8100u32.to_le_bytes());
        payload.extend(0u32.to_le_bytes());
        payload.extend(descriptor);
        send(&mut file, CREATE2, &payload)?;
        let outputs = Arc::new(Mutex::new(Vec::new()));
        let running = Arc::new(AtomicBool::new(true));
        let server = Server {
            hid,
            mac,
            file,
            input: hid.input(charge),
            outputs: outputs.clone(),
            running: running.clone(),
        };
        Ok(Emulated {
            hid,
            mac,
            outputs,
            running,
            server: Some(spawn(move || server.serve())),
        })
    }

    pub fn controller(&self) -> io::Result<Controller> {
        let mac = written(self.mac);
        let started = Instant::now();
        let mut seen = None;
        loop {
            let found = controllers(&std::fs::read_to_string(DEVICES)?)
                .into_iter()
                .find(|controller| controller.main.uniq.eq_ignore_ascii_case(&mac));
            if let Some(controller) = found.clone().filter(|_| found == seen) {
                return Ok(controller);
            }
            seen = found;
            if started.elapsed() > APPEAR {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("no driver bound {} within {APPEAR:?}", self.hid.name()),
                ));
            }
            sleep(SETTLE);
        }
    }

    pub fn take_outputs(&self) -> Vec<Vec<u8>> {
        sleep(SETTLE);
        std::mem::take(
            &mut *self
                .outputs
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()),
        )
    }
}

impl Drop for Emulated {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(server) = self.server.take() {
            let _ = server.join();
        }
    }
}

struct Server {
    hid: Hid,
    mac: [u8; 6],
    file: File,
    input: Vec<u8>,
    outputs: Arc<Mutex<Vec<Vec<u8>>>>,
    running: Arc<AtomicBool>,
}

impl Server {
    fn serve(mut self) {
        let mut event = vec![0u8; EVENT_SIZE];
        let mut sent = Instant::now();
        let mut timer = 0u8;
        while self.running.load(Ordering::Relaxed) {
            while let Ok(read) = self.file.read(&mut event) {
                if read < 4 || self.answer(&event).is_err() {
                    break;
                }
            }
            let every = match self.hid {
                Hid::SwitchPro => NINTENDO_EVERY,
                _ => EVERY,
            };
            if sent.elapsed() >= every {
                sent = Instant::now();
                timer = timer.wrapping_add(1);
                let report = self.stamped(timer);
                let _ = self.input_report(&report);
            }
            sleep(Duration::from_millis(1));
        }
    }

    fn stamped(&self, timer: u8) -> Vec<u8> {
        let mut report = self.input.clone();
        match self.hid {
            Hid::SwitchPro => report[1] = timer,
            Hid::DualSenseBluetooth => {
                let end = report.len() - 4;
                let crc = crc32(INPUT_SEED, &report[..end]);
                report[end..].copy_from_slice(&crc.to_le_bytes());
            }
            _ => {}
        }
        report
    }

    fn input_report(&mut self, report: &[u8]) -> io::Result<()> {
        let mut payload = (report.len() as u16).to_le_bytes().to_vec();
        payload.extend(report);
        send(&mut self.file, INPUT2, &payload)
    }

    fn answer(&mut self, event: &[u8]) -> io::Result<()> {
        let word = |at: usize| {
            u32::from_le_bytes([event[at], event[at + 1], event[at + 2], event[at + 3]])
        };
        match word(0) {
            OUTPUT => {
                let size = usize::from(u16::from_le_bytes([
                    event[4 + DATA_SIZE],
                    event[5 + DATA_SIZE],
                ]));
                let report = event[4..4 + size.min(DATA_SIZE)].to_vec();
                if self.hid == Hid::SwitchPro && report.first() == Some(&NINTENDO_SUBCOMMAND) {
                    let reply = self.nintendo_reply(&report);
                    self.input_report(&reply)?;
                }
                if let Ok(mut outputs) = self.outputs.lock() {
                    outputs.push(report);
                }
                Ok(())
            }
            GET_REPORT => {
                let feature = self.feature(event[8]);
                let mut payload = word(4).to_le_bytes().to_vec();
                payload.extend(if feature.is_some() { 0u16 } else { REFUSED }.to_le_bytes());
                let feature = feature.unwrap_or_default();
                payload.extend((feature.len() as u16).to_le_bytes());
                payload.extend(feature);
                send(&mut self.file, GET_REPORT_REPLY, &payload)
            }
            SET_REPORT => {
                let mut payload = word(4).to_le_bytes().to_vec();
                payload.extend(0u16.to_le_bytes());
                send(&mut self.file, SET_REPORT_REPLY, &payload)
            }
            _ => Ok(()),
        }
    }

    fn feature(&self, number: u8) -> Option<Vec<u8>> {
        let paired = |size: usize| {
            let mut report = vec![number];
            report.extend(self.mac.iter().rev());
            report.resize(size, 0);
            report
        };
        let mut report = match (self.hid, number) {
            (Hid::DualSense | Hid::DualSenseBluetooth, 0x05) => DUALSENSE_CALIBRATION.to_vec(),
            (Hid::DualSense | Hid::DualSenseBluetooth, 0x09) => paired(20),
            (Hid::DualSense | Hid::DualSenseBluetooth, 0x20) => DUALSENSE_FIRMWARE.to_vec(),
            (Hid::DualShock4, 0x02) => DUALSHOCK4_CALIBRATION.to_vec(),
            (Hid::DualShock4, 0x12) => paired(16),
            (Hid::DualShock4, 0xa3) => DUALSHOCK4_FIRMWARE.to_vec(),
            _ => return None,
        };
        if self.hid == Hid::DualSenseBluetooth {
            let end = report.len() - 4;
            let crc = crc32(FEATURE_SEED, &report[..end]);
            report[end..].copy_from_slice(&crc.to_le_bytes());
        }
        Some(report)
    }

    fn nintendo_reply(&self, request: &[u8]) -> Vec<u8> {
        let command = request.get(10).copied().unwrap_or_default();
        let mut reply = self.input.clone();
        reply[0] = NINTENDO_REPLY;
        reply.truncate(NINTENDO_HEADER);
        reply.push(0x80 | command);
        reply.push(command);
        match command {
            NINTENDO_INFO => {
                reply.extend([0x04, 0x21, NINTENDO_PRO, 0x02]);
                reply.extend(self.mac);
                reply.extend([0x01, 0x01]);
            }
            NINTENDO_FLASH => {
                let asked = request.get(11..16).unwrap_or(&[0; 5]);
                reply.extend(asked);
                reply.extend(NINTENDO_STICK.repeat(usize::from(asked[4]).div_ceil(3)));
            }
            _ => {}
        }
        reply.resize(NINTENDO_SIZE, 0);
        reply
    }
}

fn written(mac: [u8; 6]) -> String {
    mac.map(|byte| format!("{byte:02x}")).join(":")
}

fn fixed(text: &[u8], size: usize) -> Vec<u8> {
    let mut field = text[..text.len().min(size - 1)].to_vec();
    field.resize(size, 0);
    field
}

fn send(file: &mut File, kind: u32, payload: &[u8]) -> io::Result<()> {
    let mut event = kind.to_le_bytes().to_vec();
    event.extend(payload);
    event.resize(EVENT_SIZE, 0);
    file.write_all(&event)
}
