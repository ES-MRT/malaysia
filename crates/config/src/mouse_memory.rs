use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::hidpp::{Look, MouseLink, nearest, reach_mouse};
use crate::{FoundMouse, MouseModel};

pub const LEVELS: usize = 5;
const ADJUSTABLE_DPI: u16 = 0x2201;
const ONBOARD_PROFILES: u16 = 0x8100;
const MEMORY_MODEL: u8 = 1;
const PROFILE_FORMATS: std::ops::RangeInclusive<u8> = 1..=5;
const MACRO_FORMAT: u8 = 1;
const SECTOR_SIZES: [u16; 2] = [255, 256];
const DIRECTORY: u16 = 0;
const ENABLED: u8 = 1;
const OWN_MODE: u8 = 1;
const CHUNK: usize = 16;
const REPORT_INTERVAL: usize = 0;
const DEFAULT_LEVEL: usize = 1;
const SHIFT_LEVEL: usize = 2;
const FIRST_LEVEL: usize = 3;
const CHECKSUM: usize = 2;
const WRITE_WAIT: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum MouseMemory {
    #[default]
    Closed,
    IfChosen,
    Always,
    NeedsRatbag,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Wanted {
    pub levels: Vec<u32>,
    pub level: usize,
    pub report_rate: Option<u32>,
    pub lights: Option<Look>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
enum Outcome {
    Writing,
    Done,
    Failed,
}

#[derive(Deserialize, Serialize)]
struct Attempt {
    outcome: Outcome,
    wanted: Wanted,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Saved {
    pub failed: bool,
    pub can_put_back: bool,
}

struct Memory {
    feature: u8,
    sectors: u16,
    size: usize,
}

impl Wanted {
    pub fn of(model: &MouseModel, chosen: &toml::Table) -> Wanted {
        let speed = chosen.contains_key("speed-levels") || chosen.contains_key("speed-level");
        let levels = match speed {
            true => model.speed_levels.clone(),
            false => Vec::new(),
        };
        Wanted {
            level: (model.speed_level as usize).min(levels.len().saturating_sub(1)),
            levels,
            report_rate: chosen
                .contains_key("report-rate")
                .then_some(model.report_rate),
            lights: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.levels.is_empty() && self.report_rate.is_none() && self.lights.is_none()
    }
}

impl MouseLink {
    fn memory(&mut self) -> io::Result<Memory> {
        let feature = self
            .feature(ONBOARD_PROFILES)
            .ok_or(io::ErrorKind::Unsupported)?;
        let [model, profile, macros, _, _, _, sectors, high, low, ..] =
            self.call(feature, 0, &[])?;
        let size = u16::from_be_bytes([high, low]);
        let known = model == MEMORY_MODEL
            && PROFILE_FORMATS.contains(&profile)
            && macros == MACRO_FORMAT
            && SECTOR_SIZES.contains(&size)
            && self.feature(ADJUSTABLE_DPI).is_some();
        match known {
            true => Ok(Memory {
                feature,
                sectors: u16::from(sectors),
                size: usize::from(size),
            }),
            false => Err(refused("the mouse's memory has a format that is not known")),
        }
    }

    pub fn saves(&mut self) -> bool {
        self.memory()
            .and_then(|memory| self.profiles(&memory))
            .is_ok_and(|profiles| !profiles.is_empty())
    }

    pub fn follow_profile(&mut self) -> io::Result<()> {
        let feature = self
            .feature(ONBOARD_PROFILES)
            .ok_or(io::ErrorKind::Unsupported)?;
        if self.call(feature, 2, &[])?[0] != OWN_MODE {
            self.call(feature, 1, &[OWN_MODE])?;
        }
        Ok(())
    }

    fn read_sector(&mut self, memory: &Memory, sector: u16) -> io::Result<Vec<u8>> {
        let [high, low] = sector.to_be_bytes();
        let mut data = Vec::with_capacity(memory.size);
        while data.len() < memory.size {
            let at = data.len().min(memory.size - CHUNK);
            let [at_high, at_low] = (at as u16).to_be_bytes();
            let chunk = self.call(memory.feature, 5, &[high, low, at_high, at_low])?;
            data.extend_from_slice(&chunk[data.len() - at..]);
        }
        match data[memory.size - CHECKSUM..] == checksum(&data) {
            true => Ok(data),
            false => Err(refused("the mouse's memory does not match its checksum")),
        }
    }

    fn write_sector(&mut self, memory: &Memory, sector: u16, data: &[u8]) -> io::Result<()> {
        let [high, low] = sector.to_be_bytes();
        let [size_high, size_low] = (memory.size as u16).to_be_bytes();
        self.call(memory.feature, 6, &[high, low, 0, 0, size_high, size_low])?;
        for part in data.chunks(CHUNK) {
            let mut chunk = [0xff; CHUNK];
            chunk[..part.len()].copy_from_slice(part);
            self.call(memory.feature, 7, &chunk)?;
        }
        self.call(memory.feature, 8, &[])?;
        match self.read_sector(memory, sector)? == data {
            true => Ok(()),
            false => Err(refused("the mouse kept something other than what was sent")),
        }
    }

    fn profiles(&mut self, memory: &Memory) -> io::Result<Vec<(u8, u16)>> {
        let directory = self.read_sector(memory, DIRECTORY)?;
        Ok(listed(&directory, memory.sectors))
    }

    fn active(&mut self, memory: &Memory) -> io::Result<(u8, u16)> {
        let profiles = self.profiles(memory)?;
        let of = |number: u8| {
            profiles
                .iter()
                .copied()
                .find(|(own, _)| *own == number)
                .ok_or_else(|| refused("the profile in use cannot be written"))
        };
        if let [only] = profiles[..] {
            return Ok(only);
        }
        let [rom, told, ..] = self.call(memory.feature, 4, &[])?;
        if rom != 0 {
            return Err(refused("the profile in use cannot be written"));
        }
        if told == 0 {
            return of(1);
        }
        self.call(memory.feature, 3, &[0, told])?;
        match self.call(memory.feature, 4, &[])?[1] {
            again if again == told => of(told),
            again if again + 1 == told => of(told + 1),
            _ => Err(refused("the mouse does not say which profile is in use")),
        }
    }

    pub fn save(&mut self, mouse: &FoundMouse, wanted: &Wanted) -> io::Result<()> {
        self.wait = WRITE_WAIT;
        let memory = self.memory()?;
        self.follow_profile()?;
        let (number, sector) = self.active(&memory)?;
        let old = self.read_sector(&memory, sector)?;
        let interval = match wanted.report_rate {
            Some(rate) => Some(
                self.report_milliseconds(rate)
                    .ok_or(io::ErrorKind::Unsupported)?,
            ),
            None => None,
        };
        let new = changed(&old, wanted, &self.speeds()?, interval);
        if new != old {
            keep_old(mouse, sector, &old)?;
            self.write_sector(&memory, sector, &new)?;
        }
        self.call(memory.feature, 3, &[0, number])?;
        if !wanted.levels.is_empty() {
            self.call(memory.feature, 12, &[new[DEFAULT_LEVEL]])?;
        }
        Ok(())
    }

    pub fn put_back(&mut self, sector: u16, old: &[u8]) -> io::Result<()> {
        self.wait = WRITE_WAIT;
        let memory = self.memory()?;
        self.follow_profile()?;
        let fits = old.len() == memory.size
            && old[memory.size - CHECKSUM..] == checksum(old)
            && self
                .profiles(&memory)?
                .iter()
                .any(|(_, own)| *own == sector);
        match fits {
            true => self.write_sector(&memory, sector, old),
            false => Err(refused("the kept profile is not of this mouse")),
        }
    }
}

fn refused(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, why)
}

fn checksum(sector: &[u8]) -> [u8; CHECKSUM] {
    let mut sum = 0xffffu16;
    for byte in &sector[..sector.len() - CHECKSUM] {
        sum ^= u16::from(*byte) << 8;
        for _ in 0..8 {
            sum = match sum & 0x8000 {
                0 => sum << 1,
                _ => sum << 1 ^ 0x1021,
            };
        }
    }
    sum.to_be_bytes()
}

fn listed(directory: &[u8], sectors: u16) -> Vec<(u8, u16)> {
    directory[..directory.len() - CHECKSUM]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|[high, low, enabled, _]| (u16::from_be_bytes([*high, *low]), *enabled))
        .take_while(|(sector, _)| *sector != u16::MAX)
        .zip(1u8..)
        .filter(|((sector, enabled), _)| *enabled == ENABLED && (1..sectors).contains(sector))
        .map(|((sector, _), number)| (number, sector))
        .collect()
}

fn changed(old: &[u8], wanted: &Wanted, speeds: &[u32], interval: Option<u8>) -> Vec<u8> {
    let mut new = old.to_vec();
    if let Some(interval) = interval {
        new[REPORT_INTERVAL] = interval;
    }
    let count = wanted.levels.len().min(LEVELS);
    if count > 0 {
        for slot in 0..LEVELS {
            let speed = wanted
                .levels
                .get(slot)
                .map_or(0, |level| nearest(speeds, *level) as u16);
            new[FIRST_LEVEL + 2 * slot..][..2].copy_from_slice(&speed.to_le_bytes());
        }
        let last = count as u8 - 1;
        new[DEFAULT_LEVEL] = last.min(wanted.level as u8);
        if usize::from(new[SHIFT_LEVEL]) < LEVELS {
            new[SHIFT_LEVEL] = new[SHIFT_LEVEL].min(last);
        }
    }
    let sum = checksum(&new);
    let end = new.len() - CHECKSUM;
    new[end..].copy_from_slice(&sum);
    new
}

fn file(mouse: &FoundMouse, kind: &str) -> PathBuf {
    crate::state_home().join(format!(
        "malaysia/mouse/{:04x}-{:04x}.{kind}",
        mouse.vendor, mouse.product
    ))
}

fn write(path: PathBuf, content: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let partial = path.with_extension("partial");
    let mut file = std::fs::File::create(&partial)?;
    file.write_all(content)?;
    file.sync_all()?;
    std::fs::rename(partial, path)
}

fn keep_old(mouse: &FoundMouse, sector: u16, old: &[u8]) -> io::Result<()> {
    let path = file(mouse, "profile");
    match path.exists() {
        true => Ok(()),
        false => write(path, &[&sector.to_be_bytes(), old].concat()),
    }
}

fn last(mouse: &FoundMouse) -> Option<Attempt> {
    toml::from_str(&std::fs::read_to_string(file(mouse, "toml")).ok()?).ok()
}

fn note(mouse: &FoundMouse, wanted: &Wanted, outcome: Outcome) -> io::Result<()> {
    let attempt = Attempt {
        outcome,
        wanted: wanted.clone(),
    };
    let text = toml::to_string(&attempt).map_err(io::Error::other)?;
    write(file(mouse, "toml"), text.as_bytes())
}

pub fn attempt(mouse: &FoundMouse, wanted: &Wanted, save: impl FnOnce() -> io::Result<()>) -> bool {
    let outcome = note(mouse, wanted, Outcome::Writing).and_then(|()| save());
    let kept = match outcome {
        Ok(()) => Outcome::Done,
        Err(_) => Outcome::Failed,
    };
    let _ = note(mouse, wanted, kept);
    crate::hidpp::tried("a save in its memory", outcome);
    kept == Outcome::Done
}

pub fn tried(mouse: &FoundMouse, wanted: &Wanted) -> bool {
    last(mouse).is_some_and(|attempt| attempt.wanted == *wanted)
}

pub fn failed(mouse: &FoundMouse) -> bool {
    last(mouse).is_some_and(|attempt| attempt.outcome != Outcome::Done)
}

pub fn forget(mouse: &FoundMouse) {
    let _ = std::fs::remove_file(file(mouse, "toml"));
}

pub fn saved_on_mouse(mouse: &FoundMouse) -> Saved {
    Saved {
        failed: last(mouse).is_some_and(|attempt| attempt.outcome == Outcome::Failed),
        can_put_back: file(mouse, "profile").exists(),
    }
}

pub fn put_back_mouse(mouse: &FoundMouse) -> io::Result<()> {
    let path = file(mouse, "profile");
    let kept = std::fs::read(&path)?;
    let (sector, old) = kept.split_first_chunk().ok_or(io::ErrorKind::InvalidData)?;
    let mut device = reach_mouse(mouse)
        .device
        .ok_or(io::ErrorKind::NotConnected)?;
    device.put_back(u16::from_be_bytes(*sector), old)?;
    drop(device);
    std::fs::remove_file(path)?;
    crate::unset_mouse(&["models", &mouse.model_key(), "save-on-mouse"])?;
    crate::apply_to_mice(true);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checksum_is_the_one_logitech_mice_store() {
        assert_eq!(checksum(b"123456789\0\0"), [0x29, 0xb1]);
    }

    #[test]
    fn only_enabled_profiles_the_person_may_write_are_listed_by_their_number() {
        let mut directory = vec![0xff; 256];
        directory[..20]
            .copy_from_slice(&[0, 1, 0, 0, 0, 2, 1, 0, 1, 1, 1, 0, 0, 3, 1, 0, 0, 40, 1, 0]);
        assert_eq!(listed(&directory, 16), [(2, 2), (4, 3)]);
        assert_eq!(listed(&[0xff; 255], 16), []);
    }

    #[test]
    fn a_save_changes_the_levels_the_one_in_use_and_the_rate_and_no_other_byte() {
        let mut old: Vec<u8> = (0..=255).collect();
        old[SHIFT_LEVEL] = 4;
        let wanted = Wanted {
            levels: vec![400, 1234],
            level: 1,
            ..Wanted::default()
        };
        let new = changed(&old, &wanted, &[400, 1200, 1250], Some(2));
        assert_eq!(new[..13], [2, 1, 1, 0x90, 1, 0xe2, 4, 0, 0, 0, 0, 0, 0]);
        assert_eq!(new[13..254], old[13..254]);
        assert_eq!(new[254..], checksum(&new));
        let rate = Wanted {
            report_rate: Some(500),
            ..Wanted::default()
        };
        assert_eq!(changed(&old, &rate, &[], Some(2))[1..254], old[1..254]);
    }
}
