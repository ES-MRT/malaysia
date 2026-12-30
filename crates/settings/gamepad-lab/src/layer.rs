use std::io;
use std::path::Path;
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};

use gamepads::codes::*;
use gamepads::devices::{Controller, DEVICES, OWN_PHYS, found};
use gamepads::evdev::{Device, EV_ABS, EV_KEY, EV_REL, Effect, Event, FF_RUMBLE};
use gamepads::uinput::Request;
use gamepads::{Family, Part};

use crate::measure::Report;
use crate::models::Model;
use crate::rig::Rig;

pub const SETTLE: Duration = Duration::from_millis(300);
const APPEAR: Duration = Duration::from_secs(5);
pub const RELOADED: Duration = Duration::from_millis(1500);
const SHARE_DECIDED: Duration = Duration::from_millis(900);
const KEY_A: u16 = 30;
const KEY_3: u16 = 4;
const KEY_6: u16 = 7;
const REL_X: u16 = 0;
const CHANGED: &str = "device = { touchpad-mouse = true, motion = \"off\" }\n";
const PROFILE: &str = r#"[profiles.default]
buttons = { south = { do = "key", with = 30 }, button-1 = { do = "key", with = 30 }, east = { do = "button", with = 308 } }
left-stick = { dead-zone = 0.2 }
"#;

