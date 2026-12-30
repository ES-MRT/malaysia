use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::ops::RangeInclusive;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::{
    BTN_EXTRA, BTN_SIDE, FoundMouse, FreeSpin, LightColor, LightEffect, Mouse, MouseAbilities,
    MouseModel, Told,
};

const LOGITECH: u16 = 0x046d;
const SHORT: u8 = 0x10;
const LONG: u8 = 0x11;
const LONG_SIZE: usize = 20;
const ERROR: u8 = 0xff;
const OLD_ERROR: u8 = 0x8f;
const REFUSED: io::ErrorKind = io::ErrorKind::ConnectionRefused;
const DEVICE_NAME: u16 = 0x0005;
const CONTROLS: u16 = 0x1b04;
const THUMB_WHEEL: u16 = 0x2150;
const POINTING: [u8; 3] = [3, 4, 5];
const TRACKBALL: u8 = 5;
const VIRTUAL: u8 = 0x80;
const BACK_CONTROLS: [u16; 2] = [0x53, 0x54];
const FORWARD_CONTROLS: [u16; 2] = [0x56, 0x57];
const TILT_CONTROLS: RangeInclusive<u16> = 0x5a..=0x5d;
const SPEED_CONTROLS: [u16; 2] = [0xed, 0xfd];
const RECEIVER_SLOTS: RangeInclusive<u8> = 1..=6;
const ADJUSTABLE_DPI: u16 = 0x2201;
const SMART_SHIFT: u16 = 0x2110;
const SMART_SHIFT_TUNABLE: u16 = 0x2111;
const REPORT_RATE: u16 = 0x8060;
const COLOR_LED_EFFECTS: u16 = 0x8070;
const ONBOARD_PROFILES: u16 = 0x8100;
const HOST_MODE: u8 = 2;
const FREE: u8 = 1;
const RATCHET: u8 = 2;
const ALWAYS_RATCHET: u8 = 0xff;
const DISABLED: u16 = 0;
const FIXED: u16 = 1;
const CYCLE: u16 = 3;
const BREATHING: u16 = 10;
const RIPPLE: u16 = 11;
const CORDED: u8 = 0xff;
const PING: u8 = 0x5a;
const IN_MEMORY: u8 = 0;
const WAIT: Duration = Duration::from_millis(400);

struct Device {
    file: File,
    software: u8,
    index: u8,
}

#[derive(Default)]
struct Reach {
    device: Option<Device>,
    paired: bool,
}

#[derive(Debug, Default, PartialEq)]
struct Heard {
    abilities: MouseAbilities,
    name: Option<String>,
    kind: Option<u8>,
    controls: Vec<(u16, u8)>,
    thumb_wheel: bool,
}

