mod check;
mod hidpp;
mod ratbag;

use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread::sleep;
use std::time::Duration;

use gamepads::evdev::{AbsInfo, EV_ABS, EV_KEY, EV_REL, EV_SYN, Event, Id};
use gamepads::uinput::{Blueprint, Virtual};

const VENDOR: u16 = 0x1209;
const BUS_USB: u16 = 0x03;
const BUS_BLUETOOTH: u16 = 0x05;
const REL_X: u16 = 0x00;
const REL_Y: u16 = 0x01;
const REL_HWHEEL: u16 = 0x06;
const REL_WHEEL: u16 = 0x08;
const REL_WHEEL_HI_RES: u16 = 0x0b;
const REL_HWHEEL_HI_RES: u16 = 0x0c;
const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const TABLET_MAX: i32 = 32767;
const NOTCH: i32 = 120;
const TAP: Duration = Duration::from_millis(20);
const DRAG_STEPS: i32 = 12;
const SCREEN: (f64, f64) = (1280.0, 800.0);
const POINTER: [u16; 2] = [REL_X, REL_Y];
const WHEELS: [u16; 4] = [REL_WHEEL, REL_HWHEEL, REL_WHEEL_HI_RES, REL_HWHEEL_HI_RES];
const FIRST_SIDE_KEY: u16 = 2;
const SIDE_KEYS: u16 = 12;
const BUTTONS: [(&str, u16); 8] = [
    ("left", 0x110),
    ("right", 0x111),
    ("middle", 0x112),
    ("side", 0x113),
    ("extra", 0x114),
    ("forward", 0x115),
    ("back", 0x116),
    ("task", 0x117),
];
const NAMED_KEYS: [(&str, u16); 15] = [
    ("ctrl", 29),
    ("control", 29),
    ("shift", 42),
    ("alt", 56),
    ("option", 56),
    ("super", 125),
    ("meta", 125),
    ("cmd", 125),
    ("enter", 28),
    ("return", 28),
    ("tab", 15),
    ("backspace", 14),
    ("delete", 111),
    ("escape", 1),
    ("esc", 1),
];
const SHIFT: u16 = 42;
const ROWS: [(u16, &str, &str); 4] = [
    (2, "1234567890-=", "!@#$%^&*()_+"),
    (16, "qwertyuiop[]", "QWERTYUIOP{}"),
    (30, "asdfghjkl;'`", "ASDFGHJKL:\"~"),
    (43, "\\zxcvbnm,./", "|ZXCVBNM<>?"),
];
const USAGE: &str = "mouse-lab hold [--screen WIDTHxHEIGHT]
mouse-lab press|down|up DEVICE BUTTON
mouse-lab move DEVICE DX DY
mouse-lab scroll DEVICE NOTCHES [sideways|SIDEWAYS_NOTCHES]   positive is up or right
mouse-lab to|click|right-click X Y
mouse-lab drag X1 Y1 X2 Y2
mouse-lab type TEXT
mouse-lab keys COMBO
mouse-lab hidpp-hold SECONDS FOLDER   simulated Logitech mice through /dev/uhid answer HID++, write what reaches them in FOLDER and press the button a PRODUCT.press file there names
mouse-lab hidpp-check FOLDER   while hidpp-hold runs, stores mouse settings and checks what reached them
mouse-lab ratbag-hold SECONDS   a stand-in of ratbagd with a 1038:1830 mouse on the system bus; prints what the mouse was left with
mouse-lab ratbag-check   on a private system bus, with a 1038:1830 mouse in /proc/bus/input/devices, checks what reaches that stand-in
devices: three plain five task mmo tablet keyboard
buttons: left right middle side extra forward back task, a code such as 0x100, key1..key12 on mmo, a key name on keyboard";

struct Model {
    device: &'static str,
    name: &'static str,
    bus: u16,
    product: u16,
    phys: &'static str,
    keys: Vec<u16>,
    relative: Vec<u16>,
    axes: Vec<(u16, AbsInfo)>,
}

