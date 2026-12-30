use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::ops::RangeInclusive;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::mouse_memory::{self, MouseMemory, Wanted};
use crate::{
    BTN_EXTRA, BTN_SIDE, FoundMouse, FreeSpin, LightColor, LightEffect, Mouse, MouseAbilities,
    MouseModel, Told, ratbag,
};

const LOGITECH: u16 = 0x046d;
const SHORT: u8 = 0x10;
const LONG: u8 = 0x11;
const LONG_SIZE: usize = 20;
const ERROR: u8 = 0xff;
const OLD_ERROR: u8 = 0x8f;
const REFUSED: io::ErrorKind = io::ErrorKind::ConnectionRefused;
const BUSY: io::ErrorKind = io::ErrorKind::ResourceBusy;
const BUSY_CODE: u8 = 8;
const BUSY_TRIES: usize = 4;
const BUSY_PAUSE: Duration = Duration::from_millis(50);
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
const EXTENDED_DPI: u16 = 0x2202;
const SEPARATE_Y: u8 = 1;
const LIFT_OFF: usize = 9;
const DPI_PAGES: u8 = 16;
const SMART_SHIFT: u16 = 0x2110;
const SMART_SHIFT_TUNABLE: u16 = 0x2111;
const REPORT_RATE: u16 = 0x8060;
const EXTENDED_REPORT_RATE: u16 = 0x8061;
const COLOR_LED_EFFECTS: u16 = 0x8070;
const RGB_EFFECTS: u16 = 0x8071;
const EVERY: u8 = 0xff;
const EFFECTS_BY_SOFTWARE: u8 = 1;
const ONBOARD_PROFILES: u16 = 0x8100;
const HOST_MODE: u8 = 2;
const FREE: u8 = 1;
const RATCHET: u8 = 2;
const ALWAYS_RATCHET: u8 = 0xff;
pub const DISABLED: u16 = 0;
pub const FIXED: u16 = 1;
pub const CYCLE: u16 = 3;
pub const BREATHING: u16 = 10;
const RIPPLE: u16 = 11;
const CORDED: u8 = 0xff;
const PING: u8 = 0x5a;
const IN_MEMORY: u8 = 0;
const VOLATILE: u8 = 1;
const WAIT: Duration = Duration::from_millis(400);

pub struct MouseLink {
    file: File,
    software: u8,
    index: u8,
    pub(crate) wait: Duration,
}

struct Rates {
    feature: u8,
    set: u8,
    offered: Vec<(u32, u8)>,
}

#[derive(Default)]
pub struct Reach {
    pub device: Option<MouseLink>,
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

impl MouseLink {
    fn open(node: &Path) -> io::Result<MouseLink> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(node)?;
        file.lock()?;
        Ok(MouseLink::over(file))
    }

    pub fn over(file: File) -> MouseLink {
        MouseLink {
            file,
            software: (std::process::id() % 15) as u8 + 1,
            index: CORDED,
            wait: WAIT,
        }
    }

    pub(crate) fn call(
        &mut self,
        feature: u8,
        function: u8,
        parameters: &[u8],
    ) -> io::Result<[u8; 16]> {
        for _ in 1..BUSY_TRIES {
            match self.call_once(feature, function, parameters) {
                Err(error) if error.kind() == BUSY => std::thread::sleep(BUSY_PAUSE),
                answered => return answered,
            }
        }
        self.call_once(feature, function, parameters)
    }

