use std::fs;
use std::io;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use freya_core::prelude::State;
use gamepads::devices::{DEVICES, controllers};
use gamepads::evdev::{Device, Effect, FF_DAMPER, FF_FRICTION, FF_SPRING};
use gamepads::live::{Live, Reader};
use gamepads::monitor::{Monitor, Timing};
use gamepads::xbox;

pub use gamepads::battery::{Battery, battery};
pub use gamepads::devices::Controller;

use crate::poll::{readiness, use_awaited, use_polled};

const LOOK_AGAIN: Duration = Duration::from_secs(3);
const READ_INPUT: Duration = Duration::from_millis(16);
const READ_TIMING: Duration = Duration::from_millis(250);
const IDENTIFY: Duration = Duration::from_millis(220);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Force {
    Constant(f32),
    Spring(f32),
    Damper(f32),
    Friction(f32),
    Rumble(f32, f32),
    Bumps(f32),
}

pub fn use_controllers() -> State<Vec<Controller>> {
    use_awaited(|| readiness(DEVICES), listed, listed)
}

pub fn listed() -> Vec<Controller> {
    controllers(&fs::read_to_string(DEVICES).unwrap_or_default())
}

pub fn use_battery(controller: &Controller) -> State<Option<Battery>> {
    let controller = controller.clone();
    use_polled(LOOK_AGAIN, || None, move || battery(&controller))
}

pub fn use_profile_in_use(controller: &Controller) -> State<Option<u8>> {
    let controller = controller.clone();
    use_polled(
        READ_TIMING,
        || None,
        move || xbox::profile_in_use(&controller),
    )
}

pub fn use_live(controller: &Controller) -> State<Option<Live>> {
    let controller = controller.clone();
    let mut reader = None;
    use_polled(
        READ_INPUT,
        || Some(Live::default()),
        move || {
            if reader.is_none() {
                reader = Reader::open(&controller).ok();
            }
            reader.as_ref()?.read().ok()
        },
    )
}

pub fn use_timing(controller: &Controller) -> State<Timing> {
    let path = controller.main.path();
    let mut monitor = None;
    use_polled(READ_TIMING, Timing::default, move || {
        if monitor.is_none() {
            monitor = Monitor::open(&path).ok();
        }
        monitor.as_mut().map(Monitor::take).unwrap_or_default()
    })
}

pub fn play(controller: &Controller, force: Force, length: Duration, gain: f32) {
    let path = controller.main.path();
    thread::spawn(move || {
        let _ = played(&path, force, length, gain);
    });
}

pub fn play_triggers(controller: &Controller, strength: f32, length: Duration) {
    let controller = controller.clone();
    thread::spawn(move || {
        let _ = xbox::vibrate_triggers(&controller, strength, length);
    });
}

fn played(path: &str, force: Force, length: Duration, gain: f32) -> io::Result<()> {
    let device = Device::open(path, true)?;
    let _ = device.set_gain(gain);
    let mut effect = match force {
        Force::Constant(level) => Effect::constant(level, length),
        Force::Spring(strength) => Effect::condition(FF_SPRING, strength, length),
        Force::Damper(strength) => Effect::condition(FF_DAMPER, strength, length),
        Force::Friction(strength) => Effect::condition(FF_FRICTION, strength, length),
        Force::Rumble(strong, weak) => Effect::rumble(strong, weak, length),
        Force::Bumps(strength) => Effect::sine(strength, Duration::from_millis(60), length),
    };
    let id = device.upload(&mut effect)?;
    device.play(id, true)?;
    thread::sleep(length);
    device.erase(id)
}

pub fn stop_forces(controller: &Controller) -> io::Result<()> {
    let device = Device::open(controller.main.path(), true)?;
    device.set_gain(0.0)
}

pub fn identify(controller: &Controller) {
    let path = controller.main.path();
    let lights = lights(controller);
    thread::spawn(move || {
        let before: Vec<String> = lights
            .iter()
            .map(|light| fs::read_to_string(light).unwrap_or_default())
            .collect();
        for step in 0..4 {
            let lit = step % 2 == 0;
            for light in &lights {
                let _ = fs::write(light, if lit { "255" } else { "0" });
            }
            match lit {
                true => {
                    let _ = played(&path, Force::Rumble(0.6, 0.6), IDENTIFY, 1.0);
                }
                false => thread::sleep(IDENTIFY),
            }
        }
        for (light, level) in lights.iter().zip(&before) {
            let _ = fs::write(light, level.trim());
        }
    });
}

fn lights(controller: &Controller) -> Vec<PathBuf> {
    let leds = PathBuf::from(format!("/sys{}/device/leds", controller.main.sysfs));
    fs::read_dir(leds)
        .into_iter()
        .flatten()
        .flatten()
        .map(|light| light.path().join("brightness"))
        .filter(|brightness| fs::OpenOptions::new().write(true).open(brightness).is_ok())
        .collect()
}
