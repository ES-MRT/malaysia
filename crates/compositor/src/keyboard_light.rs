use std::path::Path;
use std::time::Duration;

use config::{KEYBOARD_LED, LEDS};
use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::calloop::channel::{self, Event};
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::OwnedValue;

use crate::state::State;

const SENSOR_PROXY: &str = "net.hadess.SensorProxy";
const SENSOR_PROXY_PATH: &str = "/net/hadess/SensorProxy";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const BRIGHT_ABOVE_LUX: f64 = 20.0;
const DARK_BELOW_LUX: f64 = 15.0;

#[derive(Default)]
pub struct KeyboardLight {
    pub idle_off: bool,
    bright: bool,
    level_before_off: Option<u32>,
}

fn bright_after(bright: bool, lux: f64) -> bool {
    match bright {
        true => lux >= DARK_BELOW_LUX,
        false => lux > BRIGHT_ABOVE_LUX,
    }
}

fn keyboard_light() -> Option<(String, u32)> {
    std::fs::read_dir(LEDS).ok()?.flatten().find_map(|led| {
        let name = led.file_name().into_string().ok()?;
        let level = std::fs::read_to_string(Path::new(LEDS).join(&name).join("brightness"));
        let level = level.ok()?.trim().parse().ok()?;
        name.contains(KEYBOARD_LED).then_some((name, level))
    })
}

impl State {
    pub fn keyboard_light_off_after(&self) -> Option<Duration> {
        let seconds = self.keyboard.turn_backlight_off_after;
        (seconds > 0 && !self.keyboard_light.idle_off).then(|| Duration::from_secs(seconds.into()))
    }

    pub fn settle_keyboard_light(&mut self) {
        let Some(logind) = &self.lock.logind else {
            return;
        };
        let light = &mut self.keyboard_light;
        let off = light.idle_off || light.bright && self.keyboard.adjust_backlight_in_low_light;
        match (off, light.level_before_off) {
            (true, None) => {
                if let Some((name, level)) = keyboard_light().filter(|(_, level)| *level > 0) {
                    light.level_before_off = Some(level);
                    logind.set_brightness("leds", &name, 0);
                }
            }
            (false, Some(level)) => {
                light.level_before_off = None;
                if let Some((name, _)) = keyboard_light().filter(|(_, level)| *level == 0) {
                    logind.set_brightness("leds", &name, level);
                }
            }
            _ => {}
        }
    }

    pub fn turn_keyboard_light_off(&mut self) {
        self.keyboard_light.idle_off = true;
        self.settle_keyboard_light();
    }

    fn follow_lux(&mut self, lux: f64) {
        let bright = bright_after(self.keyboard_light.bright, lux);
        if bright != self.keyboard_light.bright {
            self.keyboard_light.bright = bright;
            self.settle_keyboard_light();
        }
    }
}

pub fn follow_ambient_light(handle: &LoopHandle<'static, State>) -> zbus::Result<()> {
    let connection = Connection::system()?;
    let has_light: bool = sensor_property(&connection, "HasAmbientLight")?;
    let unit: String = sensor_property(&connection, "LightLevelUnit")?;
    if !has_light || unit != "lux" {
        return Ok(());
    }
    connection.call_method(
        Some(SENSOR_PROXY),
        SENSOR_PROXY_PATH,
        Some(SENSOR_PROXY),
        "ClaimLight",
        &(),
    )?;
    let signals = MessageIterator::for_match_rule(
        MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(SENSOR_PROXY)?
            .path(SENSOR_PROXY_PATH)?
            .interface(PROPERTIES)?
            .member("PropertiesChanged")?
            .build(),
        &connection,
        None,
    )?;
    let (levels, received) = channel::channel();
    handle
        .insert_source(received, |event, _, state| {
            if let Event::Msg(lux) = event {
                state.follow_lux(lux);
            }
        })
        .map_err(|error| zbus::Error::Failure(error.to_string()))?;
    std::thread::spawn(move || {
        let send = || match sensor_property::<f64>(&connection, "LightLevel") {
            Ok(lux) => _ = levels.send(lux),
            Err(error) => tracing::warn!(%error, "the ambient light is no longer followed"),
        };
        send();
        for _ in signals {
            send();
        }
    });
    Ok(())
}

fn sensor_property<T: TryFrom<OwnedValue, Error = zbus::zvariant::Error>>(
    connection: &Connection,
    name: &str,
) -> zbus::Result<T> {
    let value: OwnedValue = connection
        .call_method(
            Some(SENSOR_PROXY),
            SENSOR_PROXY_PATH,
            Some(PROPERTIES),
            "Get",
            &(SENSOR_PROXY, name),
        )?
        .body()
        .deserialize()?;
    Ok(value.try_into()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_turns_off_above_twenty_lux_and_on_again_only_below_fifteen() {
        assert!(!bright_after(false, 20.0));
        assert!(bright_after(false, 20.5));
        assert!(bright_after(true, 15.0));
        assert!(bright_after(true, 17.0));
        assert!(!bright_after(true, 14.9));
    }
}
