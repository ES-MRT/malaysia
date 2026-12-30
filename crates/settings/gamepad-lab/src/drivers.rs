use std::io;
use std::time::{Duration, Instant};

use config::{Adaptive, Device, HomeLight, LightBar, PlayerLight, Profile};
use gamepads::battery::battery;
use gamepads::dualsense;
use gamepads::lights::{DUALSENSE_PLAYERS, color, light};

use crate::measure::Report;
use crate::uhid::{Emulated, Hid};

const CHARGE: u8 = 5;
const SHOWN: [(LightBar, PlayerLight, HomeLight, Option<usize>); 3] = [
    (LightBar::Pink, PlayerLight::One, HomeLight::Dim, Some(0)),
    (LightBar::Green, PlayerLight::Three, HomeLight::On, Some(2)),
    (LightBar::Off, PlayerLight::Off, HomeLight::Off, None),
];
const NINTENDO_PLAYERS: u8 = 0x30;
const NINTENDO_HOME: u8 = 0x38;
const NINTENDO_HOME_MOST: u8 = 15;
const HAPTICS: f32 = 0.5;
const LIGHTS_WAIT: Duration = Duration::from_secs(8);

pub fn through_drivers(hid: Hid, number: usize) -> io::Result<Report> {
    if hid == Hid::XboxBluetooth {
        return crate::xbox::through_driver(hid, number);
    }
    let emulated = Emulated::create(hid, number, CHARGE)?;
    let controller = emulated.controller()?;
    let mut report = Report::default();
    report.check(
        controller.kind == hid.kind(),
        format!(
            "the kernel binds its own driver and Malaysia reads {:?}",
            controller.kind
        ),
    );
    let charge = battery(&controller);
    report.check(
        charge
            .is_some_and(|charge| charge.percentage == hid.percentage(CHARGE) && !charge.charging),
        format!("the battery the controller reports reads {charge:?} from power_supply"),
    );
    let leds: Vec<String> =
        std::fs::read_dir(format!("/sys{}/device/leds", controller.main.sysfs))?
            .flatten()
            .map(|led| led.file_name().to_string_lossy().into_owned())
            .collect();
    report.check(
        !leds.is_empty(),
        format!("the driver offers its lights: {}", leds.join(", ")),
    );
    let outputs = emulated.take_outputs();
    report.check(
        !outputs.is_empty(),
        format!(
            "the driver writes to it: {} output reports since it bound",
            outputs.len()
        ),
    );
    for (light_bar, player, home_light, shown) in SHOWN {
        let device = Device {
            light_bar,
            player,
            home_light,
            ..Device::default()
        };
        let started = Instant::now();
        let written = light(&controller, &device, 0);
        let mut outputs = Vec::new();
        let reached = loop {
            outputs.extend(emulated.take_outputs());
            if lights_reached(hid, &outputs, light_bar, shown, home_light) {
                break true;
            }
            if started.elapsed() > LIGHTS_WAIT {
                break false;
            }
        };
        report.check(
            written.is_ok() && reached,
            format!(
                "{light_bar:?} bar, player {player:?}, home {home_light:?} reach it as output reports in {} ms{}",
                started.elapsed().as_millis(),
                written.err().map(|error| format!(" ({error})")).unwrap_or_default()
            ),
        );
    }
    if hid.kind() == gamepads::Kind::DualSense {
        for adaptive in [Adaptive::Off, Adaptive::Soft, Adaptive::ByGame] {
            let mut profile = Profile::default();
            profile.triggers.adaptive = adaptive;
            profile.rumble.haptics = HAPTICS;
            let written = dualsense::set(&controller, &profile);
            let bluetooth = controller.main.id.bus == dualsense::BUS_BLUETOOTH;
            let wanted = dualsense::report(adaptive, HAPTICS, bluetooth);
            let reached = emulated.take_outputs().contains(&wanted);
            report.check(
                written.is_ok() && reached,
                format!(
                    "{adaptive:?} triggers reach it through hidraw byte for byte{}",
                    written
                        .err()
                        .map(|error| format!(" ({error})"))
                        .unwrap_or_default()
                ),
            );
        }
    }
    Ok(report)
}

fn lights_reached(
    hid: Hid,
    outputs: &[Vec<u8>],
    light_bar: LightBar,
    shown: Option<usize>,
    home_light: HomeLight,
) -> bool {
    let last =
        |pick: &dyn Fn(&Vec<u8>) -> bool| outputs.iter().rev().find(|report| pick(report)).cloned();
    match hid {
        Hid::DualSense | Hid::DualSenseBluetooth => {
            let (id, state) = match hid {
                Hid::DualSense => (dualsense::USB_OUTPUT, 1),
                _ => (dualsense::BLUETOOTH_OUTPUT, 3),
            };
            let ours =
                |flag: u8| move |report: &Vec<u8>| report[0] == id && report[state + 1] & flag != 0;
            let bar = last(&ours(0x04)).map(|report| report[state + 44..state + 47].to_vec());
            let players = last(&ours(0x10)).map(|report| report[state + 43] & 0x1f);
            bar.as_deref() == Some(&color(light_bar)[..])
                && players == Some(shown.map_or(0, |player| DUALSENSE_PLAYERS[player]))
        }
        Hid::DualShock4 => {
            let bar = last(&|report| report[0] == 0x05 && report[1] & 0x02 != 0);
            bar.is_some_and(|report| report[6..9] == color(light_bar))
        }
        Hid::SwitchPro => {
            let command =
                |id: u8| move |report: &Vec<u8>| report[0] == 0x01 && report.get(10) == Some(&id);
            let players = last(&command(NINTENDO_PLAYERS)).map(|report| report[11] & 0x0f);
            let home = last(&command(NINTENDO_HOME)).map(|report| report[12] >> 4);
            let home_wanted = match home_light {
                HomeLight::On => NINTENDO_HOME_MOST,
                HomeLight::Dim => NINTENDO_HOME_MOST.div_ceil(4),
                HomeLight::Off => 0,
            };
            players == Some(shown.map_or(0, |player| (1 << (player + 1)) - 1))
                && home == Some(home_wanted)
        }
        Hid::XboxBluetooth => false,
    }
}
