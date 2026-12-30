use std::io;
use std::path::Path;
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

use gamepads::codes::ABS_PROFILE;
use gamepads::devices::{DEVICES, controllers};
use gamepads::evdev::{AbsInfo, Device, EV_ABS, EV_SYN, Effect, Event};
use gamepads::uinput::Virtual;
use gamepads::xbox::{TriggerMotors, profile_in_use, report};

use crate::layer::{Running, appeared, copy_of};
use crate::measure::Report;
use crate::models::Model;
use crate::uhid::{Emulated, Hid};

const RUMBLE_REPORT: u8 = 0x03;
const MAIN_MOTORS: u8 = 0x03;
const HALFWAY_AT_80_PERCENT: [u8; 2] = [40, 0];
const PROFILE_IN_USE: u8 = 2;
const PROFILES: i32 = 3;
const SETTLE: Duration = Duration::from_millis(500);
const RUMBLE: Duration = Duration::from_millis(400);
const TRIGGERS_ON: &str = "[profiles.default]\nrumble = { trigger-motors = true }\n";

pub fn through_driver(hid: Hid, number: usize) -> io::Result<Report> {
    let emulated = Emulated::create(hid, number, 0)?;
    let controller = emulated.controller()?;
    let mut checked = Report::default();
    checked.check(
        controller.kind == hid.kind() && TriggerMotors::reachable(&controller.main),
        "the kernel's hid-microsoft binds it and its trigger motors can be reached".to_owned(),
    );
    emulated.take_outputs();
    let levels = [25, 100];
    let written = TriggerMotors::open(&controller.main).and_then(|mut motors| motors.set(levels));
    checked.check(
        written.is_ok() && emulated.take_outputs().contains(&report(levels).to_vec()),
        format!("the trigger motors reach it through hidraw byte for byte ({written:?})"),
    );
    let device = Device::open(controller.main.path(), true)?;
    let id = device.upload(&mut Effect::rumble(1.0, 1.0, RUMBLE))?;
    device.play(id, true)?;
    let sent = emulated.take_outputs();
    checked.check(
        !sent.is_empty()
            && sent
                .iter()
                .all(|report| report[..2] == [RUMBLE_REPORT, MAIN_MOTORS]),
        "the driver's own vibration leaves the trigger motors as they were".to_owned(),
    );
    Ok(checked)
}

pub fn through_layer(layer: &Path) -> io::Result<Report> {
    let folder = std::env::temp_dir().join(format!("gamepad-lab-xbox-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join("game-controllers.domain"), TRIGGERS_ON)?;
    let emulated = Emulated::create(Hid::XboxBluetooth, 0, 0)?;
    let controller = emulated.controller()?;
    let _running = Running(
        Command::new(layer)
            .env("MALAYSIA_CONFIG_DIR", &folder)
            .env_remove("WAYLAND_DISPLAY")
            .spawn()?,
    );
    appeared(&copy_of(&controller))?;
    let listed = std::fs::read_to_string(DEVICES)?;
    let copy = gamepads::devices::found(&listed)
        .into_iter()
        .find(|device| device.phys == copy_of(&controller))
        .ok_or(io::ErrorKind::NotFound)?;
    let game = Device::open(copy.path(), true)?;
    sleep(SETTLE);
    emulated.take_outputs();
    let id = game.upload(&mut Effect::rumble(1.0, 0.0, RUMBLE))?;
    game.play(id, true)?;
    sleep(RUMBLE);
    let sent = emulated.take_outputs();
    let place = |levels| {
        sent.iter()
            .position(|sent| *sent == report(levels).to_vec())
    };
    let (started, stopped) = (place(HALFWAY_AT_80_PERCENT), place([0; 2]));
    let mut checked = Report::default();
    checked.check(
        started.is_some() && started < stopped,
        format!(
            "a trigger pressed halfway vibrates at half of what the game plays and stops with it ({started:?}, {stopped:?})"
        ),
    );
    std::fs::remove_dir_all(&folder)?;
    Ok(checked)
}

pub fn elite_profile() -> io::Result<Report> {
    let mut blueprint = Model::Elite.blueprints(400).swap_remove(0);
    blueprint
        .axes
        .push((ABS_PROFILE, AbsInfo::range(0, PROFILES)));
    let device = Virtual::create(&blueprint)?;
    sleep(SETTLE);
    device.emit(&[
        Event::new(EV_ABS, ABS_PROFILE, i32::from(PROFILE_IN_USE)),
        Event::new(EV_SYN, 0, 0),
    ])?;
    let controller = controllers(&std::fs::read_to_string(DEVICES)?)
        .into_iter()
        .find(|controller| controller.main.phys == blueprint.phys)
        .ok_or(io::ErrorKind::NotFound)?;
    let mut checked = Report::default();
    let read = profile_in_use(&controller);
    checked.check(
        read == Some(PROFILE_IN_USE),
        format!("the profile an Elite reports is the one Settings shows ({read:?})"),
    );
    Ok(checked)
}
