use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use super::sensors::{hwmon, number};
use super::{Brand, Card, is_pci_address, name_of};
use crate::command::output;
use crate::command::{can_ask_an_administrator, installed};

pub const ARGUMENT: &str = "--power-limit";
const NVIDIA_TOOL: &str = "nvidia-smi";
const AMD_DRIVER: &str = "amdgpu";
const CAP: &str = "power1_cap";
const MICROWATTS: f32 = 1e6;
const OTHERS_WRITE: u32 = 0o022;
const QUIET: f32 = 0.7;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PowerLimit {
    pub now: f32,
    pub least: f32,
    pub most: f32,
    pub usual: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PowerMode {
    Quiet,
    Balanced,
    Most,
    Custom,
}

impl PowerMode {
    pub const ALL: [PowerMode; 4] = [
        PowerMode::Quiet,
        PowerMode::Balanced,
        PowerMode::Most,
        PowerMode::Custom,
    ];
}

impl PowerLimit {
    pub(super) fn of_amd(hwmon: &Path) -> Option<PowerLimit> {
        let watts = |file: &str| Some(number(&hwmon.join(file))? as f32 / MICROWATTS);
        PowerLimit {
            now: watts(CAP)?,
            least: watts("power1_cap_min")?,
            most: watts("power1_cap_max")?,
            usual: watts("power1_cap_default")?,
        }
        .with_a_range()
    }

    pub(super) fn with_a_range(self) -> Option<PowerLimit> {
        (self.least > 0.0 && self.least < self.most).then_some(self)
    }

    pub fn watts(&self, mode: PowerMode) -> Option<u32> {
        let whole = |watts: f32| watts.round().clamp(self.least.ceil(), self.most.floor()) as u32;
        let usual = whole(self.usual);
        match mode {
            PowerMode::Quiet => Some(whole(self.usual * QUIET)).filter(|quiet| *quiet < usual),
            PowerMode::Balanced => Some(usual),
            PowerMode::Most => Some(whole(self.most)).filter(|most| *most > usual),
            PowerMode::Custom => None,
        }
    }

    pub fn mode_of(&self, watts: u32) -> PowerMode {
        let own = |mode: &PowerMode| self.watts(*mode) == Some(watts);
        let mode = PowerMode::ALL.into_iter().find(own);
        mode.unwrap_or(PowerMode::Custom)
    }
}

pub fn can_set(card: &Card) -> bool {
    can_ask_an_administrator()
        && match card.brand {
            Brand::Amd => own_program().is_ok(),
            Brand::Nvidia => installed(NVIDIA_TOOL).is_some(),
            Brand::Intel | Brand::Other => false,
        }
}

pub fn set(card: &Card, watts: u32) -> io::Result<()> {
    if !card.is_pci() {
        return Err(io::ErrorKind::Unsupported.into());
    }
    match card.brand {
        Brand::Amd => {
            let watts = watts.to_string();
            output("pkexec", &[&own_program()?, ARGUMENT, &card.id, &watts]).map(drop)
        }
        Brand::Nvidia => {
            let tool = installed(NVIDIA_TOOL).ok_or(io::ErrorKind::NotFound)?;
            let id = format!("--id={}", card.id);
            let limit = format!("--power-limit={watts}");
            output("pkexec", &[&tool.to_string_lossy(), &id, &limit]).map(drop)
        }
        Brand::Intel | Brand::Other => Err(io::ErrorKind::Unsupported.into()),
    }
}

fn own_program() -> io::Result<String> {
    let program = std::env::current_exe()?;
    let file = std::fs::metadata(&program)?;
    match file.uid() == 0 && file.mode() & OTHERS_WRITE == 0 {
        true => Ok(program.to_string_lossy().into_owned()),
        false => Err(io::ErrorKind::PermissionDenied.into()),
    }
}

pub fn apply(arguments: &[String]) -> i32 {
    let applied = match arguments {
        [id, watts] => write_checked(Path::new("/"), id, watts),
        _ => Err(io::ErrorKind::InvalidInput.into()),
    };
    match applied {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("the power limit was not changed: {error}");
            1
        }
    }
}

