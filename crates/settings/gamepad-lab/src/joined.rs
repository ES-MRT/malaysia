use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::Duration;

use gamepads::codes::*;
use gamepads::devices::{DEVICES, Found, OWN_PHYS, found};
use gamepads::evdev::{
    Device, EV_ABS, EV_KEY, Effect, Event, FF_AUTOCENTER, FF_CONSTANT, FF_DAMPER, FF_FRICTION,
    FF_GAIN, FF_SPRING,
};
use gamepads::shape::pedal;
use gamepads::uinput::{Request, Virtual};

use crate::layer::{RELOADED, Running, SETTLE, appeared, pressed, read};
use crate::measure::Report;
use crate::models::Model;
use crate::rig::Rig;

const JOINED: Duration = Duration::from_millis(2500);
const EASED: Duration = Duration::from_millis(1800);
const FIRST_GEAR: u16 = BTN_TRIGGER_HAPPY1;
const REVERSE_GEAR: u16 = BTN_TRIGGER_HAPPY1 + 6;
const HANDBRAKE: u16 = BTN_JOYSTICK + 5;
const LEVER: u16 = ABS_RUDDER;

struct Lab<'a> {
    folder: &'a Path,
    copy: String,
    wheel: &'a Rig,
    asked: &'a Mutex<Vec<Request>>,
    report: Report,
}

impl Lab<'_> {
    fn choose(&self, profile: &str) -> io::Result<()> {
        self.asked().clear();
        std::fs::write(
            self.folder.join("game-controllers.domain"),
            format!("[profiles.default]\n{profile}\n"),
        )?;
        sleep(RELOADED);
        Ok(())
    }

    fn asked(&self) -> std::sync::MutexGuard<'_, Vec<Request>> {
        self.asked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn game(&self) -> io::Result<Device> {
        appeared(&self.copy)?;
        let listed = std::fs::read_to_string(DEVICES)?;
        copies(&listed)
            .into_iter()
            .find(|device| device.phys == self.copy)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no copy"))
            .and_then(|device| Device::open(device.path(), true))
    }

    fn uploaded(&self, kind: u16) -> Option<Effect> {
        self.asked().iter().rev().find_map(|request| match request {
            Request::Upload(effect) if effect.kind == kind => Some(*effect),
            _ => None,
        })
    }
}

fn copies(listed: &str) -> Vec<Found> {
    found(listed)
        .into_iter()
        .filter(|device| device.phys.starts_with(OWN_PHYS) && device.phys != OWN_PHYS)
        .collect()
}

pub fn through_joined_rig(number: usize, layer: &Path) -> io::Result<Report> {
    let folder = std::env::temp_dir().join(format!("gamepad-lab-joined-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder)?;
    let mut report = with_wheel(&Rig::create(Model::Wheel, number)?, &folder, |lab| {
        checked(lab, number, layer)
    })?;
    let plain = with_wheel(&without_springs(number)?, &folder, |lab| {
        centred_by_the_driver(lab, layer)
    })?;
    report.lines.extend(plain.lines);
    report
        .lines
        .extend(came_back(number, &folder, layer)?.lines);
    std::fs::remove_dir_all(&folder)?;
    Ok(report)
}

fn with_wheel(
    wheel: &Rig,
    folder: &Path,
    check: impl FnOnce(Lab) -> io::Result<Report>,
) -> io::Result<Report> {
    let controller = wheel.controller()?;
    let asked = Mutex::new(Vec::new());
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                let seen = wheel.effects().unwrap_or_default();
                asked
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .extend(seen);
                sleep(Duration::from_millis(2));
            }
        });
        let lab = Lab {
            folder,
            copy: format!("{OWN_PHYS}/{}", controller.key),
            wheel,
            asked: &asked,
            report: Report::default(),
        };
        let report = check(lab);
        done.store(true, Ordering::Relaxed);
        report
    })
}

fn without_springs(number: usize) -> io::Result<Rig> {
    let model = Model::Wheel;
    let mut blueprints = model.blueprints(number);
    blueprints[0].effects = vec![FF_CONSTANT, FF_GAIN, FF_AUTOCENTER];
    let devices = vec![Virtual::create(&blueprints[0])?];
    Ok(Rig {
        model,
        blueprints,
        devices,
    })
}

fn started(folder: &Path, layer: &Path) -> io::Result<Running> {
    let running = Running(
        Command::new(layer)
            .env("MALAYSIA_CONFIG_DIR", folder)
            .env_remove("WAYLAND_DISPLAY")
            .spawn()?,
    );
    sleep(JOINED);
    Ok(running)
}

