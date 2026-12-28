use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bk::prelude::*;
use bk::styles::FormStyle;
use services::bluez;
use services::bus::system;
use services::poll::use_polled;
use zbus::blocking::Connection;

use super::transfer::row_symbol;
use crate::localize::tr;

const DEVICES: &str = "/run/udev/data";
const INPUT_DEVICE: &str = "c13:";
const KEYBOARD: [&str; 1] = ["E:ID_INPUT_KEYBOARD=1"];
const POINTER: [&str; 3] = [
    "E:ID_INPUT_MOUSE=1",
    "E:ID_INPUT_TOUCHPAD=1",
    "E:ID_INPUT_TOUCHSCREEN=1",
];
const KEYBOARD_ICON: &str = "input-keyboard";
const POINTER_ICONS: [&str; 2] = ["input-mouse", "input-tablet"];
const LOOK_AGAIN: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Present {
    keyboard: bool,
    pointer: bool,
}

impl Present {
    fn all(self) -> bool {
        self.keyboard && self.pointer
    }
}

fn present_in(devices: &Path) -> Present {
    let Ok(entries) = std::fs::read_dir(devices) else {
        return Present {
            keyboard: true,
            pointer: true,
        };
    };
    entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with(INPUT_DEVICE))
        })
        .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
        .fold(Present::default(), |present, properties| {
            let has = |names: &[&str]| properties.lines().any(|line| names.contains(&line));
            Present {
                keyboard: present.keyboard || has(&KEYBOARD),
                pointer: present.pointer || has(&POINTER),
            }
        })
}

pub fn is_needed() -> bool {
    !present_in(Path::new(DEVICES)).all()
}

fn pair_missing(bus: &Connection) -> zbus::Result<()> {
    let bluetooth = bluez::read(bus)?;
    let Some(adapter) = bluetooth.adapter else {
        return Ok(());
    };
    if !bluetooth.powered {
        bluez::power(bus, &adapter, true)?;
    }
    if !bluetooth.discovering {
        bluez::discover(bus, &adapter, true)?;
    }
    let present = present_in(Path::new(DEVICES));
    let is_missing = |icon: &str| match icon {
        KEYBOARD_ICON => !present.keyboard,
        icon => POINTER_ICONS.contains(&icon) && !present.pointer,
    };
    let found = bluetooth
        .devices
        .iter()
        .find(|device| !device.connected && is_missing(&device.icon));
    match found {
        Some(device) if device.paired => bluez::connect(bus, &device.path, true),
        Some(device) => bluez::pair(bus, &device.path),
        None => Ok(()),
    }
}

fn stop_looking(bus: &Connection) -> zbus::Result<()> {
    match bluez::read(bus)?.adapter {
        Some(adapter) => bluez::discover(bus, &adapter, false),
        None => Ok(()),
    }
}

fn pair_while(shown: &AtomicBool) {
    let Ok(bus) = system() else {
        return;
    };
    while shown.load(Ordering::Relaxed) {
        if let Err(error) = pair_missing(&bus) {
            eprintln!("greetings did not pair a device: {error}");
        }
        std::thread::sleep(LOOK_AGAIN);
    }
    if let Err(error) = stop_looking(&bus) {
        eprintln!("greetings did not stop looking for devices: {error}");
    }
}

#[derive(PartialEq)]
pub struct Pairing {
    pub simulate: bool,
    pub found: Callback<(), ()>,
}

impl Component for Pairing {
    fn render(&self) -> impl IntoElement {
        let simulate = self.simulate;
        let present = use_polled(LOOK_AGAIN, Present::default, move || match simulate {
            true => Present {
                keyboard: false,
                pointer: true,
            },
            false => present_in(Path::new(DEVICES)),
        });
        let shown = use_hook(|| Arc::new(AtomicBool::new(true)));
        use_drop({
            let shown = shown.clone();
            move || shown.store(false, Ordering::Relaxed)
        });
        use_hook(move || {
            if !simulate {
                std::thread::spawn(move || pair_while(&shown));
            }
        });
        let found = self.found.clone();
        use_side_effect(move || {
            if present.read().all() {
                found.call(());
            }
        });
        let present = *present.read();
        let row = |symbol, name: &'static str, found: bool| {
            let state = match found {
                true => tr!("greetings-pairing-connected"),
                false => tr!("greetings-pairing-looking"),
            };
            Row::new(name)
                .icon(row_symbol(symbol))
                .control(Text::new(state).foreground_style(ShapeStyle::Role(Role::SecondaryLabel)))
        };
        Form::new()
            .style(|style| FormStyle {
                padding: [0.0; 4],
                ..style
            })
            .section(
                Section::new()
                    .row(row(
                        Symbol::Keyboard,
                        tr!("greetings-pairing-keyboard"),
                        present.keyboard,
                    ))
                    .row(row(
                        Symbol::ComputerMouseFill,
                        tr!("greetings-pairing-mouse"),
                        present.pointer,
                    )),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_power_button_is_not_a_keyboard_and_a_touchpad_is_a_pointer() {
        let devices = std::env::temp_dir().join(format!("greetings-udev-{}", std::process::id()));
        std::fs::create_dir_all(&devices).unwrap();
        let write = |name: &str, text: &str| std::fs::write(devices.join(name), text).unwrap();
        write("c13:64", "I:1\nE:ID_INPUT=1\nE:ID_INPUT_KEY=1\n");
        write("c13:65", "E:ID_INPUT=1\nE:ID_INPUT_TOUCHPAD=1\n");
        write("c4:1", "E:ID_INPUT_KEYBOARD=1\n");
        let without_keyboard = present_in(&devices);
        write("c13:66", "E:ID_INPUT_KEYBOARD=1\n");
        let with_both = present_in(&devices);
        std::fs::remove_dir_all(&devices).unwrap();
        assert_eq!(
            without_keyboard,
            Present {
                keyboard: false,
                pointer: true
            }
        );
        assert!(with_both.all());
        assert!(present_in(&devices).all());
    }
}
