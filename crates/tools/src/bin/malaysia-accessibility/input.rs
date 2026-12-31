use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use reis::ei;
use reis::event::{Connection, Device, DeviceCapability, EiEvent};
use rustix::time::{ClockId, clock_gettime};

use crate::failed;

const IDLE: Duration = Duration::from_secs(8);
const BUTTON_LEFT: u32 = 0x110;
const NOTCH: i32 = 120;
const TAKEN_BACK: &str = "the pointer and keyboard went back to the person (they moved the mouse, pressed Esc twice, turned agent control off, locked the screen or have an alert to answer): stop and ask them before acting again";

pub enum Gesture {
    Move(f32, f32),
    Click {
        at: (f32, f32),
        button: u32,
        count: u32,
    },
    Scroll {
        at: (f32, f32),
        notches: (i32, i32),
    },
    Type(String),
    Keys(Vec<u32>),
}

pub type Order = (Gesture, Sender<Result<(), String>>);

struct Session {
    context: ei::Context,
    connection: Connection,
    pointer: Device,
    text: Device,
    sequence: u32,
}

pub fn spawn() -> Sender<Order> {
    let (orders, received) = channel();
    std::thread::spawn(move || run(received));
    orders
}

fn run(orders: Receiver<Order>) {
    let mut session = None;
    loop {
        let order = match session {
            Some(_) => orders.recv_timeout(IDLE),
            None => orders.recv().map_err(RecvTimeoutError::from),
        };
        let (gesture, reply) = match order {
            Ok(order) => order,
            Err(RecvTimeoutError::Timeout) => {
                session = None;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let result = match session.take().map_or_else(Session::open, Ok) {
            Ok(mut open) => match open.perform(&gesture) {
                Ok(()) => {
                    session = Some(open);
                    Ok(())
                }
                Err(_) => Err(TAKEN_BACK.to_owned()),
            },
            Err(error) => Err(error),
        };
        let _ = reply.send(result);
    }
}

impl Session {
    fn open() -> Result<Session, String> {
        let bus = zbus::blocking::Connection::session().map_err(failed)?;
        let reply = bus
            .call_method(
                Some("org.malaysia.AgentInput"),
                "/org/malaysia/AgentInput",
                Some("org.malaysia.AgentInput1"),
                "ConnectToEIS",
                &(),
            )
            .map_err(|error| tools::said(&error))?;
        let socket: zbus::zvariant::OwnedFd = reply.body().deserialize().map_err(failed)?;
        let stream = UnixStream::from(std::os::fd::OwnedFd::from(socket));
        let context = ei::Context::new(stream).map_err(failed)?;
        let (connection, events) = context
            .handshake_blocking(env!("CARGO_BIN_NAME"), ei::handshake::ContextType::Sender)
            .map_err(failed)?;
        let (mut pointer, mut typing) = (None, None);
        for event in events {
            match event.map_err(failed)? {
                EiEvent::SeatAdded(added) => {
                    added.seat.bind_capabilities(
                        DeviceCapability::PointerAbsolute
                            | DeviceCapability::Button
                            | DeviceCapability::Scroll
                            | DeviceCapability::Text,
                    );
                    context.flush().map_err(failed)?;
                }
                EiEvent::DeviceResumed(resumed) => {
                    let device = resumed.device;
                    if device.has_capability(DeviceCapability::PointerAbsolute) {
                        pointer = Some(device.clone());
                    }
                    if device.has_capability(DeviceCapability::Text) {
                        typing = Some(device);
                    }
                    if let (Some(pointer), Some(typing)) = (&pointer, &typing) {
                        return Ok(Session {
                            context: context.clone(),
                            connection,
                            pointer: pointer.clone(),
                            text: typing.clone(),
                            sequence: 0,
                        });
                    }
                }
                EiEvent::Disconnected(_) => break,
                _ => {}
            }
        }
        Err("the compositor offered no pointer and text devices".to_owned())
    }

    fn perform(&mut self, gesture: &Gesture) -> rustix::io::Result<()> {
        match gesture {
            Gesture::Move(x, y) => self.point(*x, *y),
            Gesture::Click { at, button, count } => {
                self.point(at.0, at.1)?;
                for _ in 0..*count {
                    for state in [
                        ei::button::ButtonState::Press,
                        ei::button::ButtonState::Released,
                    ] {
                        self.emit(true, |device| {
                            if let Some(buttons) = device.interface::<ei::Button>() {
                                buttons.button(BUTTON_LEFT + button, state);
                            }
                        })?;
                    }
                }
                Ok(())
            }
            Gesture::Scroll { at, notches } => {
                self.point(at.0, at.1)?;
                self.emit(true, |device| {
                    if let Some(scroll) = device.interface::<ei::Scroll>() {
                        scroll.scroll_discrete(
                            notches.0.saturating_mul(NOTCH),
                            notches.1.saturating_mul(NOTCH),
                        );
                    }
                })
            }
            Gesture::Type(typed) => self.emit(false, |device| {
                if let Some(text) = device.interface::<ei::Text>() {
                    text.utf8(typed);
                }
            }),
            Gesture::Keys(keysyms) => {
                let pressed = keysyms
                    .iter()
                    .map(|keysym| (keysym, ei::keyboard::KeyState::Press));
                let released = keysyms
                    .iter()
                    .rev()
                    .map(|keysym| (keysym, ei::keyboard::KeyState::Released));
                for (keysym, state) in pressed.chain(released) {
                    self.emit(false, |device| {
                        if let Some(text) = device.interface::<ei::Text>() {
                            text.keysym(*keysym, state);
                        }
                    })?;
                }
                Ok(())
            }
        }
    }

    fn point(&mut self, x: f32, y: f32) -> rustix::io::Result<()> {
        self.emit(true, |device| {
            if let Some(pointer) = device.interface::<ei::PointerAbsolute>() {
                pointer.motion_absolute(x, y);
            }
        })
    }

    fn emit(&mut self, pointing: bool, act: impl FnOnce(&Device)) -> rustix::io::Result<()> {
        let device = if pointing { &self.pointer } else { &self.text };
        let serial = self.connection.serial();
        device.device().start_emulating(serial, self.sequence);
        self.sequence += 1;
        act(device);
        let now = clock_gettime(ClockId::Monotonic);
        let micros = now.tv_sec as u64 * 1_000_000 + now.tv_nsec as u64 / 1_000;
        device.device().frame(serial, micros);
        device.device().stop_emulating(serial);
        self.context.flush()
    }
}
