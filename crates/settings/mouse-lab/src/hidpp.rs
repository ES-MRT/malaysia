use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{JoinHandle, sleep, spawn};
use std::time::{Duration, Instant};

use config::{FoundMouse, FreeSpin, LightColor, LightEffect, MouseAbilities, MouseMemory};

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
    ExtendedDpi,
    ReportRate,
    ExtendedReportRate,
    SmartShift,
    SmartShiftTunable,
    Lights,
    Rgb,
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
            Feature::ExtendedDpi => 0x2202,
            Feature::ReportRate => 0x8060,
            Feature::ExtendedReportRate => 0x8061,
            Feature::SmartShift => 0x2110,
            Feature::SmartShiftTunable => 0x2111,
            Feature::Lights => 0x8070,
            Feature::Rgb => 0x8071,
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
    profile_format: u8,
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
    profile_format: 3,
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
    profile_format: 0,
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
    profile_format: 0,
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
    profile_format: 0,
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
    profile_format: 0,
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
    profile_format: 0,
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
    profile_format: 0,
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
    profile_format: 0,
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
    profile_format: 0,
};

pub const NEWER: Lab = Lab {
    name: "Logitech Lab PRO X 2",
    product: 0xc0a3,
    marketing: "Lab PRO X 2",
    features: &[
        Feature::Root,
        Feature::ExtendedDpi,
        Feature::ExtendedReportRate,
        Feature::Onboard,
        Feature::Name,
    ],
    profile_format: 7,
    ..GAMING
};
pub const RGB: Lab = Lab {
    name: "Logitech Lab G502 X PLUS",
    product: 0xc0a4,
    marketing: "Lab G502 X PLUS",
    features: &[
        Feature::Root,
        Feature::Dpi,
        Feature::ReportRate,
        Feature::Rgb,
        Feature::Onboard,
        Feature::Name,
    ],
    profile_format: 6,
    ..GAMING
};

const EXTENDED_DPI_LIST: [u16; 18] = [
    100, 0xe001, 200, 0xe002, 500, 0xe005, 1000, 0xe00a, 2000, 0xe014, 5000, 0xe032, 10000, 0xe064,
    26000, 0xe0c8, 44000, 0,
];
const EXTENDED_DPI_PAGE: usize = 13;
const SEPARATE_Y_AND_LIFT_OFF: u8 = 3;
const BUSY: u8 = 8;
const OUT_OF_RANGE: u8 = 3;
const BUSY_ANSWERS: usize = 1;
const WRITE_CHUNK: u8 = 7;
const FAILING_CHUNK: usize = 5;
pub const SECTOR_SIZE: usize = 256;
const SECTORS: u8 = 16;
const CHUNK: usize = 16;
pub const PROFILE: usize = 1;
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
    pub rate_index: u8,
    pub lift_off: u8,
    pub control: [u8; 2],
    pub profile: u8,
    pub level: u8,
    pub sector_writes: usize,
    pub memory: Vec<Vec<u8>>,
    pub fault: Fault,
    zero_based: bool,
    busy: usize,
    receiving: Option<(usize, Vec<u8>)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Fault {
    #[default]
    None,
    Busy,
    RefusesMidWrite,
    UnpluggedMidWrite,
    KeepsAnotherByte,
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
            rate_index: 3,
            lift_off: 1,
            control: [2, 5],
            profile: 1,
            level: 0,
            sector_writes: 0,
            memory: factory_memory(),
            fault: Fault::None,
            zero_based: false,
            busy: 0,
            receiving: None,
        }
    }
}

fn factory_memory() -> Vec<Vec<u8>> {
    let mut directory = vec![0xff; SECTOR_SIZE];
    directory[..8].copy_from_slice(&[0, 1, 1, 0, 0, 2, 0, 0]);
    let mut profile: Vec<u8> = (0..SECTOR_SIZE).map(|at| at as u8).collect();
    profile[..13].copy_from_slice(&[1, 1, 0, 0x90, 1, 0x20, 3, 0x40, 6, 0x80, 0x0c, 0, 0x19]);
    let mut memory = vec![directory, profile.clone(), profile];
    memory.iter_mut().for_each(|sector| seal(sector));
    memory
}

