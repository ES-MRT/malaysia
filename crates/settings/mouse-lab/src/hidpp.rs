use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{JoinHandle, sleep, spawn};
use std::time::{Duration, Instant};

use config::{FoundMouse, FreeSpin, LightColor, LightEffect, MouseAbilities};

const UHID: &str = "/dev/uhid";
const EVENT_SIZE: usize = 4380;
const DATA_SIZE: usize = 4096;
const OUTPUT: u32 = 6;
const CREATE2: u32 = 11;
const INPUT2: u32 = 12;
const DESTROY: u32 = 1;
const BUS_USB: u16 = 0x03;
const BUS_BLUETOOTH: u16 = 0x05;
const LOGITECH: u16 = 0x046d;
const SHORT: u8 = 0x10;
const LONG: u8 = 0x11;
const ERROR: u8 = 0xff;
const OLD_ERROR: u8 = 0x8f;
const RECEIVER_INDEX: u8 = 0xff;
const INVALID_SUBID: u8 = 1;
const UNKNOWN_DEVICE: u8 = 8;
const MOUSE: u8 = 3;
const TRACKBALL: u8 = 5;
const INVALID_FEATURE: u8 = 6;
const INVALID_FUNCTION: u8 = 7;
const INVALID_ARGUMENT: u8 = 2;
const APPEAR: Duration = Duration::from_secs(8);
const POINTER_REPORT: u8 = 0x01;
const POINTER_REPORT_SIZE: usize = 7;
const TAP: Duration = Duration::from_millis(60);
const DESCRIPTOR: [u8; 114] = [
    0x05, 0x01, 0x09, 0x02, 0xa1, 0x01, 0x85, 0x01, 0x09, 0x01, 0xa1, 0x00, 0x05, 0x09, 0x19, 0x01,
    0x29, 0x08, 0x15, 0x00, 0x25, 0x01, 0x95, 0x08, 0x75, 0x01, 0x81, 0x02, 0x05, 0x01, 0x09, 0x30,
    0x09, 0x31, 0x16, 0x01, 0x80, 0x26, 0xff, 0x7f, 0x75, 0x10, 0x95, 0x02, 0x81, 0x06, 0x09, 0x38,
    0x15, 0x81, 0x25, 0x7f, 0x75, 0x08, 0x95, 0x01, 0x81, 0x06, 0xc0, 0xc0, 0x06, 0x00, 0xff, 0x09,
    0x01, 0xa1, 0x01, 0x85, 0x10, 0x75, 0x08, 0x95, 0x06, 0x15, 0x00, 0x26, 0xff, 0x00, 0x09, 0x01,
    0x81, 0x00, 0x09, 0x01, 0x91, 0x00, 0xc0, 0x06, 0x00, 0xff, 0x09, 0x02, 0xa1, 0x01, 0x85, 0x11,
    0x75, 0x08, 0x95, 0x13, 0x15, 0x00, 0x26, 0xff, 0x00, 0x09, 0x02, 0x81, 0x00, 0x09, 0x02, 0x91,
    0x00, 0xc0,
];
const KEYBOARD: [u8; 41] = [
    0x05, 0x01, 0x09, 0x06, 0xa1, 0x01, 0x85, 0x02, 0x05, 0x07, 0x19, 0xe0, 0x29, 0xe7, 0x15, 0x00,
    0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02, 0x95, 0x06, 0x75, 0x08, 0x15, 0x00, 0x26, 0xff,
    0x00, 0x19, 0x00, 0x2a, 0xff, 0x00, 0x81, 0x00, 0xc0,
];
const BUTTON_MAXIMUM: usize = 17;
const BUTTON_COUNT: usize = 23;
const RECEIVER_BUTTONS: u8 = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Feature {
    Root,
    Dpi,
    ReportRate,
    SmartShift,
    SmartShiftTunable,
    Lights,
    Onboard,
    Name,
    Controls,
    ThumbWheel,
}