fn centred_by_the_driver(mut lab: Lab, layer: &Path) -> io::Result<Report> {
    let centering = |on| Request::Play(FF_AUTOCENTER as i16, on);
    lab.choose("force = { centering = 0.3 }")?;
    let mut running = started(lab.folder, layer)?;
    sleep(EASED);
    let centred = lab.asked().last() == Some(&centering(true));
    lab.choose("force = { on = false, centering = 0.3 }")?;
    let off = lab.asked().contains(&centering(false));
    lab.report.check(
        centred && off,
        "a wheel without springs centres with its driver's, until force feedback goes off"
            .to_owned(),
    );
    lab.choose("force = { centering = 0.3 }")?;
    sleep(EASED);
    let again = lab.asked().last() == Some(&centering(true));
    lab.asked().clear();
    let ended = stopped(&mut running)?;
    lab.report.check(
        again && ended && lab.asked().last() == Some(&centering(false)),
        "when the service ends, the driver's spring does not stay behind".to_owned(),
    );
    Ok(lab.report)
}

fn came_back(number: usize, folder: &Path, layer: &Path) -> io::Result<Report> {
    let mut running = None;
    with_wheel(&Rig::create(Model::Wheel, number)?, folder, |lab| {
        lab.choose("force = { centering = 0.3 }")?;
        running = Some(started(folder, layer)?);
        sleep(EASED);
        Ok(lab.report)
    })?;
    sleep(RELOADED);
    let copied = !copies(&std::fs::read_to_string(DEVICES)?).is_empty();
    with_wheel(&Rig::create(Model::Wheel, number)?, folder, |mut lab| {
        sleep(JOINED + EASED);
        let springs: Vec<f32> = lab
            .asked()
            .iter()
            .filter_map(|request| match request {
                Request::Upload(effect) if effect.kind == FF_SPRING => {
                    Some(f32::from(effect.payload.0[2]) / 32767.0)
                }
                _ => None,
            })
            .collect();
        let alive = running
            .as_mut()
            .is_some_and(|running| matches!(running.0.try_wait(), Ok(None)));
        lab.report.check(
            alive
                && !copied
                && springs.first().is_some_and(|first| *first < 0.05)
                && springs.last().is_some_and(|last| near(*last, 0.3)),
            format!(
                "a wheel that leaves takes its copy, and back again its forces grow from nothing ({:?} to {:?})",
                springs.first(),
                springs.last()
            ),
        );
        Ok(lab.report)
    })
}

fn checked(mut lab: Lab, number: usize, layer: &Path) -> io::Result<Report> {
    let pedals = Rig::create(Model::Pedals, number)?;
    let shifter = Rig::create(Model::Shifter, number)?;
    let handbrake = Rig::create(Model::Handbrake, number)?;
    for part in [&pedals, &shifter, &handbrake] {
        part.controller()?;
    }
    let mut running = started(lab.folder, layer)?;
    let shown = copies(&std::fs::read_to_string(DEVICES)?);
    lab.report.check(
        shown.len() == 1 && shown[0].phys == lab.copy,
        format!("four devices reach games as {} controller", shown.len()),
    );
    let game = lab.game()?;
    joined_controls(&mut lab, &game, &pedals, &shifter, &handbrake)?;
    let pedals = unplugged(&mut lab, &game, pedals, number)?;
    pedal_options(&mut lab, &game, &pedals)?;
    gears(&mut lab, &game, &pedals, &shifter, &handbrake)?;
    forces(&mut lab, &game)?;
    ended(&mut lab, &mut running)?;
    Ok(lab.report)
}

fn level(game: &Device, code: u16) -> io::Result<f32> {
    let info = game.axis(code)?;
    Ok(info.level(info.value))
}

fn push(part: &Rig, code: u16, amount: f32) -> io::Result<()> {
    part.emit(0, &[part.level(code, amount)])?;
    sleep(SETTLE);
    Ok(())
}

fn near(one: f32, other: f32) -> bool {
    (one - other).abs() < 0.02
}

fn gear_codes(lab: &Lab) -> [u16; 7] {
    let last = lab.wheel.blueprints[0]
        .keys
        .iter()
        .copied()
        .max()
        .unwrap_or_default()
        .max(BTN_TRIGGER_HAPPY1 - 1);
    std::array::from_fn(|step| last + 1 + step as u16)
}

