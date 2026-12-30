use std::io;
use std::path::Path;
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};

use gamepads::codes::*;
use gamepads::devices::{DEVICES, OWN_PHYS, found};
use gamepads::evdev::{Device, EV_ABS, EV_KEY, Effect, Event, FF_RUMBLE};

use crate::measure::Report;
use crate::models::Model;
use crate::rig::Rig;

const SETTLE: Duration = Duration::from_millis(300);
const APPEAR: Duration = Duration::from_secs(5);
const KEY_A: u16 = 30;
const PROFILE: &str = r#"[profiles.default]
buttons = { south = { do = "key", with = 30 }, east = { do = "button", with = 308 } }
left-stick = { dead-zone = 0.2 }
"#;

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn through_layer(model: Model, number: usize, layer: &Path) -> io::Result<Report> {
    let folder = std::env::temp_dir().join(format!("gamepad-lab-layer-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join("game-controllers.domain"), PROFILE)?;
    let rig = Rig::create(model, number)?;
    let controller = rig.controller()?;
    let _running = Running(
        Command::new(layer)
            .env("MALAYSIA_CONFIG_DIR", &folder)
            .env_remove("WAYLAND_DISPLAY")
            .spawn()?,
    );
    let copy = appeared(&format!("{OWN_PHYS}/{}", controller.key))?;
    let keys = appeared(OWN_PHYS)?;
    let mut report = Report::default();
    let listed = std::fs::read_to_string(DEVICES)?;
    let shown = found(&listed)
        .into_iter()
        .find(|device| device.phys == format!("{OWN_PHYS}/{}", controller.key));
    report.check(
        shown
            .as_ref()
            .is_some_and(|copy| copy.id == controller.main.id && copy.name == controller.main.name),
        "a game finds the copy by the same name and USB id, as SDL and Wine do".to_owned(),
    );
    let real = Device::open(controller.main.path(), false)?;
    for device in [&real, &copy, &keys] {
        read(device);
    }
    rig.press(0, BTN_SOUTH, true)?;
    sleep(SETTLE);
    report.check(
        read(&real).is_empty(),
        "the controller itself says nothing while the layer holds it".to_owned(),
    );
    report.check(
        read(&keys)
            .iter()
            .any(|event| (event.kind, event.code, event.value) == (EV_KEY, KEY_A, 1)),
        "South given the A key types A".to_owned(),
    );
    report.check(
        !read(&copy)
            .iter()
            .any(|event| event.kind == EV_KEY && event.code == BTN_SOUTH),
        "South given a key is not sent to the game".to_owned(),
    );
    rig.press(0, BTN_SOUTH, false)?;
    rig.press(0, BTN_EAST, true)?;
    sleep(SETTLE);
    report.check(
        read(&copy)
            .iter()
            .any(|event| (event.kind, event.code, event.value) == (EV_KEY, BTN_WEST, 1)),
        "East given West reaches the game as West".to_owned(),
    );
    rig.press(0, BTN_EAST, false)?;
    if rig.has_axis(ABS_X) {
        rig.emit(0, &[rig.offset(ABS_X, 0.15)])?;
        sleep(SETTLE);
        let centre = copy.axis(ABS_X)?.of_offset(0.0);
        report.check(
            copy.axis(ABS_X)?.value == centre,
            "a stick inside the 20 % dead zone reads centred in the game".to_owned(),
        );
        rig.emit(0, &[rig.offset(ABS_X, 1.0)])?;
        sleep(SETTLE);
        report.check(
            copy.axis(ABS_X)?.value == copy.axis(ABS_X)?.maximum,
            "a stick pushed to the side reaches the end in the game".to_owned(),
        );
    }
    if controller.main.vibrates && rig.blueprints[0].effects.contains(&FF_RUMBLE) {
        let game = Device::open(copy_path(&shown)?, true)?;
        let mut effect = Effect::rumble(1.0, 0.5, Duration::from_millis(300));
        let id = game.upload(&mut effect)?;
        game.play(id, true)?;
        let started = Instant::now();
        let mut seen = Vec::new();
        while started.elapsed() < Duration::from_secs(2) && seen.len() < 2 {
            seen.extend(rig.effects()?);
            sleep(Duration::from_millis(5));
        }
        report.check(
            seen.len() >= 2,
            format!(
                "rumble a game asks of the copy reaches the controller ({} requests)",
                seen.len()
            ),
        );
    }
    std::fs::remove_dir_all(&folder)?;
    Ok(report)
}

fn copy_path(shown: &Option<gamepads::devices::Found>) -> io::Result<String> {
    shown
        .as_ref()
        .map(|copy| copy.path())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no copy"))
}

fn appeared(phys: &str) -> io::Result<Device> {
    let started = Instant::now();
    loop {
        let listed = std::fs::read_to_string(DEVICES)?;
        if let Some(device) = found(&listed)
            .into_iter()
            .find(|device| device.phys == phys)
        {
            return Device::open(device.path(), false);
        }
        if started.elapsed() > APPEAR {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{phys} did not appear"),
            ));
        }
        sleep(Duration::from_millis(50));
    }
}

fn read(device: &Device) -> Vec<Event> {
    let mut events = [Event::default(); 64];
    let mut all = Vec::new();
    while let Ok(read) = device.read_into(&mut events) {
        if read == 0 {
            break;
        }
        all.extend_from_slice(&events[..read]);
    }
    all.retain(|event| event.kind == EV_KEY || event.kind == EV_ABS);
    all
}