pub struct Running(pub Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn through_layer(model: Model, number: usize, layer: &Path) -> io::Result<Report> {
    let folder = std::env::temp_dir().join(format!("gamepad-lab-layer-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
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
    let numbered = gamepads::live::numbered(&controller.main);
    let first = match controller.kind.code_of(Part::South) {
        Some(code) => Some(code),
        None => numbered.first().copied(),
    };
    if let Some(first) = first {
        rig.press(0, first, true)?;
        sleep(SETTLE);
        report.check(
            read(&real).is_empty(),
            "the controller itself says nothing while the layer holds it".to_owned(),
        );
        report.check(
            read(&keys)
                .iter()
                .any(|event| (event.kind, event.code, event.value) == (EV_KEY, KEY_A, 1)),
            "the first button given the A key types A".to_owned(),
        );
        report.check(
            !read(&copy)
                .iter()
                .any(|event| event.kind == EV_KEY && event.code == first),
            "a button given a key is not sent to the game".to_owned(),
        );
        rig.press(0, first, false)?;
    }
    if controller.kind.code_of(Part::East).is_some() {
        rig.press(0, BTN_EAST, true)?;
        sleep(SETTLE);
        report.check(
            read(&copy)
                .iter()
                .any(|event| (event.kind, event.code, event.value) == (EV_KEY, BTN_WEST, 1)),
            "East given West reaches the game as West".to_owned(),
        );
        rig.press(0, BTN_EAST, false)?;
    }
    if controller.kind.sticks() > 0 && rig.has_axis(ABS_X) {
        rig.emit(0, &[rig.offset(ABS_X, 0.15), rig.offset(ABS_Y, 0.0)])?;
        sleep(SETTLE);
        let centre = copy.axis(ABS_X)?.of_offset(0.0);
        report.check(
            copy.axis(ABS_X)?.value == centre,
            "a stick inside the 20 % dead zone reads centred in the game".to_owned(),
        );
        rig.emit(0, &[rig.offset(ABS_X, 1.0), rig.offset(ABS_Y, 0.0)])?;
        sleep(SETTLE);
        report.check(
            copy.axis(ABS_X)?.value == copy.axis(ABS_X)?.maximum,
            "a stick pushed to the side reaches the end in the game".to_owned(),
        );
    }
    system_buttons(&rig, &controller, &copy, &keys, &folder, &mut report)?;
    let watched = Watched::open(&controller)?;
    watched.check(&rig, false, &mut report)?;
    pad_mouse(&rig, &controller, &keys, &mut report)?;
    std::fs::write(
        folder.join("game-controllers.domain"),
        format!("{PROFILE}{CHANGED}"),
    )?;
    sleep(RELOADED);
    watched.check(&rig, true, &mut report)?;
    drop(copy);
    navigation(&rig, &controller, &shown, &keys, &mut report)?;
    if controller.main.vibrates && rig.blueprints[0].effects.contains(&FF_RUMBLE) {
        rig.effects()?;
        let seen = std::thread::scope(|scope| {
            let answering = scope.spawn(|| {
                let started = Instant::now();
                let mut seen = Vec::new();
                while started.elapsed() < Duration::from_secs(2) {
                    seen.extend(rig.effects().unwrap_or_default());
                    sleep(Duration::from_millis(5));
                }
                seen.retain(|request| matches!(request, Request::Upload(_) | Request::Play(..)));
                seen
            });
            let game = Device::open(copy_path(&shown)?, true)?;
            let mut effect = Effect::rumble(1.0, 0.5, Duration::from_millis(300));
            let played = game.upload(&mut effect).and_then(|id| game.play(id, true));
            drop(game);
            let seen = answering.join().unwrap_or_default();
            played.map(|_| seen)
        })?;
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

struct Watched {
    touchpad: Option<Device>,
    motion: Option<Device>,
}

impl Watched {
    fn open(controller: &Controller) -> io::Result<Watched> {
        let opened = |found: &Option<gamepads::devices::Found>| {
            found
                .as_ref()
                .map(|found| Device::open(found.path(), false))
                .transpose()
        };
        Ok(Watched {
            touchpad: opened(&controller.touchpad)?,
            motion: opened(&controller.motion)?,
        })
    }

    fn check(&self, rig: &Rig, changed: bool, report: &mut Report) -> io::Result<()> {
        let elsewhere = if changed { 0.3 } else { 0.0 };
        if let Some(touchpad) = &self.touchpad {
            read(touchpad);
            rig.touch(0.3 + elsewhere, 0.4, false)?;
            sleep(SETTLE);
            report.check(
                read(touchpad).is_empty() != changed,
                match changed {
                    false => "the touchpad stays off the pointer until it is set as a mouse",
                    true => {
                        "set as a mouse, the touchpad reaches the desktop, which moves the pointer"
                    }
                }
                .to_owned(),
            );
        }
        if let Some(motion) = &self.motion {
            read(motion);
            rig.tilt([0.2 + elsewhere, -0.1, 0.05])?;
            sleep(SETTLE);
            report.check(
                read(motion).is_empty() == changed,
                match changed {
                    false => "games read the motion sensor while motion is on",
                    true => "with motion off, games read nothing from the motion sensor",
                }
                .to_owned(),
            );
        }
        Ok(())
    }
}

pub fn pressed(device: &Device, code: u16) -> bool {
    read(device)
        .iter()
        .any(|event| (event.kind, event.code, event.value) == (EV_KEY, code, 1))
}

fn tap(rig: &Rig, code: u16) -> io::Result<()> {
    rig.press(0, code, true)?;
    sleep(Duration::from_millis(60));
    rig.press(0, code, false)?;
    sleep(Duration::from_millis(60));
    Ok(())
}

fn system_buttons(
    rig: &Rig,
    controller: &Controller,
    copy: &Device,
    keys: &Device,
    folder: &Path,
    report: &mut Report,
) -> io::Result<()> {
    let kind = controller.kind;
    if let Some(home) = kind.code_of(Part::Home) {
        read(copy);
        tap(rig, home)?;
        sleep(SETTLE);
        let stored = std::fs::read_to_string(folder.join("game-mode.domain")).unwrap_or_default();
        report.check(
            stored.contains("\"on\"") && !pressed(copy, home),
            "Home turns Game Mode on and the game does not see it".to_owned(),
        );
    }
    let share = [Part::Share, Part::Capture]
        .into_iter()
        .find_map(|part| kind.code_of(part))
        .or_else(|| (kind.family() == Family::PlayStation).then_some(BTN_SELECT));
    if let Some(share) = share {
        read(keys);
        read(copy);
        tap(rig, share)?;
        sleep(SHARE_DECIDED);
        report.check(
            pressed(keys, KEY_3) && !pressed(copy, share),
            "Share pressed once takes a screenshot through its shortcut, unseen by the game"
                .to_owned(),
        );
        tap(rig, share)?;
        tap(rig, share)?;
        sleep(SHARE_DECIDED);
        let typed = read(keys);
        let typed_key = |code| {
            typed
                .iter()
                .any(|event| (event.kind, event.code, event.value) == (EV_KEY, code, 1))
        };
        report.check(
            typed_key(KEY_6) && !typed_key(KEY_3),
            "Share pressed twice saves the replay and takes no screenshot".to_owned(),
        );
    }
    Ok(())
}

fn pad_mouse(
    rig: &Rig,
    controller: &Controller,
    keys: &Device,
    report: &mut Report,
) -> io::Result<()> {
    let present: Vec<u16> = controller.main.axes.clone();
    let Some([x, y]) = gamepads::live::axes(controller.kind, &present).right_pad else {
        return Ok(());
    };
    read(keys);
    for across in [0.2, 0.3, 0.4] {
        rig.emit(0, &[rig.offset(x, across), rig.offset(y, 0.1)])?;
        sleep(Duration::from_millis(30));
    }
    rig.emit(0, &[rig.offset(x, 0.0), rig.offset(y, 0.0)])?;
    sleep(SETTLE);
    let moved: i32 = read(keys)
        .iter()
        .filter(|event| (event.kind, event.code) == (EV_REL, REL_X))
        .map(|event| event.value)
        .sum();
    report.check(
        moved > 0,
        format!("a finger sliding right on the right pad moves the pointer right ({moved} px)"),
    );
    Ok(())
}

fn navigation(
    rig: &Rig,
    controller: &Controller,
    shown: &Option<gamepads::devices::Found>,
    keys: &Device,
    report: &mut Report,
) -> io::Result<()> {
    let present = &controller.main.axes;
    let (down, up) = match controller.main.keys.contains(&BTN_DPAD_DOWN) {
        true => (
            [Event::new(EV_KEY, BTN_DPAD_DOWN, 1)],
            [Event::new(EV_KEY, BTN_DPAD_DOWN, 0)],
        ),
        false if present.contains(&ABS_HAT0Y) && controller.kind != gamepads::Kind::Steam2015 => (
            [Event::new(EV_ABS, ABS_HAT0Y, 1)],
            [Event::new(EV_ABS, ABS_HAT0Y, 0)],
        ),
        false => return Ok(()),
    };
    let pushed = |game: Option<&Device>| -> io::Result<(bool, bool)> {
        read(keys);
        if let Some(game) = game {
            read(game);
        }
        rig.emit(0, &down)?;
        sleep(SETTLE);
        rig.emit(0, &up)?;
        let arrow = pressed(keys, KEY_DOWN);
        let reached = game.is_some_and(|game| !read(game).is_empty());
        sleep(Duration::from_millis(60));
        Ok((arrow, reached))
    };
    let (arrow, _) = pushed(None)?;
    report.check(
        arrow,
        "with no game holding the controller, down on the d-pad moves down in the system"
            .to_owned(),
    );
    let game = Device::open(copy_path(shown)?, false)?;
    sleep(SETTLE);
    let (arrow, reached) = pushed(Some(&game))?;
    report.check(
        !arrow && reached,
        "while a game holds the controller, the d-pad reaches the game and not the system"
            .to_owned(),
    );
    Ok(())
}

fn copy_path(shown: &Option<gamepads::devices::Found>) -> io::Result<String> {
    shown
        .as_ref()
        .map(|copy| copy.path())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no copy"))
}

pub fn appeared(phys: &str) -> io::Result<Device> {
    let started = Instant::now();
    loop {
        let listed = std::fs::read_to_string(DEVICES)?;
        let shown = found(&listed)
            .into_iter()
            .find(|device| device.phys == phys);
        if let Some(Ok(device)) = shown.map(|device| Device::open(device.path(), false)) {
            return Ok(device);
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

pub fn read(device: &Device) -> Vec<Event> {
    let mut events = [Event::default(); 64];
    let mut all = Vec::new();
    while let Ok(read) = device.read_into(&mut events) {
        if read == 0 {
            break;
        }
        all.extend_from_slice(&events[..read]);
    }
    all.retain(|event| matches!(event.kind, EV_KEY | EV_ABS | EV_REL));
    all
}