fn joined_controls(
    lab: &mut Lab,
    game: &Device,
    pedals: &Rig,
    shifter: &Rig,
    handbrake: &Rig,
) -> io::Result<()> {
    read(game);
    let untouched = config::Pedals::default();
    for (own, offered, name, shape) in [
        (ABS_GAS, ABS_THROTTLE, "throttle", untouched.throttle),
        (ABS_BRAKE, ABS_RZ, "brake", untouched.brake),
        (ABS_RUDDER, ABS_Y, "clutch", untouched.clutch),
    ] {
        let wanted = pedal(0.75, &shape);
        push(pedals, own, 0.75)?;
        let seen = level(game, offered)?;
        push(pedals, own, 0.0)?;
        lab.report.check(
            near(seen, wanted) && near(level(game, offered)?, 0.0),
            format!("the {name} of separate pedals moves the wheel's own as far as its travel says ({seen:.2} of {wanted:.2})"),
        );
    }
    let codes = gear_codes(lab);
    read(game);
    shifter.press(0, FIRST_GEAR + 2, true)?;
    sleep(SETTLE);
    let held = game.held()?.has(codes[2]);
    shifter.press(0, FIRST_GEAR + 2, false)?;
    sleep(SETTLE);
    lab.report.check(
        held && !game.held()?.has(codes[2]),
        "third gear holds its button on the wheel until the lever leaves it".to_owned(),
    );
    push(handbrake, ABS_Y, 0.5)?;
    let seen = level(game, LEVER)?;
    push(handbrake, ABS_Y, 0.0)?;
    lab.report.check(
        near(seen, 0.5),
        format!("the handbrake pulled half way brakes half way ({seen:.2})"),
    );
    Ok(())
}

fn unplugged(lab: &mut Lab, game: &Device, pedals: Rig, number: usize) -> io::Result<Rig> {
    push(&pedals, ABS_GAS, 1.0)?;
    drop(pedals);
    sleep(RELOADED);
    let still = game.axis(ABS_X).is_ok();
    lab.report.check(
        still && near(level(game, ABS_THROTTLE)?, 0.0),
        "pedals unplugged with the throttle down let go of it, and the wheel stays".to_owned(),
    );
    let pedals = Rig::create(Model::Pedals, number)?;
    pedals.controller()?;
    sleep(JOINED);
    push(&pedals, ABS_GAS, 1.0)?;
    let back = near(level(game, ABS_THROTTLE)?, 1.0);
    push(&pedals, ABS_GAS, 0.0)?;
    lab.report.check(
        back,
        "plugged in again, they work in the game that was already open".to_owned(),
    );
    Ok(pedals)
}

fn pedal_options(lab: &mut Lab, game: &Device, pedals: &Rig) -> io::Result<()> {
    lab.choose("pedals = { brake-force = 0.5, bite-point = 0.25 }")?;
    push(pedals, ABS_BRAKE, 0.5)?;
    push(pedals, ABS_RUDDER, 0.25)?;
    let (brake, clutch) = (level(game, ABS_RZ)?, level(game, ABS_Y)?);
    push(pedals, ABS_BRAKE, 0.0)?;
    push(pedals, ABS_RUDDER, 0.0)?;
    lab.report.check(
        near(brake, 1.0),
        format!("half the force brakes fully when so chosen ({brake:.2})"),
    );
    lab.report.check(
        near(clutch, 0.5),
        format!("the clutch is half pressed at its bite point ({clutch:.2})"),
    );
    Ok(())
}

fn gears(
    lab: &mut Lab,
    game: &Device,
    pedals: &Rig,
    shifter: &Rig,
    handbrake: &Rig,
) -> io::Result<()> {
    let codes = gear_codes(lab);
    let put = |code: u16, held: bool| -> io::Result<()> {
        shifter.press(0, code, held)?;
        sleep(SETTLE);
        Ok(())
    };
    lab.choose("shifter = { clutch-required = true }")?;
    put(FIRST_GEAR, true)?;
    let without = game.held()?.has(codes[0]);
    push(pedals, ABS_RUDDER, 1.0)?;
    let with = game.held()?.has(codes[0]);
    push(pedals, ABS_RUDDER, 0.0)?;
    put(FIRST_GEAR, false)?;
    lab.report.check(
        !without && with,
        "a gear goes in only when the clutch is pressed".to_owned(),
    );
    lab.choose("shifter = { shift = \"sequential\" }")?;
    read(game);
    put(FIRST_GEAR, true)?;
    let up = pressed(game, BTN_GEAR_UP);
    put(FIRST_GEAR, false)?;
    put(FIRST_GEAR + 1, true)?;
    let down = pressed(game, BTN_GEAR_DOWN);
    put(FIRST_GEAR + 1, false)?;
    lab.report.check(
        up && down,
        "a sequential lever shifts up when pushed and down when pulled".to_owned(),
    );
    lab.choose("shifter = { shift = \"automatic\" }")?;
    put(FIRST_GEAR, true)?;
    let parked = game.held()?.has(HANDBRAKE);
    put(FIRST_GEAR, false)?;
    let kept = game.held()?.has(codes[0]);
    push(pedals, ABS_BRAKE, 0.6)?;
    put(FIRST_GEAR + 1, true)?;
    let driving = game.held()?.has(codes[1]) && !game.held()?.has(HANDBRAKE);
    push(pedals, ABS_BRAKE, 0.0)?;
    let creeping = level(game, ABS_THROTTLE)?;
    put(FIRST_GEAR + 1, false)?;
    let stopped = level(game, ABS_THROTTLE)?;
    lab.report.check(
        parked && kept && driving,
        "P holds the handbrake and waits for the brake before D".to_owned(),
    );
    lab.report.check(
        creeping > 0.05 && near(stopped, 0.0),
        format!("D with the brake released creeps ({creeping:.2}) and N does not"),
    );
    lab.choose("pedals = { automatic-clutch = true }")?;
    read(game);
    put(REVERSE_GEAR, true)?;
    let seen = read(game);
    put(REVERSE_GEAR, false)?;
    let at = |wanted: &dyn Fn(&Event) -> bool| seen.iter().position(wanted);
    let clutch = at(&|event| (event.kind, event.code) == (EV_ABS, ABS_Y) && event.value > 0);
    let gear = at(&|event| (event.kind, event.code, event.value) == (EV_KEY, codes[6], 1));
    lab.report.check(
        clutch.zip(gear).is_some_and(|(clutch, gear)| clutch < gear)
            && near(level(game, ABS_Y)?, 0.0),
        "with no clutch pedal the clutch goes down before the gear and up after it".to_owned(),
    );
    lab.choose("shifter = { handbrake-kind = \"button\" }")?;
    push(handbrake, ABS_Y, 0.8)?;
    let pulled = game.held()?.has(HANDBRAKE);
    push(handbrake, ABS_Y, 0.0)?;
    lab.report.check(
        pulled && !game.held()?.has(HANDBRAKE),
        "a handbrake set to Button presses the handbrake button".to_owned(),
    );
    Ok(())
}