pub fn seal(sector: &mut [u8]) {
    let end = sector.len() - 2;
    let sum = sector[..end].iter().fold(0xffffu16, |sum, byte| {
        let mut mixed = sum.rotate_left(8) ^ u16::from(*byte);
        mixed ^= (mixed & 0xff) >> 4;
        mixed ^= mixed << 12;
        mixed ^ (mixed & 0xff) << 5
    });
    sector[end..].copy_from_slice(&sum.to_be_bytes());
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
        numbers.extend([
            u32::from(self.rate_index),
            u32::from(self.lift_off),
            u32::from(self.control[0]),
            u32::from(self.control[1]),
            u32::from(self.profile),
            u32::from(self.level),
            self.sector_writes as u32,
        ]);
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
            rate_index: byte(17)?,
            lift_off: byte(18)?,
            control: [byte(19)?, byte(20)?],
            profile: byte(21)?,
            level: byte(22)?,
            sector_writes: *numbers.get(23)? as usize,
            ..Mouse::default()
        })
    }
}

impl Lab {
    fn record(&self, folder: &Path) -> PathBuf {
        folder.join(format!("{:04x}", self.product))
    }

    pub fn state(&self, folder: &Path) -> io::Result<Mouse> {
        let line = std::fs::read_to_string(self.record(folder))?;
        let memory = std::fs::read(self.record(folder).with_extension("memory"))?;
        Mouse::parse(&line)
            .map(|mouse| Mouse {
                memory: memory.chunks(SECTOR_SIZE).map(<[u8]>::to_vec).collect(),
                ..mouse
            })
            .ok_or_else(|| io::Error::other(format!("{} wrote {line:?}", self.name)))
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
            levels: match has(Feature::Dpi) || has(Feature::ExtendedDpi) {
                true => 5,
                false => 0,
            },
            report_rates: match has(Feature::ExtendedReportRate) {
                true => vec![125, 250, 500, 1000, 2000, 4000, 8000],
                false if has(Feature::ReportRate) => vec![125, 250, 500, 1000],
                false => Vec::new(),
            },
            free_spin: has(Feature::SmartShift) || has(Feature::SmartShiftTunable),
            lights: has(Feature::Lights) || has(Feature::Rgb),
            memory: match self.profile_format {
                1..=5 => MouseMemory::IfChosen,
                _ => MouseMemory::Closed,
            },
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
            file,
            simulated: Simulated::new(lab),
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

pub struct Simulated {
    lab: Lab,
    pub mouse: Mouse,
}

struct Server {
    file: File,
    simulated: Simulated,
    record: PathBuf,
    running: Arc<AtomicBool>,
}

impl Server {
    fn keep(&self) -> io::Result<()> {
        std::fs::write(
            self.record.with_extension("memory"),
            self.simulated.mouse.memory.concat(),
        )?;
        std::fs::write(&self.record, self.simulated.mouse.line())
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
                if let Some(reply) = self.simulated.answer(&request) {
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
}

impl Simulated {
    pub fn new(lab: Lab) -> Simulated {
        Simulated {
            lab,
            mouse: Mouse::default(),
        }
    }

    pub fn answer(&mut self, request: &[u8]) -> Option<Vec<u8>> {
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
        if self.mouse.fault == Fault::Busy
            && asked >> 4 == WRITE_CHUNK
            && self.lab.features.get(usize::from(index)) == Some(&Feature::Onboard)
        {
            self.mouse.busy = (self.mouse.busy + 1) % (BUSY_ANSWERS + 1);
            if self.mouse.busy != 0 {
                let mut reply = vec![LONG, request[1], ERROR, index, asked, BUSY];
                reply.resize(20, 0);
                return Some(reply);
            }
        }
        if self.mouse.fault == Fault::UnpluggedMidWrite
            && self
                .mouse
                .receiving
                .as_ref()
                .is_some_and(|(_, data)| data.len() >= FAILING_CHUNK * CHUNK)
        {
            return None;
        }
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
        (Feature::ExtendedDpi, 1) => Ok(vec![0, 5, SEPARATE_Y_AND_LIFT_OFF]),
        (Feature::ExtendedDpi, 2) => {
            let listed: Vec<u8> = EXTENDED_DPI_LIST
                .iter()
                .flat_map(|word| word.to_be_bytes())
                .skip(usize::from(parameters[2]) * EXTENDED_DPI_PAGE)
                .take(EXTENDED_DPI_PAGE)
                .collect();
            Ok([&parameters[..3], &listed].concat())
        }
        (Feature::ExtendedDpi, 5) => {
            let [high, low] = mouse.dpi.to_be_bytes();
            Ok(vec![0, high, low, 3, 32, high, low, 3, 32, mouse.lift_off])
        }
        (Feature::ExtendedDpi, 6) => {
            if !host || word(1) != word(3) || !(100..=44000).contains(&word(1)) {
                return Err(INVALID_ARGUMENT);
            }
            mouse.dpi = word(1);
            mouse.lift_off = parameters[5];
            mouse.writes += 1;
            Ok(parameters[..6].to_vec())
        }
        (Feature::ExtendedReportRate, 1) => Ok(vec![0, 0b0111_1111]),
        (Feature::ExtendedReportRate, 3) if host && parameters[0] <= 6 => {
            mouse.rate_index = parameters[0];
            mouse.writes += 1;
            Ok(Vec::new())
        }
        (Feature::ExtendedReportRate, 3) => Err(INVALID_ARGUMENT),
        (Feature::Rgb, 0) => match parameters[..2] {
            [0xff, 0xff] => Ok(vec![0xff, 0xff, 1]),
            [0, 0xff] => Ok(vec![0, 0xff, 0, 1, EFFECTS.len() as u8]),
            [0, index] => {
                let effect = *EFFECTS.get(usize::from(index)).ok_or(INVALID_ARGUMENT)?;
                let mut info = vec![0, index];
                info.extend(effect.to_be_bytes());
                info.extend([0, 0]);
                info.extend(EFFECT_PERIOD.to_be_bytes());
                Ok(info)
            }
            _ => Err(INVALID_ARGUMENT),
        },
        (Feature::Rgb, 1) => {
            if mouse.control[0] & 1 == 0 || parameters[12] != 1 {
                return Err(INVALID_ARGUMENT);
            }
            mouse.effect = *EFFECTS
                .get(usize::from(parameters[1]))
                .ok_or(INVALID_ARGUMENT)?;
            mouse.effect_parameters.copy_from_slice(&parameters[2..12]);
            mouse.writes += 1;
            Ok(parameters[..13].to_vec())
        }
        (Feature::Rgb, 5) => {
            if parameters[0] == 1 {
                mouse.control = [parameters[1], parameters[2]];
            }
            Ok(vec![parameters[0], mouse.control[0], mouse.control[1]])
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
        (Feature::Onboard, 0) => {
            let [high, low] = (SECTOR_SIZE as u16).to_be_bytes();
            Ok(vec![
                1,
                lab.profile_format,
                1,
                2,
                1,
                11,
                SECTORS,
                high,
                low,
                0,
                0,
            ])
        }
        (Feature::Onboard, 3) => {
            let entry = 4 * usize::from(parameters[1].wrapping_sub(1));
            match mouse.memory[0].get(entry + 2) {
                Some(1) => {
                    mouse.profile = parameters[1];
                    Ok(Vec::new())
                }
                _ => Err(INVALID_ARGUMENT),
            }
        }
        (Feature::Onboard, 4) => Ok(vec![0, mouse.profile - u8::from(mouse.zero_based)]),
        (Feature::Onboard, 5) => {
            let at = usize::from(word(2));
            let sector = mouse
                .memory
                .get(usize::from(word(0)))
                .ok_or(INVALID_ARGUMENT)?;
            sector
                .get(at..at + CHUNK)
                .map(<[u8]>::to_vec)
                .ok_or(OUT_OF_RANGE)
        }
        (Feature::Onboard, 6)
            if mouse.onboard_mode == 1
                && (1..mouse.memory.len()).contains(&usize::from(word(0)))
                && usize::from(word(4)) == SECTOR_SIZE =>
        {
            mouse.receiving = Some((usize::from(word(0)), Vec::new()));
            Ok(Vec::new())
        }
        (Feature::Onboard, 7) => {
            let refuses = mouse.fault == Fault::RefusesMidWrite;
            let (_, data) = mouse.receiving.as_mut().ok_or(INVALID_ARGUMENT)?;
            if refuses && data.len() >= FAILING_CHUNK * CHUNK {
                return Err(INVALID_ARGUMENT);
            }
            data.extend(&parameters[..CHUNK]);
            Ok(Vec::new())
        }
        (Feature::Onboard, 8) => {
            let (sector, mut data) = mouse.receiving.take().ok_or(INVALID_ARGUMENT)?;
            if data.len() < SECTOR_SIZE {
                return Err(INVALID_ARGUMENT);
            }
            data.truncate(SECTOR_SIZE);
            if mouse.fault == Fault::KeepsAnotherByte {
                data[40] ^= 1;
                seal(&mut data);
            }
            mouse.memory[sector] = data;
            mouse.sector_writes += 1;
            Ok(Vec::new())
        }
        (Feature::Onboard, 12) => {
            mouse.level = parameters[0];
            Ok(Vec::new())
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    use std::os::fd::FromRawFd;
    use std::sync::{LazyLock, Mutex};

    use config::{Look, MouseLink, MouseModel, StoredValue, Wanted};

    static STATE: LazyLock<PathBuf> = LazyLock::new(|| {
        let folder = std::env::temp_dir().join(format!("mouse-lab-state-{}", std::process::id()));
        unsafe { std::env::set_var("XDG_STATE_HOME", &folder) };
        folder
    });

    fn plugged(lab: Lab, mouse: Mouse) -> (MouseLink, Arc<Mutex<Simulated>>) {
        let mut ends = [0; 2];
        let made =
            unsafe { libc::socketpair(libc::AF_UNIX, libc::SOCK_SEQPACKET, 0, ends.as_mut_ptr()) };
        assert_eq!(made, 0);
        let [host, mut device] = ends.map(|end| unsafe { File::from_raw_fd(end) });
        let simulated = Arc::new(Mutex::new(Simulated { lab, mouse }));
        let own = simulated.clone();
        spawn(move || {
            let mut request = [0; 20];
            while device.read(&mut request).is_ok_and(|read| read > 0) {
                let reply = own.lock().unwrap().answer(&request);
                if let Some(reply) = reply {
                    device.write_all(&reply).unwrap();
                } else if own.lock().unwrap().mouse.fault == Fault::UnpluggedMidWrite {
                    return;
                }
            }
        });
        (MouseLink::over(host), simulated)
    }

    fn named(product: u16) -> (FoundMouse, PathBuf) {
        let mouse = FoundMouse {
            vendor: LOGITECH,
            product,
            ..FoundMouse::default()
        };
        let kept = STATE.join(format!("malaysia/mouse/046d-{product:04x}.profile"));
        (mouse, kept)
    }

    fn wanted() -> Wanted {
        Wanted {
            levels: vec![450, 1200, 2400],
            level: 2,
            report_rate: Some(500),
            ..Wanted::default()
        }
    }

    fn applied(link: &mut MouseLink, chosen: &str) {
        let chosen: StoredValue = chosen.parse().unwrap();
        let model: MouseModel = chosen.clone().try_into().unwrap();
        let look = Look::of(&model, [9, 8, 7], true);
        link.apply(&model, chosen.as_table().unwrap(), look, false);
    }

    #[test]
    fn a_mouse_says_what_it_can_do_with_the_old_and_the_newer_features() {
        for lab in [GAMING, ERGONOMIC, NEWER, RGB] {
            let (mut link, _) = plugged(lab, Mouse::default());
            assert_eq!(link.abilities(), lab.abilities(), "{}", lab.name);
        }
    }

    #[test]
    fn a_newer_mouse_takes_speed_and_rate_in_host_mode_and_keeps_its_lift_off_distance() {
        let (mut link, simulated) = plugged(NEWER, Mouse::default());
        applied(
            &mut link,
            "{ speed-levels = [800, 4333], report-rate = 4000 }",
        );
        let mouse = &simulated.lock().unwrap().mouse;
        assert_eq!((mouse.dpi, mouse.rate_index), (4340, 5));
        assert_eq!((mouse.lift_off, mouse.onboard_mode), (1, 2));
        assert_eq!(mouse.sector_writes, 0);
    }

    #[test]
    fn rgb_lights_are_taken_over_without_the_mouse_losing_its_power_management() {
        let (mut link, simulated) = plugged(RGB, Mouse::default());
        applied(
            &mut link,
            "{ light-effect = \"breathe\", light-brightness = 0.5 }",
        );
        let mouse = &simulated.lock().unwrap().mouse;
        assert_eq!((mouse.effect, mouse.control), (10, [3, 5]));
        assert_eq!(
            mouse.effect_parameters,
            [9, 8, 7, 0x0b, 0xb8, 0, 50, 0, 0, 0]
        );
    }

    #[test]
    fn a_save_writes_one_sector_once_and_put_back_restores_every_byte() {
        let (mut link, simulated) = plugged(
            GAMING,
            Mouse {
                onboard_mode: 2,
                fault: Fault::Busy,
                ..Mouse::default()
            },
        );
        let (mouse, kept) = named(1);
        link.save(&mouse, &wanted()).unwrap();
        link.save(&mouse, &wanted()).unwrap();
        let factory = factory_memory();
        {
            let now = &simulated.lock().unwrap().mouse;
            let profile = &now.memory[PROFILE];
            assert_eq!(
                profile[..13],
                [2, 2, 0, 0xc2, 1, 0xb0, 4, 0x60, 9, 0, 0, 0, 0]
            );
            assert_eq!(profile[13..254], factory[PROFILE][13..254]);
            assert_eq!((&now.memory[0], &now.memory[2]), (&factory[0], &factory[2]));
            assert_eq!((now.sector_writes, now.level, now.onboard_mode), (1, 2, 1));
        }
        let old = std::fs::read(&kept).unwrap();
        assert_eq!(old, [&[0, 1], factory[PROFILE].as_slice()].concat());
        link.put_back(1, &old[2..]).unwrap();
        assert_eq!(simulated.lock().unwrap().mouse.memory, factory);
        assert!(link.put_back(2, &old[2..]).is_err());
        assert!(link.put_back(1, &old[..256]).is_err());
    }

    #[test]
    fn the_profile_in_use_is_found_whether_the_mouse_counts_from_zero_or_one() {
        for (product, zero_based) in [(2, false), (3, true)] {
            let mut memory = factory_memory();
            memory[0][6] = 1;
            seal(&mut memory[0]);
            let (mut link, simulated) = plugged(
                GAMING,
                Mouse {
                    profile: 2,
                    zero_based,
                    memory,
                    ..Mouse::default()
                },
            );
            link.save(&named(product).0, &wanted()).unwrap();
            let now = &simulated.lock().unwrap().mouse;
            assert_eq!((now.profile, now.memory[2][0]), (2, 2));
            assert_eq!(now.memory[1], factory_memory()[1]);
        }
    }

    #[test]
    fn a_mouse_with_an_unknown_format_a_wrong_checksum_or_only_fixed_profiles_is_never_written() {
        let mut spoiled = factory_memory();
        spoiled[PROFILE][100] ^= 1;
        let mut fixed_only = factory_memory();
        fixed_only[0][..4].copy_from_slice(&[1, 1, 1, 0]);
        seal(&mut fixed_only[0]);
        for (product, lab, memory) in [
            (4, NEWER, factory_memory()),
            (5, GAMING, spoiled),
            (6, GAMING, fixed_only),
        ] {
            let (mut link, simulated) = plugged(
                lab,
                Mouse {
                    memory: memory.clone(),
                    ..Mouse::default()
                },
            );
            let (mouse, kept) = named(product);
            assert!(link.save(&mouse, &wanted()).is_err());
            let now = &simulated.lock().unwrap().mouse;
            assert_eq!((now.sector_writes, &now.memory), (0, &memory));
            assert!(!kept.exists());
        }
    }

    #[test]
    fn a_write_that_stops_halfway_or_reads_back_different_fails_with_the_old_profile_kept() {
        for (product, fault) in [
            (7, Fault::RefusesMidWrite),
            (8, Fault::UnpluggedMidWrite),
            (9, Fault::KeepsAnotherByte),
        ] {
            let (mut link, _) = plugged(
                GAMING,
                Mouse {
                    fault,
                    ..Mouse::default()
                },
            );
            let (mouse, kept) = named(product);
            assert!(link.save(&mouse, &wanted()).is_err());
            assert_eq!(std::fs::read(kept).unwrap()[2..], factory_memory()[PROFILE]);
        }
    }
}