fn write_checked(root: &Path, id: &str, watts: &str) -> io::Result<()> {
    let refused = |reason: &str| io::Error::new(io::ErrorKind::InvalidInput, reason.to_owned());
    if !is_pci_address(id) {
        return Err(refused("not a PCI card"));
    }
    let device = root.join("sys/bus/pci/devices").join(id).canonicalize()?;
    if name_of(&device.join("driver").canonicalize()?) != AMD_DRIVER {
        return Err(refused("the card has another driver"));
    }
    let hwmon = hwmon(&device).ok_or(io::ErrorKind::NotFound)?;
    let limit = PowerLimit::of_amd(&hwmon).ok_or_else(|| refused("the card has no limit"))?;
    let watts: u32 = watts.parse().map_err(|_| refused("not a number"))?;
    if !(limit.least..=limit.most).contains(&(watts as f32)) {
        return Err(refused("out of the card's range"));
    }
    let microwatts = u64::from(watts) * MICROWATTS as u64;
    std::fs::write(hwmon.join(CAP), microwatts.to_string())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::super::fixtures::Tree;
    use super::*;

    fn with_card(driver: &str) -> Tree {
        let tree = Tree::new();
        let files = [
            ("hwmon/hwmon0/power1_cap", "165000000"),
            ("hwmon/hwmon0/power1_cap_min", "100000000"),
            ("hwmon/hwmon0/power1_cap_max", "190000000"),
            ("hwmon/hwmon0/power1_cap_default", "165000000"),
        ];
        tree.card(0, "pci0000:00/0000:03:00.0", Some(driver), &files);
        std::fs::create_dir_all(tree.0.join("sys/bus/pci/devices")).unwrap();
        symlink(
            tree.0.join("sys/devices/pci0000:00/0000:03:00.0"),
            tree.0.join("sys/bus/pci/devices/0000:03:00.0"),
        )
        .unwrap();
        tree
    }

    fn cap(tree: &Tree) -> Option<u64> {
        let device = tree.0.join("sys/devices/pci0000:00/0000:03:00.0");
        number(&device.join("hwmon/hwmon0/power1_cap"))
    }

    #[test]
    fn the_administrators_side_writes_only_a_limit_inside_the_cards_own_range() {
        let tree = with_card("amdgpu");
        for refused in ["99", "191", "0", "-120", "120.5", "", "999999999999"] {
            assert!(write_checked(&tree.0, "0000:03:00.0", refused).is_err());
            assert_eq!(cap(&tree), Some(165_000_000), "{refused}");
        }
        write_checked(&tree.0, "0000:03:00.0", "120").unwrap();
        assert_eq!(cap(&tree), Some(120_000_000));
    }

    #[test]
    fn the_administrators_side_takes_no_path_and_no_other_driver() {
        let tree = with_card("i915");
        for id in ["0000:03:00.0", "0000:04:00.0", "../0000:03:00.0", "/etc"] {
            assert!(write_checked(&tree.0, id, "120").is_err(), "{id}");
        }
        assert_eq!(cap(&tree), Some(165_000_000));
    }

    #[test]
    fn a_mode_is_offered_only_when_it_differs_from_the_cards_own_and_stays_in_its_range() {
        let limit = |least, most| PowerLimit {
            now: 355.0,
            least,
            most,
            usual: 355.0,
        };
        let offered = |limit: PowerLimit| PowerMode::ALL.map(|mode| limit.watts(mode));
        assert_eq!(
            offered(limit(200.0, 408.0)),
            [Some(249), Some(355), Some(408), None]
        );
        assert_eq!(
            offered(limit(319.5, 355.0)),
            [Some(320), Some(355), None, None]
        );
        assert_eq!(limit(355.0, 408.0).watts(PowerMode::Quiet), None);
        let card = limit(200.0, 408.0);
        assert_eq!(card.mode_of(249), PowerMode::Quiet);
        assert_eq!(card.mode_of(300), PowerMode::Custom);
    }

    #[test]
    fn a_card_that_tells_no_smallest_limit_offers_none() {
        let limit = |least| PowerLimit {
            now: 165.0,
            least,
            most: 190.0,
            usual: 165.0,
        };
        assert_eq!(limit(0.0).with_a_range(), None);
        assert_eq!(limit(190.0).with_a_range(), None);
        assert!(limit(100.0).with_a_range().is_some());
    }
}