fn forces(lab: &mut Lab, game: &Device) -> io::Result<()> {
    lab.choose("")?;
    sleep(EASED);
    let own = lab
        .asked()
        .iter()
        .any(|request| matches!(request, Request::Upload(_)));
    lab.report.check(
        !own,
        "with no force option chosen, nothing but the game pushes the wheel".to_owned(),
    );
    let mut effect = Effect::constant(0.5, Duration::ZERO);
    let id = game.upload(&mut effect)?;
    game.play(id, true)?;
    sleep(SETTLE);
    lab.report.check(
        lab.uploaded(FF_CONSTANT)
            .is_some_and(|seen| seen.strength() == effect.strength()),
        "a force of the game reaches the base as it was asked".to_owned(),
    );
    lab.choose("force = { minimum = 0.2, invert = true }")?;
    sleep(SETTLE);
    let seen = lab
        .uploaded(FF_CONSTANT)
        .map_or(0.0, |effect| effect.strength().0);
    lab.report.check(
        near(seen, -0.6),
        format!("a minimum and an inverted force reach the effect already playing ({seen:.2})"),
    );
    lab.choose("force = { centering = 0.3, damping = 0.2, friction = 0.1 }")?;
    sleep(EASED);
    let coefficients = [FF_SPRING, FF_DAMPER, FF_FRICTION].map(|kind| {
        lab.uploaded(kind)
            .map_or(0.0, |effect| f32::from(effect.payload.0[2]) / 32767.0)
    });
    let gain = lab
        .asked()
        .iter()
        .rev()
        .find_map(|request| match request {
            Request::Gain(level) => Some(*level as f32 / 65535.0),
            _ => None,
        })
        .unwrap_or(1.0);
    let most = gain * (1.0 + coefficients.iter().sum::<f32>());
    lab.report.check(
        [0.3, 0.2, 0.1]
            .iter()
            .zip(coefficients)
            .all(|(wanted, seen)| near(*wanted, seen))
            && most < 0.72,
        format!("centering, damping and friction arrive as {coefficients:?} inside the total ({most:.2})"),
    );
    lab.choose("force = { on = false, centering = 0.3 }")?;
    let asked = lab.asked().clone();
    let erased = |request: &Request| matches!(request, Request::Erase(_));
    lab.report.check(
        asked.iter().filter(|request| erased(request)).count() == 3
            && asked.contains(&Request::Gain(0)),
        "force feedback turned off ends the forces of the system too".to_owned(),
    );
    game.erase(id)
}

fn stopped(running: &mut Running) -> io::Result<bool> {
    unsafe { libc::kill(running.0.id() as libc::pid_t, libc::SIGTERM) };
    let ended = running.0.wait()?;
    sleep(SETTLE);
    Ok(ended.success())
}

fn ended(lab: &mut Lab, running: &mut Running) -> io::Result<()> {
    lab.choose("force = { centering = 0.3 }")?;
    sleep(EASED);
    lab.asked().clear();
    let ended = stopped(running)?;
    let erased = lab
        .asked()
        .iter()
        .any(|request| matches!(request, Request::Erase(_)));
    lab.report.check(
        ended && erased,
        "when the service ends, its forces leave the wheel".to_owned(),
    );
    Ok(())
}