fn models() -> Vec<Model> {
    let buttons = |last: u16| (0x110..=last).collect::<Vec<u16>>();
    let pointer = |wheels: &[u16]| [POINTER.as_slice(), wheels].concat();
    let tablet = AbsInfo::range(0, TABLET_MAX);
    vec![
        Model {
            device: "three",
            name: "Lab Three-Button Mouse",
            bus: BUS_USB,
            product: 1,
            phys: "usb-mouse-lab-1/input0",
            keys: buttons(0x112),
            relative: pointer(&[REL_WHEEL]),
            axes: Vec::new(),
        },
        Model {
            device: "plain",
            name: "Lab USB Mouse",
            bus: BUS_USB,
            product: 7,
            phys: "usb-mouse-lab-7/input0",
            keys: [buttons(0x112), vec![0x117, 0x100]].concat(),
            relative: pointer(&WHEELS),
            axes: Vec::new(),
        },
        Model {
            device: "five",
            name: "Lab Five-Button Mouse",
            bus: BUS_USB,
            product: 2,
            phys: "usb-mouse-lab-2/input0",
            keys: buttons(0x114),
            relative: pointer(&WHEELS),
            axes: Vec::new(),
        },
        Model {
            device: "task",
            name: "Lab MX Master Task Mouse",
            bus: BUS_BLUETOOTH,
            product: 3,
            phys: "",
            keys: [buttons(0x117), vec![0x100, 0x101, 0x102]].concat(),
            relative: pointer(&WHEELS),
            axes: Vec::new(),
        },
        Model {
            device: "mmo",
            name: "Lab MMO Mouse",
            bus: BUS_USB,
            product: 4,
            phys: "usb-mouse-lab-4/input0",
            keys: buttons(0x114),
            relative: pointer(&[REL_WHEEL]),
            axes: Vec::new(),
        },
        Model {
            device: "mmo-keys",
            name: "Lab MMO Mouse Keyboard",
            bus: BUS_USB,
            product: 4,
            phys: "usb-mouse-lab-4/input1",
            keys: (1..=88).collect(),
            relative: Vec::new(),
            axes: Vec::new(),
        },
        Model {
            device: "tablet",
            name: "Lab Tablet",
            bus: BUS_USB,
            product: 5,
            phys: "usb-mouse-lab-5/input0",
            keys: buttons(0x112),
            relative: vec![REL_WHEEL, REL_HWHEEL],
            axes: vec![(ABS_X, tablet), (ABS_Y, tablet)],
        },
        Model {
            device: "keyboard",
            name: "Lab Keyboard",
            bus: BUS_USB,
            product: 6,
            phys: "usb-mouse-lab-6/input0",
            keys: (1..=127).collect(),
            relative: Vec::new(),
            axes: Vec::new(),
        },
    ]
}

struct Desk {
    devices: Vec<(&'static str, Virtual)>,
    screen: (f64, f64),
}

impl Desk {
    fn create(screen: (f64, f64)) -> io::Result<Desk> {
        let devices = models()
            .into_iter()
            .map(|model| {
                let blueprint = Blueprint {
                    name: model.name.to_owned(),
                    id: Id {
                        bus: model.bus,
                        vendor: VENDOR,
                        product: model.product,
                        version: 1,
                    },
                    phys: model.phys.to_owned(),
                    keys: model.keys,
                    axes: model.axes,
                    relative: model.relative,
                    effects: Vec::new(),
                    properties: Vec::new(),
                };
                Virtual::create(&blueprint).map(|device| (model.device, device))
            })
            .collect::<io::Result<_>>()?;
        Ok(Desk { devices, screen })
    }

    fn device(&self, name: &str) -> Result<&Virtual, String> {
        self.devices
            .iter()
            .find(|(own, _)| *own == name)
            .map(|(_, device)| device)
            .ok_or_else(|| format!("no device {name}"))
    }

    fn send(&self, name: &str, events: &[Event]) -> Result<(), String> {
        let mut framed = events.to_vec();
        framed.push(Event::new(EV_SYN, 0, 0));
        self.device(name)?
            .emit(&framed)
            .map_err(|error| error.to_string())
    }

    fn key(&self, name: &str, code: u16, held: bool) -> Result<(), String> {
        self.send(name, &[Event::new(EV_KEY, code, i32::from(held))])?;
        sleep(TAP);
        Ok(())
    }