    fn call_once(&mut self, feature: u8, function: u8, parameters: &[u8]) -> io::Result<[u8; 16]> {
        self.software = self.software % 15 + 1;
        let asked = function << 4 | self.software;
        let mut request = [0u8; LONG_SIZE];
        request[..4].copy_from_slice(&[LONG, self.index, feature, asked]);
        request[4..4 + parameters.len()].copy_from_slice(parameters);
        self.file.write_all(&request)?;
        let started = Instant::now();
        let mut reply = [0u8; LONG_SIZE];
        while let Some(left) = self.wait.checked_sub(started.elapsed())
            && self.readable(left)?
        {
            if self.file.read(&mut reply)? < 7 || ![SHORT, LONG].contains(&reply[0]) {
                continue;
            }
            match reply[2..5] {
                [ERROR, failed, about]
                    if failed == feature && about == asked && reply[5] == BUSY_CODE =>
                {
                    return Err(BUSY.into());
                }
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

    pub(crate) fn feature(&mut self, id: u16) -> Option<u8> {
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

    pub fn abilities(&mut self) -> MouseAbilities {
        MouseAbilities {
            levels: match self.feature(ADJUSTABLE_DPI).or(self.feature(EXTENDED_DPI)) {
                Some(_) => mouse_memory::LEVELS,
                None => 0,
            },
            report_rates: self
                .rates()
                .map(|rates| rates.offered.into_iter().map(|(hertz, _)| hertz).collect())
                .unwrap_or_default(),
            free_spin: self.feature(SMART_SHIFT).is_some()
                || self.feature(SMART_SHIFT_TUNABLE).is_some(),
            lights: self.lamps().is_some(),
            memory: match self.saves() {
                true => MouseMemory::IfChosen,
                false => MouseMemory::Closed,
            },
        }
    }

    fn heard(&mut self) -> Heard {
        let named = self.feature(DEVICE_NAME);
        Heard {
            abilities: self.abilities(),
            name: named.and_then(|feature| self.name(feature)),
            kind: named.and_then(|feature| Some(self.call(feature, 2, &[]).ok()?[0])),
            controls: self.controls(),
            thumb_wheel: self.feature(THUMB_WHEEL).is_some(),
        }
    }

    pub fn speeds(&mut self) -> io::Result<Vec<u32>> {
        let feature = self
            .feature(ADJUSTABLE_DPI)
            .ok_or(io::ErrorKind::Unsupported)?;
        Ok(dpis(&self.call(feature, 1, &[0])?[1..]))
    }

    fn set_speed(&mut self, wanted: u32) -> io::Result<()> {
        if let Some(feature) = self.feature(ADJUSTABLE_DPI) {
            let [high, low] = (nearest(&self.speeds()?, wanted) as u16).to_be_bytes();
            return self.call(feature, 3, &[0, high, low]).map(drop);
        }
        let Some(feature) = self.feature(EXTENDED_DPI) else {
            return Ok(());
        };
        let mut listed = Vec::new();
        for page in 0..DPI_PAGES {
            listed.extend_from_slice(&self.call(feature, 2, &[0, 0, page])?[3..]);
            if listed.as_chunks().0.contains(&[0, 0]) {
                break;
            }
        }
        let [high, low] = (nearest(&dpis(&listed), wanted) as u16).to_be_bytes();
        let [_, _, able, ..] = self.call(feature, 1, &[0])?;
        let [y_high, y_low] = match able & SEPARATE_Y {
            0 => [0, 0],
            _ => [high, low],
        };
        let lift_off = self.call(feature, 5, &[0])?[LIFT_OFF];
        self.call(feature, 6, &[0, high, low, y_high, y_low, lift_off])
            .map(drop)
    }

    fn rates(&mut self) -> Option<Rates> {
        if let Some(feature) = self.feature(REPORT_RATE) {
            let [listed, ..] = self.call(feature, 0, &[]).ok()?;
            return Some(Rates {
                feature,
                set: 2,
                offered: (1..=8u8)
                    .rev()
                    .filter(|milliseconds| listed >> (milliseconds - 1) & 1 == 1)
                    .map(|milliseconds| (1000 / u32::from(milliseconds), milliseconds))
                    .collect(),
            });
        }
        let feature = self.feature(EXTENDED_REPORT_RATE)?;
        let [_, listed, ..] = self.call(feature, 1, &[]).ok()?;
        Some(Rates {
            feature,
            set: 3,
            offered: (0..=6u8)
                .filter(|index| listed >> index & 1 == 1)
                .map(|index| (125 << index, index))
                .collect(),
        })
    }

    fn set_report_rate(&mut self, wanted: u32) -> io::Result<()> {
        let Some(rates) = self.rates() else {
            return Ok(());
        };
        let code = closest(&rates.offered, wanted).ok_or(io::ErrorKind::Unsupported)?;
        self.call(rates.feature, rates.set, &[code]).map(drop)
    }

    pub fn report_milliseconds(&mut self, wanted: u32) -> Option<u8> {
        self.feature(REPORT_RATE)?;
        closest(&self.rates()?.offered, wanted)
    }

    fn lamps(&mut self) -> Option<(u8, bool)> {
        match self.feature(COLOR_LED_EFFECTS) {
            Some(feature) => Some((feature, false)),
            None => self.feature(RGB_EFFECTS).map(|feature| (feature, true)),
        }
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

    fn set_lights(&mut self, look: Look) -> io::Result<()> {
        let Some((feature, newer)) = self.lamps() else {
            return Ok(());
        };
        let zones = if newer {
            let [_, control, events, ..] = self.call(feature, 5, &[0])?;
            self.call(feature, 5, &[1, control | EFFECTS_BY_SOFTWARE, events])?;
            self.call(feature, 0, &[EVERY, EVERY, 0])?[2]
        } else {
            self.call(feature, 0, &[])?[0]
        };
        for zone in 0..zones {
            let count = match newer {
                true => self.call(feature, 0, &[zone, EVERY, 0])?[4],
                false => self.call(feature, 1, &[zone])?[3],
            };
            let mut fallback = None;
            let mut chosen = None;
            for index in 0..count {
                let info = match newer {
                    true => self.call(feature, 0, &[zone, index, 0])?,
                    false => self.call(feature, 2, &[zone, index])?,
                };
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
            let (set, kept) = match newer {
                true => (1, VOLATILE),
                false => (3, IN_MEMORY),
            };
            request.push(kept);
            self.call(feature, set, &request)?;
        }
        Ok(())
    }

    pub fn apply(&mut self, model: &MouseModel, chosen: &toml::Table, look: Look, saved: bool) {
        let wanted = Wanted::of(model, chosen);
        let lights = chosen.keys().any(|key| key.starts_with("light"));
        if saved {
            tried("its own profile", self.follow_profile());
        } else {
            let host = !wanted.is_empty() || lights && self.lamps().is_some_and(|(_, newer)| newer);
            if host && let Some(onboard) = self.feature(ONBOARD_PROFILES) {
                tried("host mode", self.call(onboard, 1, &[HOST_MODE]).map(drop));
            }
            if let Some(speed) = wanted.levels.get(wanted.level) {
                tried("speed", self.set_speed(*speed));
            }
            if let Some(rate) = wanted.report_rate {
                tried("report rate", self.set_report_rate(rate));
            }
        }
        if chosen.contains_key("free-spin") {
            tried("free spin", self.set_free_spin(model.free_spin));
        }
        if lights {
            tried("lights", self.set_lights(look));
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct Look {
    pub effect: u16,
    pub color: [u8; 3],
    pub intensity: u8,
}

impl Look {
    pub fn of(model: &MouseModel, accent: [u8; 3], display_lit: bool) -> Look {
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

pub fn tried(what: &str, outcome: io::Result<()>) {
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

fn closest(offered: &[(u32, u8)], wanted: u32) -> Option<u8> {
    offered
        .iter()
        .min_by_key(|(hertz, _)| hertz.abs_diff(wanted))
        .map(|(_, code)| *code)
}

pub fn nearest(values: &[u32], wanted: u32) -> u32 {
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
    let Ok(mut device) = MouseLink::open(node) else {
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

pub fn reach_mouse(mouse: &FoundMouse) -> Reach {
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
    if ratbag::knows(mouse.vendor) {
        return ratbag::ask(mouse);
    }
    let Reach { device, paired } = reach_mouse(mouse);
    let heard = device.map(|mut device| device.heard());
    take(mouse, paired, heard);
}

struct Chosen {
    mouse: FoundMouse,
    model: MouseModel,
    keys: toml::Table,
}

fn chosen_mice() -> Vec<Chosen> {
    let stored = crate::table("mouse");
    let settings = Mouse::load();
    crate::mice(&crate::input_devices())
        .into_iter()
        .filter_map(|mouse| {
            let model = settings.model(mouse.vendor, mouse.product);
            if !model.is_some_and(|model| model.save_on_mouse) {
                mouse_memory::forget(&mouse);
            }
            let keys = stored
                .get("models")?
                .get(mouse.model_key())?
                .as_table()?
                .clone();
            Some(Chosen {
                model: model?.clone(),
                keys,
                mouse,
            })
        })
        .collect()
}

fn accent() -> [u8; 3] {
    let accent = crate::appearance().accent;
    [accent.r, accent.g, accent.b].map(|channel| (channel * 255.0).round() as u8)
}

pub fn apply_to_mice(display_lit: bool) {
    let accent = accent();
    for Chosen { mouse, model, keys } in chosen_mice() {
        if let Some(mut device) = reach_mouse(&mouse).device {
            let saved = model.save_on_mouse && !mouse_memory::failed(&mouse) && device.saves();
            device.apply(&model, &keys, Look::of(&model, accent, display_lit), saved);
        }
    }
}

pub fn save_on_mice(display_lit: bool) {
    let accent = accent();
    for Chosen { mouse, model, keys } in chosen_mice() {
        let mut wanted = Wanted::of(&model, &keys);
        let look = Look::of(&model, accent, true);
        let by_ratbag = ratbag::knows(mouse.vendor);
        if by_ratbag && keys.keys().any(|key| key.starts_with("light")) {
            wanted.lights = Some(look);
        }
        if !model.save_on_mouse || wanted.is_empty() || mouse_memory::tried(&mouse, &wanted) {
            continue;
        }
        if by_ratbag {
            if let Some(reached) = ratbag::reach(&mouse) {
                mouse_memory::attempt(&mouse, &wanted, || ratbag::save(&reached, &wanted));
            }
            continue;
        }
        let Some(mut device) = reach_mouse(&mouse).device else {
            continue;
        };
        if device.saves()
            && !mouse_memory::attempt(&mouse, &wanted, || device.save(&mouse, &wanted))
        {
            device.apply(&model, &keys, Look::of(&model, accent, display_lit), false);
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