impl Feature {
    fn id(self) -> u16 {
        match self {
            Feature::Root => 0x0000,
            Feature::Dpi => 0x2201,
            Feature::ReportRate => 0x8060,
            Feature::SmartShift => 0x2110,
            Feature::SmartShiftTunable => 0x2111,
            Feature::Lights => 0x8070,
            Feature::Onboard => 0x8100,
            Feature::Name => 0x0005,
            Feature::Controls => 0x1b04,
            Feature::ThumbWheel => 0x2150,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lab {
    pub name: &'static str,
    pub vendor: u16,
    pub product: u16,
    bus: u16,
    answers: bool,
    pub marketing: &'static str,
    features: &'static [Feature],
    controls: &'static [(u16, u8)],
    pub slot: Option<u8>,
    pointer: u8,
}

pub const GAMING: Lab = Lab {
    name: "Logitech Lab G502 HERO",
    vendor: LOGITECH,
    product: 0xc08b,
    bus: BUS_USB,
    answers: true,
    marketing: "Lab G502 HERO",
    features: &[
        Feature::Root,
        Feature::Dpi,
        Feature::ReportRate,
        Feature::Lights,
        Feature::Onboard,
        Feature::Name,
    ],
    controls: &[],
    slot: None,
    pointer: MOUSE,
};
pub const ERGONOMIC: Lab = Lab {
    name: "Logitech Lab MX Master 3S",
    vendor: LOGITECH,
    product: 0xb034,
    bus: BUS_USB,
    answers: true,
    marketing: "Lab MX Master 3S",
    features: &[
        Feature::Root,
        Feature::Dpi,
        Feature::SmartShiftTunable,
        Feature::Name,
        Feature::Controls,
        Feature::ThumbWheel,
    ],
    controls: &[
        (0x50, 0x01),
        (0x51, 0x01),
        (0x52, 0x31),
        (0x53, 0x31),
        (0x56, 0x31),
        (0xc3, 0x31),
        (0xc4, 0x30),
        (0xd7, 0xa0),
    ],
    slot: None,
    pointer: MOUSE,
};
pub const RECEIVER: Lab = Lab {
    name: "Logitech Lab USB Receiver",
    vendor: LOGITECH,
    product: 0xc548,
    bus: BUS_USB,
    answers: true,
    marketing: "Lab MX Anywhere 3S",
    features: &[
        Feature::Root,
        Feature::Dpi,
        Feature::SmartShift,
        Feature::Name,
        Feature::Controls,
    ],
    controls: &[
        (0x50, 0x01),
        (0x51, 0x01),
        (0x52, 0x31),
        (0x53, 0x31),
        (0x56, 0x31),
        (0xc4, 0x30),
    ],
    slot: Some(2),
    pointer: MOUSE,
};
pub const BLUETOOTH: Lab = Lab {
    name: "Lab MX Anywhere 3",
    vendor: LOGITECH,
    product: 0xb0a5,
    bus: BUS_BLUETOOTH,
    answers: true,
    marketing: "Lab MX Anywhere 3 BT",
    features: &[
        Feature::Root,
        Feature::Dpi,
        Feature::SmartShift,
        Feature::Name,
        Feature::Controls,
    ],
    controls: &[
        (0x50, 0x01),
        (0x51, 0x01),
        (0x52, 0x31),
        (0x53, 0x31),
        (0x56, 0x31),
    ],
    slot: None,
    pointer: MOUSE,
};
pub const THREE_BUTTONS: Lab = Lab {
    name: "Logitech Lab Other Receiver",
    vendor: LOGITECH,
    product: 0xc549,
    bus: BUS_USB,
    answers: true,
    marketing: "Lab M185",
    features: &[Feature::Root, Feature::Name, Feature::Controls],
    controls: &[(0x50, 0x01), (0x51, 0x01), (0x52, 0x01)],
    slot: Some(1),
    pointer: MOUSE,
};
pub const OTHER_BRAND: Lab = Lab {
    name: "Lab Other Brand",
    vendor: 0x1532,
    product: 0x0084,
    bus: BUS_USB,
    answers: true,
    marketing: "",
    features: &[Feature::Root],
    controls: &[],
    slot: None,
    pointer: MOUSE,
};
pub const SILENT: Lab = Lab {
    name: "Logitech Lab Quiet Mouse",
    vendor: LOGITECH,
    product: 0xc0a0,
    bus: BUS_USB,
    answers: false,
    marketing: "",
    features: &[],
    controls: &[],
    slot: None,
    pointer: MOUSE,
};
pub const VERTICAL: Lab = Lab {
    name: "Logitech Lab Upright Mouse",
    vendor: LOGITECH,
    product: 0xc0a1,
    bus: BUS_USB,
    answers: true,
    marketing: "Lab MX Vertical",
    features: &[Feature::Root, Feature::Name, Feature::Controls],
    controls: &[
        (0x50, 0x01),
        (0x51, 0x01),
        (0x52, 0x31),
        (0x53, 0x31),
        (0x56, 0x31),
        (0xfd, 0x30),
    ],
    slot: None,
    pointer: MOUSE,
};
pub const BALL: Lab = Lab {
    name: "Logitech Lab Ball Mouse",
    vendor: LOGITECH,
    product: 0xc0a2,
    bus: BUS_USB,
    answers: true,
    marketing: "Lab MX Ergo",
    features: &[Feature::Root, Feature::Name, Feature::Controls],
    controls: &[
        (0x50, 0x01),
        (0x51, 0x01),
        (0x52, 0x31),
        (0x53, 0x31),
        (0x56, 0x31),
        (0x5b, 0x31),
        (0x5d, 0x31),
        (0xed, 0x30),
    ],
    slot: None,
    pointer: TRACKBALL,
};

const DPI_LIST: [u8; 6] = [0x00, 0x64, 0xe0, 0x32, 0x64, 0x00];
const EFFECTS: [u16; 5] = [0, 1, 3, 10, 11];
const EFFECT_PERIOD: u16 = 3000;

#[derive(Clone, Debug, PartialEq)]
pub struct Mouse {
    pub dpi: u16,
    pub report_milliseconds: u8,
    pub wheel: [u8; 2],
    pub effect: u16,
    pub effect_parameters: [u8; 10],
    pub onboard_mode: u8,
    pub writes: usize,
}

impl Default for Mouse {
    fn default() -> Mouse {
        Mouse {
            dpi: 1000,
            report_milliseconds: 1,
            wheel: [2, 16],
            effect: 1,
            effect_parameters: [0; 10],
            onboard_mode: 1,
            writes: 0,
        }
    }
}

impl Mouse {
    fn line(&self) -> String {
        let mut numbers = vec![
            u32::from(self.dpi),
            u32::from(self.report_milliseconds),
            u32::from(self.wheel[0]),
            u32::from(self.wheel[1]),
            u32::from(self.effect),
            u32::from(self.onboard_mode),
            self.writes as u32,
        ];
        numbers.extend(self.effect_parameters.map(u32::from));
        numbers
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn parse(line: &str) -> Option<Mouse> {
        let numbers: Vec<u32> = line
            .split_whitespace()
            .filter_map(|word| word.parse().ok())
            .collect();
        let byte = |at: usize| numbers.get(at).map(|number| *number as u8);
        Some(Mouse {
            dpi: *numbers.first()? as u16,
            report_milliseconds: byte(1)?,
            wheel: [byte(2)?, byte(3)?],
            effect: *numbers.get(4)? as u16,
            onboard_mode: byte(5)?,
            writes: *numbers.get(6)? as usize,
            effect_parameters: std::array::from_fn(|at| byte(7 + at).unwrap_or_default()),
        })
    }
}

impl Lab {
    fn record(&self, folder: &Path) -> PathBuf {
        folder.join(format!("{:04x}", self.product))
    }

    pub fn state(&self, folder: &Path) -> io::Result<Mouse> {
        let line = std::fs::read_to_string(self.record(folder))?;
        Mouse::parse(&line).ok_or_else(|| io::Error::other(format!("{} wrote {line:?}", self.name)))
    }

    pub fn found(&self) -> io::Result<FoundMouse> {
        let started = Instant::now();
        loop {
            let found = config::mice(&config::input_devices())
                .into_iter()
                .find(|mouse| mouse.name.starts_with(self.name));
            if let Some(mouse) = found {
                return Ok(mouse);
            }
            if started.elapsed() > APPEAR {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("{} is not connected", self.name),
                ));
            }
            sleep(APPEAR / 32);
        }
    }

    fn descriptor(&self) -> Vec<u8> {
        let mut mouse = DESCRIPTOR.to_vec();
        match self.slot {
            Some(_) => {
                mouse[BUTTON_MAXIMUM] = RECEIVER_BUTTONS;
                mouse[BUTTON_COUNT] = RECEIVER_BUTTONS;
                [KEYBOARD.as_slice(), &mouse].concat()
            }
            None => mouse,
        }
    }

    pub fn abilities(&self) -> MouseAbilities {
        let has = |feature| self.features.contains(&feature);
        MouseAbilities {
            speed: has(Feature::Dpi),
            report_rate: has(Feature::ReportRate),
            free_spin: has(Feature::SmartShift) || has(Feature::SmartShiftTunable),
            lights: has(Feature::Lights),
        }
    }
}

pub struct Emulated {
    running: Arc<AtomicBool>,
    server: Option<JoinHandle<()>>,
}

impl Emulated {
    pub fn create(lab: Lab, number: usize, folder: &Path) -> io::Result<Emulated> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(UHID)?;
        let mut payload = fixed(lab.name.as_bytes(), 128);
        payload.extend(fixed(format!("mouse-lab/hidpp-{number}").as_bytes(), 64));
        payload.extend(fixed(format!("lab-{number}").as_bytes(), 64));
        let descriptor = lab.descriptor();
        payload.extend((descriptor.len() as u16).to_le_bytes());
        payload.extend(lab.bus.to_le_bytes());
        payload.extend(u32::from(lab.vendor).to_le_bytes());
        payload.extend(u32::from(lab.product).to_le_bytes());
        payload.extend(0u32.to_le_bytes());
        payload.extend(0u32.to_le_bytes());
        payload.extend(descriptor);
        send(&mut file, CREATE2, &payload)?;
        let running = Arc::new(AtomicBool::new(true));
        let server = Server {
            lab,
            file,
            mouse: Mouse::default(),
            record: lab.record(folder),
            running: running.clone(),
        };
        server.keep()?;
        Ok(Emulated {
            running,
            server: Some(spawn(move || server.serve())),
        })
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
    lab: Lab,
    file: File,
    mouse: Mouse,
    record: PathBuf,
    running: Arc<AtomicBool>,
}

impl Server {
    fn keep(&self) -> io::Result<()> {
        std::fs::write(&self.record, self.mouse.line())
    }

    fn serve(mut self) {
        let mut event = vec![0u8; EVENT_SIZE];
        while self.running.load(Ordering::Relaxed) {
            while let Ok(read) = self.file.read(&mut event) {
                if read < 4
                    || u32::from_le_bytes([event[0], event[1], event[2], event[3]]) != OUTPUT
                {
                    continue;
                }
                let size = usize::from(u16::from_le_bytes([
                    event[4 + DATA_SIZE],
                    event[5 + DATA_SIZE],
                ]));
                let request = event[4..4 + size.min(DATA_SIZE)].to_vec();
                if let Some(reply) = self.answer(&request) {
                    let _ = self.keep();
                    let mut payload = (reply.len() as u16).to_le_bytes().to_vec();
                    payload.extend(reply);
                    let _ = send(&mut self.file, INPUT2, &payload);
                }
            }
            self.press_asked();
            sleep(Duration::from_millis(1));
        }
        let _ = send(&mut self.file, DESTROY, &[]);
    }

    fn press_asked(&mut self) {
        let asked = self.record.with_extension("press");
        let Ok(button) = std::fs::read_to_string(&asked) else {
            return;
        };
        let _ = std::fs::remove_file(&asked);
        let Some(held) = button
            .trim()
            .parse::<u32>()
            .ok()
            .and_then(|button| 1u8.checked_shl(button.checked_sub(1)?))
        else {
            return;
        };
        for buttons in [held, 0] {
            let mut report = vec![POINTER_REPORT, buttons];
            report.resize(POINTER_REPORT_SIZE, 0);
            let mut payload = (report.len() as u16).to_le_bytes().to_vec();
            payload.extend(report);
            let _ = send(&mut self.file, INPUT2, &payload);
            sleep(TAP);
        }
    }

    fn answer(&mut self, request: &[u8]) -> Option<Vec<u8>> {
        if !self.lab.answers || request.len() < 7 || request[0] != LONG && request[0] != SHORT {
            return None;
        }
        let (index, asked) = (request[2], request[3]);
        if let Some(slot) = self.lab.slot
            && request[1] != slot
        {
            let code = match request[1] {
                RECEIVER_INDEX => INVALID_SUBID,
                _ => UNKNOWN_DEVICE,
            };
            return Some(vec![SHORT, request[1], OLD_ERROR, index, asked, code, 0]);
        }
        let parameters = &request[4..];
        let mut reply = vec![LONG, request[1], index, asked];
        let feature = self.lab.features.get(usize::from(index)).copied();
        let answered = match feature {
            Some(feature) => answer(feature, asked >> 4, parameters, &self.lab, &mut self.mouse),
            None => Err(INVALID_FEATURE),
        };
        match answered {
            Ok(data) => reply.extend(data),
            Err(code) => reply = vec![LONG, request[1], ERROR, index, asked, code],
        }
        reply.resize(20, 0);
        Some(reply)
    }
}

fn answer(
    feature: Feature,
    function: u8,
    parameters: &[u8],
    lab: &Lab,
    mouse: &mut Mouse,
) -> Result<Vec<u8>, u8> {
    let word = |at: usize| u16::from_be_bytes([parameters[at], parameters[at + 1]]);
    let host = mouse.onboard_mode == 2 || !lab.features.contains(&Feature::Onboard);
    match (feature, function) {
        (Feature::Root, 0) => Ok(vec![
            lab.features
                .iter()
                .position(|known| known.id() == word(0))
                .unwrap_or_default() as u8,
            0,
            0,
        ]),
        (Feature::Root, 1) => Ok(vec![4, 2, parameters[2]]),
        (Feature::Dpi, 0) => Ok(vec![1]),
        (Feature::Dpi, 1) => Ok([&[0], DPI_LIST.as_slice()].concat()),
        (Feature::Dpi, 2) => Ok([vec![0], mouse.dpi.to_be_bytes().to_vec()].concat()),
        (Feature::Dpi, 3) => {
            let dpi = word(1);
            if !(100..=25600).contains(&dpi) || dpi % 50 != 0 {
                return Err(INVALID_ARGUMENT);
            }
            mouse.dpi = dpi;
            mouse.writes += 1;
            Ok(parameters[..3].to_vec())
        }
        (Feature::ReportRate, 0) => Ok(vec![0b1000_1011]),
        (Feature::ReportRate, 1) => Ok(vec![mouse.report_milliseconds]),
        (Feature::ReportRate, 2) if host && [1, 2, 4, 8].contains(&parameters[0]) => {
            mouse.report_milliseconds = parameters[0];
            mouse.writes += 1;
            Ok(Vec::new())
        }
        (Feature::ReportRate, 2) => Err(INVALID_ARGUMENT),
        (Feature::SmartShift, 0) | (Feature::SmartShiftTunable, 1) => {
            Ok(vec![mouse.wheel[0], mouse.wheel[1], 16])
        }
        (Feature::SmartShiftTunable, 0) => Ok(vec![1, 16, 50, 0]),
        (Feature::SmartShift, 1) | (Feature::SmartShiftTunable, 2) => {
            if parameters[0] != 0 {
                mouse.wheel[0] = parameters[0];
            }
            if parameters[1] != 0 {
                mouse.wheel[1] = parameters[1];
            }
            mouse.writes += 1;
            Ok(parameters[..3].to_vec())
        }
        (Feature::Lights, 0) => Ok(vec![1, 0, 0, 0, 0]),
        (Feature::Lights, 1) if parameters[0] == 0 => Ok(vec![0, 0, 1, EFFECTS.len() as u8, 1]),
        (Feature::Lights, 2) => {
            let effect = *EFFECTS
                .get(usize::from(parameters[1]))
                .ok_or(INVALID_ARGUMENT)?;
            let mut info = vec![0, parameters[1]];
            info.extend(effect.to_be_bytes());
            info.extend([0, 0]);
            info.extend(EFFECT_PERIOD.to_be_bytes());
            Ok(info)
        }
        (Feature::Lights, 3) => {
            let effect = *EFFECTS
                .get(usize::from(parameters[1]))
                .ok_or(INVALID_ARGUMENT)?;
            mouse.effect = effect;
            mouse.effect_parameters.copy_from_slice(&parameters[2..12]);
            mouse.writes += 1;
            Ok(parameters[..13].to_vec())
        }
        (Feature::Onboard, 1) if [1, 2].contains(&parameters[0]) => {
            mouse.onboard_mode = parameters[0];
            mouse.writes += 1;
            Ok(Vec::new())
        }
        (Feature::Onboard, 2) => Ok(vec![mouse.onboard_mode]),
        (Feature::Name, 0) => Ok(vec![lab.marketing.len() as u8]),
        (Feature::Name, 1) => Ok(lab
            .marketing
            .as_bytes()
            .iter()
            .skip(usize::from(parameters[0]))
            .take(16)
            .copied()
            .collect()),
        (Feature::Name, 2) => Ok(vec![lab.pointer]),
        (Feature::Controls, 0) => Ok(vec![lab.controls.len() as u8]),
        (Feature::Controls, 1) => {
            let (control, flags) = *lab
                .controls
                .get(usize::from(parameters[0]))
                .ok_or(INVALID_ARGUMENT)?;
            let mut info = control.to_be_bytes().to_vec();
            info.extend([0, 0, flags, 0, 0, 0, 0]);
            Ok(info)
        }
        _ => Err(INVALID_FUNCTION),
    }
}

pub fn expected_free_spin(free_spin: FreeSpin) -> [u8; 2] {
    match free_spin {
        FreeSpin::Fast => [2, 16],
        FreeSpin::Always => [1, 16],
        FreeSpin::Never => [2, 0xff],
    }
}

pub fn effect_of(color: LightColor, effect: LightEffect) -> u16 {
    match (color, effect) {
        (LightColor::Off, _) => 0,
        (LightColor::Multicolor, _) | (_, LightEffect::Wave) => 3,
        (_, LightEffect::Steady) => 1,
        (_, LightEffect::Breathe) => 10,
        (_, LightEffect::OnPress) => 11,
    }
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