    fn run(&self, line: &str) -> Result<(), String> {
        let (verb, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        let words: Vec<&str> = rest.split_whitespace().collect();
        let number = |index: usize| -> Result<f64, String> {
            words
                .get(index)
                .ok_or("missing number")?
                .parse::<f64>()
                .map_err(|error| error.to_string())
        };
        match (verb, words.as_slice()) {
            ("press" | "down" | "up", [device, button]) => {
                let (target, code) = button_of(device, button)?;
                if verb != "up" {
                    self.key(target, code, true)?;
                }
                if verb != "down" {
                    self.key(target, code, false)?;
                }
                Ok(())
            }
            ("move", [device, ..]) => self.send(
                device,
                &[
                    Event::new(EV_REL, REL_X, number(1)? as i32),
                    Event::new(EV_REL, REL_Y, number(2)? as i32),
                ],
            ),
            ("scroll", [device, ..]) => {
                let notches = number(1)? as i32;
                let (notches, sideways) = match words.get(2) {
                    None => (notches, 0),
                    Some(&"sideways") => (0, notches),
                    Some(_) => (notches, number(2)? as i32),
                };
                self.send(
                    device,
                    &[
                        Event::new(EV_REL, REL_WHEEL, notches),
                        Event::new(EV_REL, REL_WHEEL_HI_RES, notches * NOTCH),
                        Event::new(EV_REL, REL_HWHEEL, sideways),
                        Event::new(EV_REL, REL_HWHEEL_HI_RES, sideways * NOTCH),
                    ],
                )
            }
            ("to", [_, _]) => self.send("tablet", &self.at(number(0)?, number(1)?)),
            ("click" | "right-click", [_, _]) => {
                self.send("tablet", &self.at(number(0)?, number(1)?))?;
                let button = if verb == "click" { 0x110 } else { 0x111 };
                self.key("tablet", button, true)?;
                self.key("tablet", button, false)
            }
            ("drag", [_, _, _, _]) => {
                let (from, to) = ((number(0)?, number(1)?), (number(2)?, number(3)?));
                self.send("tablet", &self.at(from.0, from.1))?;
                self.key("tablet", 0x110, true)?;
                for step in 1..=DRAG_STEPS {
                    let part = f64::from(step) / f64::from(DRAG_STEPS);
                    let point = (
                        from.0 + (to.0 - from.0) * part,
                        from.1 + (to.1 - from.1) * part,
                    );
                    self.send("tablet", &self.at(point.0, point.1))?;
                    sleep(TAP);
                }
                self.key("tablet", 0x110, false)
            }
            ("type", _) => {
                for letter in rest.chars() {
                    let (code, shifted) =
                        stroke(letter).ok_or_else(|| format!("cannot type {letter:?}"))?;
                    if shifted {
                        self.key("keyboard", SHIFT, true)?;
                    }
                    self.key("keyboard", code, true)?;
                    self.key("keyboard", code, false)?;
                    if shifted {
                        self.key("keyboard", SHIFT, false)?;
                    }
                }
                Ok(())
            }
            ("keys", [combo]) => {
                let codes = combo
                    .split('+')
                    .map(|name| key_code(name).ok_or_else(|| format!("no key {name}")))
                    .collect::<Result<Vec<u16>, String>>()?;
                for code in &codes {
                    self.key("keyboard", *code, true)?;
                }
                for code in codes.iter().rev() {
                    self.key("keyboard", *code, false)?;
                }
                Ok(())
            }
            _ => Err(format!("cannot read {line:?}\n{USAGE}")),
        }
    }

    fn at(&self, x: f64, y: f64) -> [Event; 2] {
        [
            Event::new(EV_ABS, ABS_X, tablet_value(x, self.screen.0)),
            Event::new(EV_ABS, ABS_Y, tablet_value(y, self.screen.1)),
        ]
    }
}

fn tablet_value(pixel: f64, size: f64) -> i32 {
    (pixel * f64::from(TABLET_MAX + 1) / size)
        .round()
        .clamp(0.0, f64::from(TABLET_MAX)) as i32
}

fn stroke(letter: char) -> Option<(u16, bool)> {
    match letter {
        ' ' => Some((57, false)),
        '\n' => Some((28, false)),
        '\t' => Some((15, false)),
        _ => ROWS.iter().find_map(|(first, plain, shifted)| {
            let at = |row: &str| row.chars().position(|own| own == letter);
            at(plain)
                .map(|index| (first + index as u16, false))
                .or_else(|| at(shifted).map(|index| (first + index as u16, true)))
        }),
    }
}

fn key_code(name: &str) -> Option<u16> {
    let lower = name.to_lowercase();
    let mut letters = lower.chars();
    let single = letters.next().filter(|_| letters.next().is_none());
    NAMED_KEYS
        .iter()
        .find(|(own, _)| *own == lower)
        .map(|(_, code)| *code)
        .or_else(|| gamepads::keys::of_name(&lower))
        .or_else(|| single.and_then(stroke).map(|(code, _)| code))
}

fn button_of<'a>(device: &'a str, button: &str) -> Result<(&'a str, u16), String> {
    let side_key = button
        .strip_prefix("key")
        .and_then(|number| number.parse::<u16>().ok())
        .filter(|number| (1..=SIDE_KEYS).contains(number));
    let code = match (device, side_key) {
        ("keyboard", _) => key_code(button),
        ("mmo", Some(number)) => return Ok(("mmo-keys", FIRST_SIDE_KEY + number - 1)),
        _ => BUTTONS
            .iter()
            .find(|(own, _)| *own == button)
            .map(|(_, code)| *code)
            .or_else(|| match button.strip_prefix("0x") {
                Some(hex) => u16::from_str_radix(hex, 16).ok(),
                None => button.parse().ok(),
            }),
    };
    code.map(|code| (device, code))
        .ok_or_else(|| format!("no button {button} on {device}"))
}

fn socket() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map_or_else(
            || PathBuf::from("/tmp"),
            |dir| PathBuf::from(dir).join("malaysia"),
        )
        .join("mouse-lab.sock")
}