impl Device {
    fn open(node: &Path) -> io::Result<Device> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(node)?;
        let software = (std::process::id() % 15) as u8 + 1;
        Ok(Device {
            file,
            software,
            index: CORDED,
        })
    }

    fn call(&mut self, feature: u8, function: u8, parameters: &[u8]) -> io::Result<[u8; 16]> {
        self.software = self.software % 15 + 1;
        let asked = function << 4 | self.software;
        let mut request = [0u8; LONG_SIZE];
        request[..4].copy_from_slice(&[LONG, self.index, feature, asked]);
        request[4..4 + parameters.len()].copy_from_slice(parameters);
        self.file.write_all(&request)?;
        let started = Instant::now();
        let mut reply = [0u8; LONG_SIZE];
        while let Some(left) = WAIT.checked_sub(started.elapsed())
            && self.readable(left)?
        {
            if self.file.read(&mut reply)? < 7 || ![SHORT, LONG].contains(&reply[0]) {
                continue;
            }
            match reply[2..5] {
                [ERROR | OLD_ERROR, failed, about] if failed == feature && about == asked => {
                    return Err(io::Error::new(REFUSED, format!("HID++ error {}", reply[5])));
                }
                [answered, about, ..] if answered == feature && about == asked => {
                    let mut answer = [0u8; 16];
                    answer.copy_from_slice(&reply[4..]);
                    return Ok(answer);
                }
                _ => {}
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }

    fn readable(&self, left: Duration) -> io::Result<bool> {
        let mut wanted = libc::pollfd {
            fd: self.file.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        match unsafe { libc::poll(&mut wanted, 1, left.as_millis() as libc::c_int) } {
            -1 => Err(io::Error::last_os_error()),
            ready => Ok(ready > 0),
        }
    }

    fn feature(&mut self, id: u16) -> Option<u8> {
        let [index, ..] = self.call(0, 0, &id.to_be_bytes()).ok()?;
        (index != 0).then_some(index)
    }

    fn ping(&mut self) -> io::Result<()> {
        self.call(0, 1, &[0, 0, PING]).map(drop)
    }

    fn points(&mut self) -> bool {
        match self.feature(DEVICE_NAME) {
            Some(feature) => self
                .call(feature, 2, &[])
                .is_ok_and(|[kind, ..]| POINTING.contains(&kind)),
            None => true,
        }
    }

    fn name(&mut self, feature: u8) -> Option<String> {
        let [count, ..] = self.call(feature, 0, &[]).ok()?;
        let mut name = Vec::new();
        while name.len() < usize::from(count) {
            let chunk = self.call(feature, 1, &[name.len() as u8]).ok()?;
            name.extend_from_slice(&chunk[..(usize::from(count) - name.len()).min(chunk.len())]);
        }
        let name = String::from_utf8_lossy(&name)
            .trim_matches(['\0', ' '])
            .to_owned();
        (!name.is_empty()).then_some(name)
    }

    fn controls(&mut self) -> Vec<(u16, u8)> {
        let Some(feature) = self.feature(CONTROLS) else {
            return Vec::new();
        };
        let Ok([count, ..]) = self.call(feature, 0, &[]) else {
            return Vec::new();
        };
        (0..count)
            .filter_map(|index| {
                let info = self.call(feature, 1, &[index]).ok()?;
                Some((u16::from_be_bytes([info[0], info[1]]), info[4]))
            })
            .collect()
    }

    fn heard(&mut self) -> Heard {
        let named = self.feature(DEVICE_NAME);
        Heard {
            abilities: MouseAbilities {
                speed: self.feature(ADJUSTABLE_DPI).is_some(),
                report_rate: self.feature(REPORT_RATE).is_some(),
                free_spin: self.feature(SMART_SHIFT).is_some()
                    || self.feature(SMART_SHIFT_TUNABLE).is_some(),
                lights: self.feature(COLOR_LED_EFFECTS).is_some(),
            },
            name: named.and_then(|feature| self.name(feature)),
            kind: named.and_then(|feature| Some(self.call(feature, 2, &[]).ok()?[0])),
            controls: self.controls(),
            thumb_wheel: self.feature(THUMB_WHEEL).is_some(),
        }
    }

    fn set_speed(&mut self, feature: u8, wanted: u32) -> io::Result<()> {
        let listed = self.call(feature, 1, &[0])?;
        let dpi = nearest(&dpis(&listed[1..]), wanted) as u16;
        let [high, low] = dpi.to_be_bytes();
        self.call(feature, 3, &[0, high, low]).map(drop)
    }

    fn set_report_rate(&mut self, feature: u8, wanted: u32) -> io::Result<()> {
        let [listed, ..] = self.call(feature, 0, &[])?;
        let milliseconds = (1..=8u32)
            .filter(|milliseconds| listed >> (milliseconds - 1) & 1 == 1)
            .min_by_key(|milliseconds| (1000 / milliseconds).abs_diff(wanted))
            .ok_or(io::ErrorKind::Unsupported)?;
        self.call(feature, 2, &[milliseconds as u8]).map(drop)
    }

    fn set_free_spin(&mut self, free_spin: FreeSpin) -> io::Result<()> {
        let (feature, set, default_at) = match self.feature(SMART_SHIFT) {
            Some(feature) => (feature, 1, 2),
            None => match self.feature(SMART_SHIFT_TUNABLE) {
                Some(feature) => (feature, 2, 1),
                None => return Ok(()),
            },
        };
        let default = self.call(feature, 0, &[])?[default_at];
        let (mode, disengage) = match free_spin {
            FreeSpin::Fast => (RATCHET, default),
            FreeSpin::Always => (FREE, 0),
            FreeSpin::Never => (RATCHET, ALWAYS_RATCHET),
        };
        self.call(feature, set, &[mode, disengage, 0]).map(drop)
    }

    fn set_lights(&mut self, feature: u8, look: Look) -> io::Result<()> {
        let [zones, ..] = self.call(feature, 0, &[])?;
        for zone in 0..zones {
            let count = self.call(feature, 1, &[zone])?[3];
            let mut fallback = None;
            let mut chosen = None;
            for index in 0..count {
                let info = self.call(feature, 2, &[zone, index])?;
                let effect = u16::from_be_bytes([info[2], info[3]]);
                let period = u16::from_be_bytes([info[6], info[7]]);
                if effect == look.effect {
                    chosen = Some((index, effect, period));
                }
                if effect == FIXED {
                    fallback = Some((index, effect, period));
                }
            }
            let Some((index, effect, period)) = chosen.or(fallback) else {
                continue;
            };
            let mut request = vec![zone, index];
            request.extend(look.parameters(effect, period));
            request.push(IN_MEMORY);
            self.call(feature, 3, &request)?;
        }
        Ok(())
    }

    fn apply(&mut self, model: &MouseModel, chosen: &toml::Table, look: Look) {
        let speed = chosen.contains_key("speed-levels") || chosen.contains_key("speed-level");
        let rate = chosen.contains_key("report-rate");
        if (speed || rate)
            && let Some(onboard) = self.feature(ONBOARD_PROFILES)
        {
            tried("host mode", self.call(onboard, 1, &[HOST_MODE]).map(drop));
        }
        if speed && let Some(feature) = self.feature(ADJUSTABLE_DPI) {
            let level =
                (model.speed_level as usize).min(model.speed_levels.len().saturating_sub(1));
            if let Some(wanted) = model.speed_levels.get(level) {
                tried("speed", self.set_speed(feature, *wanted));
            }
        }
        if rate && let Some(feature) = self.feature(REPORT_RATE) {
            tried(
                "report rate",
                self.set_report_rate(feature, model.report_rate),
            );
        }
        if chosen.contains_key("free-spin") {
            tried("free spin", self.set_free_spin(model.free_spin));
        }
        if chosen.keys().any(|key| key.starts_with("light"))
            && let Some(feature) = self.feature(COLOR_LED_EFFECTS)
        {
            tried("lights", self.set_lights(feature, look));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    effect: u16,
    color: [u8; 3],
    intensity: u8,
}

impl Look {
    fn of(model: &MouseModel, accent: [u8; 3], display_lit: bool) -> Look {
        let off =
            model.light_color == LightColor::Off || model.lights_off_with_display && !display_lit;
        let effect = match (model.light_color, model.light_effect) {
            _ if off => DISABLED,
            (LightColor::Multicolor, _) | (_, LightEffect::Wave) => CYCLE,
            (_, LightEffect::Steady) => FIXED,
            (_, LightEffect::Breathe) => BREATHING,
            (_, LightEffect::OnPress) => RIPPLE,
        };
        let brightness = model.light_brightness.clamp(0.0, 1.0);
        Look {
            effect,
            color: match off {
                true => [0; 3],
                false => accent,
            },
            intensity: (brightness * 100.0).round().max(1.0) as u8,
        }
    }

    fn parameters(&self, effect: u16, period: u16) -> [u8; 10] {
        let [red, green, blue] = self.color;
        let [high, low] = period.to_be_bytes();
        let scaled = self
            .color
            .map(|value| (f32::from(value) * f32::from(self.intensity) / 100.0).round() as u8);
        match effect {
            FIXED => [scaled[0], scaled[1], scaled[2], 0, 0, 0, 0, 0, 0, 0],
            CYCLE => [0, 0, 0, 0, 0, high, low, self.intensity, 0, 0],
            BREATHING => [red, green, blue, high, low, 0, self.intensity, 0, 0, 0],
            RIPPLE => [red, green, blue, 0, high, low, 0, 0, 0, 0],
            _ => [0; 10],
        }
    }
}

fn tried(what: &str, outcome: io::Result<()>) {
    if let Err(error) = outcome {
        tracing::warn!(%error, what, "the mouse did not take a setting");
    }
}

fn dpis(words: &[u8]) -> Vec<u32> {
    let mut found: Vec<u32> = Vec::new();
    let mut step = None;
    for pair in words.as_chunks::<2>().0 {
        let word = u32::from(u16::from_be_bytes(*pair));
        match word {
            0 => break,
            0xe000.. => step = Some(word - 0xe000),
            _ => {
                if let (Some(step), Some(&low)) = (step.take(), found.last()) {
                    found.extend((low + step..word).step_by(step.max(1) as usize));
                }
                found.push(word);
            }
        }
    }
    found
}

fn nearest(values: &[u32], wanted: u32) -> u32 {
    values
        .iter()
        .copied()
        .min_by_key(|value| value.abs_diff(wanted))
        .unwrap_or(wanted)
}

fn nodes(mouse: &FoundMouse) -> Vec<PathBuf> {
    let Ok(own) = std::fs::canonicalize(format!("/sys{}/device", mouse.sysfs)) else {
        return Vec::new();
    };
    let identity = format!(
        "{:04X}:{:04X}:{:04X}.",
        mouse.bus, mouse.vendor, mouse.product
    );
    let family = own.parent().and_then(Path::parent).map(Path::to_path_buf);
    let mut found: Vec<(bool, PathBuf)> = std::fs::read_dir("/sys/class/hidraw")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|node| {
            let device = std::fs::canonicalize(node.path().join("device")).ok()?;
            let named = device.file_name()?.to_str()?.starts_with(&identity);
            let related = family
                .as_ref()
                .is_some_and(|family| device.starts_with(family));
            (named && related).then(|| (device != own, Path::new("/dev").join(node.file_name())))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, node)| node).collect()
}

fn reach(node: &Path) -> Reach {
    let Ok(mut device) = Device::open(node) else {
        return Reach::default();
    };
    match device.ping() {
        Ok(()) if device.points() => {
            return Reach {
                device: Some(device),
                paired: false,
            };
        }
        Err(error) if error.kind() != REFUSED => return Reach::default(),
        _ => {}
    }
    let pointers: Vec<u8> = RECEIVER_SLOTS
        .filter(|slot| {
            device.index = *slot;
            device.ping().is_ok() && device.points()
        })
        .collect();
    Reach {
        device: match pointers[..] {
            [only] => {
                device.index = only;
                Some(device)
            }
            _ => None,
        },
        paired: true,
    }
}

fn reach_mouse(mouse: &FoundMouse) -> Reach {
    if mouse.vendor != LOGITECH {
        return Reach::default();
    }
    nodes(mouse)
        .iter()
        .map(|node| reach(node))
        .find(|reach| reach.device.is_some() || reach.paired)
        .unwrap_or_default()
}

fn take(mouse: &mut FoundMouse, paired: bool, heard: Option<Heard>) {
    if paired && !mouse.paired {
        mouse.paired = true;
        mouse.buttons.clear();
        mouse.sideways = false;
        mouse.side_keys = None;
    }
    let Some(heard) = heard else {
        return;
    };
    mouse.abilities = heard.abilities;
    if let Some(name) = heard.name {
        mouse.name = name;
    }
    for (control, _) in heard
        .controls
        .iter()
        .filter(|(_, flags)| flags & VIRTUAL == 0)
    {
        let code = match control {
            control if BACK_CONTROLS.contains(control) => BTN_SIDE,
            control if FORWARD_CONTROLS.contains(control) => BTN_EXTRA,
            control if TILT_CONTROLS.contains(control) => {
                mouse.sideways = true;
                continue;
            }
            _ => continue,
        };
        if !mouse.buttons.contains(&code) {
            mouse.buttons.push(code);
        }
    }
    mouse.buttons.sort_unstable();
    mouse.sideways |= heard.thumb_wheel;
    mouse.told = Some(Told {
        trackball: heard.kind == Some(TRACKBALL),
        thumb_wheel: heard.thumb_wheel,
        speed_switch: heard
            .controls
            .iter()
            .any(|(control, _)| SPEED_CONTROLS.contains(control)),
    });
}

pub fn ask_mouse(mouse: &mut FoundMouse) {
    let Reach { device, paired } = reach_mouse(mouse);
    let heard = device.map(|mut device| device.heard());
    take(mouse, paired, heard);
}

pub fn apply_to_mice(display_lit: bool) {
    let stored = crate::table("mouse");
    let settings = Mouse::load();
    let accent = crate::appearance().accent;
    let accent = [accent.r, accent.g, accent.b].map(|channel| (channel * 255.0).round() as u8);
    for mouse in crate::mice(&crate::input_devices()) {
        let chosen = stored
            .get("models")
            .and_then(|models| models.get(mouse.model_key()))
            .and_then(toml::Value::as_table);
        let (Some(chosen), Some(model)) = (chosen, settings.model(mouse.vendor, mouse.product))
        else {
            continue;
        };
        if let Some(mut device) = reach_mouse(&mouse).device {
            device.apply(model, chosen, Look::of(model, accent, display_lit));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BTN_FORWARD, BTN_LEFT};

    #[test]
    fn a_dpi_list_with_a_step_marker_spreads_into_every_value_between_its_ends() {
        let words = [
            0x01, 0x90, 0xe0, 0x64, 0x05, 0x14, 0x06, 0x40, 0, 0, 0x03, 0x20,
        ];
        assert_eq!(
            dpis(&words),
            [400, 500, 600, 700, 800, 900, 1000, 1100, 1200, 1300, 1600]
        );
        assert_eq!(nearest(&dpis(&words), 1500), 1600);
        assert_eq!(nearest(&[], 1500), 1500);
    }

    #[test]
    fn behind_a_receiver_only_the_buttons_the_mouse_reports_are_kept_and_virtual_ones_are_not() {
        let mut mouse = FoundMouse {
            name: "Logitech USB Receiver Mouse".into(),
            buttons: vec![BTN_LEFT, BTN_SIDE, BTN_EXTRA, BTN_FORWARD],
            sideways: true,
            side_keys: Some("event4".into()),
            ..FoundMouse::default()
        };
        let heard = Heard {
            name: Some("Lab Anywhere".into()),
            kind: Some(TRACKBALL),
            controls: vec![(0x50, 1), (0x53, 0x31), (0xed, 0x30), (0x56, VIRTUAL)],
            ..Heard::default()
        };
        take(&mut mouse, true, Some(heard));
        assert_eq!(mouse.name, "Lab Anywhere");
        assert_eq!(mouse.buttons, [BTN_SIDE]);
        assert!(mouse.paired && !mouse.sideways && mouse.side_keys.is_none());
        assert_eq!(
            mouse.told,
            Some(Told {
                trackball: true,
                thumb_wheel: false,
                speed_switch: true
            })
        );
        let mut corded = FoundMouse {
            buttons: vec![BTN_LEFT, BTN_EXTRA],
            ..FoundMouse::default()
        };
        let thumb = Heard {
            controls: vec![(0x53, 0x31), (0x5b, 0x31)],
            thumb_wheel: true,
            ..Heard::default()
        };
        take(&mut corded, false, Some(thumb));
        assert_eq!(corded.buttons, [BTN_LEFT, BTN_SIDE, BTN_EXTRA]);
        assert!(corded.sideways && !corded.paired);
        let mut silent = FoundMouse {
            buttons: vec![BTN_SIDE],
            ..FoundMouse::default()
        };
        take(&mut silent, true, None);
        assert!(silent.buttons.is_empty() && silent.told.is_none());
    }

    #[test]
    fn lights_turn_into_the_effect_and_parameters_the_mouse_understands() {
        let model = MouseModel {
            light_brightness: 0.5,
            ..MouseModel::default()
        };
        let steady = Look::of(&model, [200, 100, 0], true);
        assert_eq!(steady.effect, FIXED);
        assert_eq!(steady.parameters(FIXED, 0)[..4], [100, 50, 0, 0]);
        assert_eq!(Look::of(&model, [200, 100, 0], false).effect, DISABLED);
        let breathing = Look::of(
            &MouseModel {
                light_effect: LightEffect::Breathe,
                ..model.clone()
            },
            [200, 100, 0],
            true,
        );
        assert_eq!(
            breathing.parameters(BREATHING, 3000),
            [200, 100, 0, 0x0b, 0xb8, 0, 50, 0, 0, 0]
        );
        let multicolor = MouseModel {
            light_color: LightColor::Multicolor,
            lights_off_with_display: false,
            ..model
        };
        assert_eq!(Look::of(&multicolor, [0; 3], false).effect, CYCLE);
    }
}
