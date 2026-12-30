use std::io;
use std::thread::sleep;
use std::time::{Duration, Instant};

use gamepads::codes::*;
use gamepads::devices::{Controller, DEVICES, controllers};
use gamepads::evdev::{AbsInfo, Device, EV_ABS, EV_KEY, EV_SYN, Event};
use gamepads::uinput::{Blueprint, Request, Virtual};

use crate::models::Model;

const APPEAR: Duration = Duration::from_secs(3);

pub struct Rig {
    pub model: Model,
    pub blueprints: Vec<Blueprint>,
    pub devices: Vec<Virtual>,
}

impl Rig {
    pub fn create(model: Model, number: usize) -> io::Result<Rig> {
        let blueprints = model.blueprints(number);
        let devices = blueprints
            .iter()
            .map(Virtual::create)
            .collect::<io::Result<Vec<_>>>()?;
        Ok(Rig {
            model,
            blueprints,
            devices,
        })
    }

    pub fn controller(&self) -> io::Result<Controller> {
        let phys = &self.blueprints[0].phys;
        let started = Instant::now();
        loop {
            let listed = std::fs::read_to_string(DEVICES)?;
            let found = controllers(&listed)
                .into_iter()
                .find(|controller| controller.main.phys == *phys);
            let complete = found.as_ref().is_some_and(|controller| {
                let wanted = self.blueprints.len();
                1 + usize::from(controller.touchpad.is_some())
                    + usize::from(controller.motion.is_some())
                    == wanted
                    && [
                        Some(&controller.main),
                        controller.touchpad.as_ref(),
                        controller.motion.as_ref(),
                    ]
                    .into_iter()
                    .flatten()
                    .all(|device| Device::open(device.path(), true).is_ok())
            });
            match found {
                Some(controller) if complete => return Ok(controller),
                _ if started.elapsed() > APPEAR => {
                    return Err(io::Error::new(
                        io::ErrorKind::NotFound,
                        format!("{} did not appear", self.model.name()),
                    ));
                }
                _ => sleep(Duration::from_millis(20)),
            }
        }
    }

    fn info(&self, device: usize, code: u16) -> AbsInfo {
        self.blueprints[device]
            .axes
            .iter()
            .find(|(own, _)| *own == code)
            .map(|(_, info)| *info)
            .unwrap_or_default()
    }

    pub fn has_axis(&self, code: u16) -> bool {
        self.blueprints[0].axes.iter().any(|(own, _)| *own == code)
    }

    pub fn press(&self, device: usize, code: u16, held: bool) -> io::Result<()> {
        self.devices[device].press(code, held)
    }

    pub fn offset(&self, code: u16, offset: f32) -> Event {
        Event::new(EV_ABS, code, self.info(0, code).of_offset(offset))
    }

    pub fn level(&self, code: u16, level: f32) -> Event {
        Event::new(EV_ABS, code, self.info(0, code).of_level(level))
    }

    pub fn emit(&self, device: usize, events: &[Event]) -> io::Result<()> {
        let mut all = events.to_vec();
        all.push(Event::new(EV_SYN, 0, 0));
        self.devices[device].emit(&all)
    }

    pub fn touch(&self, x: f32, y: f32, clicked: bool) -> io::Result<()> {
        let pad = self
            .blueprints
            .iter()
            .position(|blueprint| blueprint.name.ends_with("Touchpad"));
        let Some(pad) = pad else {
            return Ok(());
        };
        let point = |code, part: f32| Event::new(EV_ABS, code, self.info(pad, code).of_level(part));
        self.emit(
            pad,
            &[
                Event::new(EV_KEY, BTN_TOUCH, 1),
                Event::new(EV_KEY, BTN_LEFT, i32::from(clicked)),
                point(ABS_X, x),
                point(ABS_Y, y),
                point(ABS_MT_POSITION_X, x),
                point(ABS_MT_POSITION_Y, y),
            ],
        )
    }

    pub fn tilt(&self, angles: [f32; 3]) -> io::Result<()> {
        let Some(sensor) = self
            .blueprints
            .iter()
            .position(|blueprint| blueprint.properties.contains(&INPUT_PROP_ACCELEROMETER))
        else {
            return Ok(());
        };
        let axis =
            |code, value: f32| Event::new(EV_ABS, code, self.info(sensor, code).of_offset(value));
        self.emit(
            sensor,
            &[
                axis(ABS_RX, angles[0]),
                axis(ABS_RY, angles[1]),
                axis(ABS_RZ, angles[2]),
            ],
        )
    }

    pub fn effects(&self) -> io::Result<Vec<Request>> {
        self.devices[0].requests(|_| 0)
    }
}