fn hold(screen: (f64, f64)) -> io::Result<()> {
    let desk = Desk::create(screen)?;
    for (name, device) in &desk.devices {
        println!("{name} is {}", device.sysname()?);
    }
    let path = socket();
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    println!("listening on {}", path.display());
    for stream in listener.incoming() {
        let mut stream = stream?;
        for line in BufReader::new(stream.try_clone()?).lines() {
            let reply = match desk.run(&line?) {
                Ok(()) => "ok".to_owned(),
                Err(error) => format!("error: {error}"),
            };
            writeln!(stream, "{reply}")?;
        }
    }
    Ok(())
}

fn ask(line: &str) -> io::Result<String> {
    let mut stream = UnixStream::connect(socket())?;
    writeln!(stream, "{line}")?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    Ok(reply.trim().to_owned())
}

fn screen_of(args: &[String]) -> Option<(f64, f64)> {
    match args {
        [] => Some(SCREEN),
        [flag, size] if flag == "--screen" => {
            let (width, height) = size.split_once('x')?;
            Some((width.parse().ok()?, height.parse().ok()?))
        }
        _ => None,
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match args.split_first() {
        None => Err(USAGE.to_owned()),
        Some((verb, [])) if verb == "ratbag-check" => ratbag::check(),
        Some((verb, [seconds])) if verb == "ratbag-hold" => match seconds.parse() {
            Ok(seconds) => ratbag::hold(seconds),
            Err(_) => Err(USAGE.to_owned()),
        },
        Some((verb, [folder])) if verb == "hidpp-check" => check::check(Path::new(folder)),
        Some((verb, [seconds, folder])) if verb == "hidpp-hold" => match seconds.parse() {
            Ok(seconds) => check::hold(seconds, Path::new(folder)),
            Err(_) => Err(USAGE.to_owned()),
        },
        Some((verb, rest)) if verb == "hold" => match screen_of(rest) {
            Some(screen) => hold(screen).map_err(|error| error.to_string()),
            None => Err(USAGE.to_owned()),
        },
        Some(_) => match ask(&args.join(" ")) {
            Ok(reply) if reply == "ok" => Ok(()),
            Ok(reply) => Err(reply),
            Err(error) => Err(format!("{error} (is mouse-lab hold running?)")),
        },
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("mouse-lab: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_pixel_becomes_the_tablet_value_libinput_maps_back_to_it() {
        assert_eq!(tablet_value(0.0, 1280.0), 0);
        assert_eq!(tablet_value(640.0, 1280.0), 16384);
        assert_eq!(tablet_value(1280.0, 1280.0), TABLET_MAX);
        assert_eq!((16384.0 * 1280.0 / 32768.0f64).round(), 640.0);
    }

    #[test]
    fn text_and_combos_turn_into_us_keys_with_shift_only_where_the_letter_needs_it() {
        assert_eq!(stroke('a'), Some((30, false)));
        assert_eq!(stroke('A'), Some((30, true)));
        assert_eq!(stroke('?'), Some((53, true)));
        assert_eq!(stroke('ñ'), None);
        assert_eq!(key_code("super"), Some(125));
        assert_eq!(key_code("3"), Some(4));
        assert_eq!(key_code("F5"), Some(63));
        assert_eq!(button_of("mmo", "key12"), Ok(("mmo-keys", 13)));
        assert_eq!(button_of("task", "0x101"), Ok(("task", 0x101)));
    }
}
