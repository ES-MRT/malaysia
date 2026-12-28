use std::path::Path;

use super::fan_mode::{self, FanMode};
use super::sensors::{hwmon, number};
use super::{Brand, Card, Kind, entries, name_of, text};

const MILLI: f32 = 1e3;
const POWER_BITS: u64 = 0xff;
const HEAT_BITS: u64 = 0xffff << 32;
const NOT_TOLD: u64 = u64::MAX;
const POWER_REASONS: [&str; 6] = ["pl1", "pl2", "psys_pl1", "psys_pl2", "psys_crit", "pwrbrk"];
const HEAT_REASONS: [&str; 3] = ["prochot", "ratl", "vr_thermalert"];
const AMD_BRIDGES: u64 = 0x1022;
const GENERATIONS: [(&str, &str); 6] = [
    ("2.5", "1.0"),
    ("5.0", "2.0"),
    ("8.0", "3.0"),
    ("16.0", "4.0"),
    ("32.0", "5.0"),
    ("64.0", "6.0"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Details {
    pub hot_spot: Option<f32>,
    pub memory_heat: Option<f32>,
    pub video: Option<f32>,
    pub link: Option<Link>,
    pub brake: Option<Brake>,
    pub fan_mode: Option<FanMode>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Link {
    pub generation: &'static str,
    pub lanes: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Brake {
    Nothing,
    Power,
    Heat,
    Other,
}

impl Brake {
    pub(super) fn among(heat: bool, power: bool, other: bool) -> Brake {
        match (heat, power, other) {
            (true, _, _) => Brake::Heat,
            (_, true, _) => Brake::Power,
            (_, _, true) => Brake::Other,
            _ => Brake::Nothing,
        }
    }
}

pub fn read(card: &Card) -> Details {
    let labelled = |label: &str| labelled_heat(&hwmon(&card.device)?, label);
    Details {
        hot_spot: labelled("junction"),
        memory_heat: labelled("mem").or_else(|| labelled("vram")),
        video: None,
        link: matches!(card.kind, Kind::Discrete | Kind::External)
            .then(|| link(card))
            .flatten(),
        brake: match card.brand {
            Brand::Amd => std::fs::read(card.device.join("gpu_metrics"))
                .ok()
                .and_then(|metrics| amd_brake(&metrics)),
            Brand::Intel => intel_brake(card),
            Brand::Nvidia | Brand::Other => None,
        },
        fan_mode: fan_mode::read(),
    }
}

fn labelled_heat(hwmon: &Path, label: &str) -> Option<f32> {
    let sensor = entries(hwmon).into_iter().find_map(|file| {
        let sensor = name_of(&file).strip_suffix("_label")?.to_owned();
        let is_wanted = sensor.starts_with("temp") && text(&file).as_deref() == Some(label);
        is_wanted.then_some(sensor)
    })?;
    let heat = number(&hwmon.join(format!("{sensor}_input")))?;
    Some(heat as f32 / MILLI)
}

fn amd_brake(metrics: &[u8]) -> Option<Brake> {
    let offset = match metrics.get(2..4)? {
        [1, 3] => 112,
        [2, 2..=4] => 120,
        _ => return None,
    };
    let bits = u64::from_le_bytes(metrics.get(offset..offset + 8)?.try_into().ok()?);
    (bits != NOT_TOLD).then(|| {
        let others = !(POWER_BITS | HEAT_BITS);
        Brake::among(
            bits & HEAT_BITS != 0,
            bits & POWER_BITS != 0,
            bits & others != 0,
        )
    })
}

fn intel_brake(card: &Card) -> Option<Brake> {
    let xe = card.device.join("tile0/gt0/freq0/throttle");
    let reasons = match text(&xe.join("reasons")) {
        Some(reasons) => reasons.split_whitespace().map(str::to_owned).collect(),
        None => {
            let i915 = card.nodes.iter().map(|node| {
                let node = card.device.join("drm").join(node);
                active_reasons(&node.join("gt/gt0"))
            });
            [active_reasons(&xe)]
                .into_iter()
                .chain(i915)
                .flatten()
                .next()?
        }
    };
    let has = |known: &[&str]| reasons.iter().any(|reason| known.contains(&&**reason));
    let is_hot = reasons.iter().any(|reason| reason.contains("thermal"));
    Some(Brake::among(
        is_hot || has(&HEAT_REASONS),
        has(&POWER_REASONS),
        reasons.iter().any(|reason| reason != "none"),
    ))
}

fn active_reasons(folder: &Path) -> Option<Vec<String>> {
    let told: Vec<(String, bool)> = entries(folder)
        .iter()
        .filter_map(|file| {
            let name = name_of(file);
            let reason = name.strip_prefix("throttle_").unwrap_or(&name);
            let reason = reason.strip_prefix("reason_")?.to_owned();
            Some((reason, number(file)? == 1))
        })
        .filter(|(reason, _)| reason != "status")
        .collect();
    let active = told.iter().filter(|(_, is_active)| *is_active);
    (!told.is_empty()).then(|| active.map(|(reason, _)| reason.clone()).collect())
}

fn link(card: &Card) -> Option<Link> {
    let vendor = |device: &Path| {
        let vendor = text(&device.join("vendor"))?;
        u64::from_str_radix(vendor.trim_start_matches("0x"), 16).ok()
    };
    let own = vendor(&card.device);
    let inner_port = card.device.parent()?;
    let outer_port = inner_port.parent()?;
    let is_outer_port = |vendor: Option<u64>| {
        vendor == own || card.brand == Brand::Amd && vendor == Some(AMD_BRIDGES)
    };
    let has_own_ports =
        own.is_some() && vendor(inner_port) == own && is_outer_port(vendor(outer_port));
    let end = if has_own_ports {
        outer_port
    } else {
        &card.device
    };
    let speed = text(&end.join("current_link_speed"))?;
    let speed = speed.split_whitespace().next()?;
    let (_, generation) = GENERATIONS.iter().find(|(told, _)| *told == speed)?;
    let lanes = number(&end.join("current_link_width"))?;
    Some(Link {
        generation,
        lanes: u32::try_from(lanes).ok().filter(|lanes| *lanes > 0)?,
    })
}

#[cfg(test)]
mod tests {
    use super::super::detect;
    use super::super::fixtures::Tree;
    use super::*;

    fn metrics(version: [u8; 2], offset: usize, bits: u64) -> Vec<u8> {
        let mut metrics = vec![0; offset + 8];
        metrics[2..4].copy_from_slice(&version);
        metrics[offset..].copy_from_slice(&bits.to_le_bytes());
        metrics
    }

    #[test]
    fn heat_is_told_before_power_and_an_unknown_table_tells_nothing() {
        let told = |bits| amd_brake(&metrics([1, 3], 112, bits));
        assert_eq!(told(0), Some(Brake::Nothing));
        assert_eq!(told(1), Some(Brake::Power));
        assert_eq!(told(1 | 1 << 36), Some(Brake::Heat));
        assert_eq!(told(1 << 16), Some(Brake::Other));
        assert_eq!(told(u64::MAX), None);
        assert_eq!(amd_brake(&metrics([2, 3], 120, 2)), Some(Brake::Power));
        assert_eq!(amd_brake(&metrics([3, 0], 120, 2)), None);
        assert_eq!(amd_brake(&metrics([1, 3], 40, 2)), None);
        assert_eq!(amd_brake(&[]), None);
    }

    #[test]
    fn both_intel_drivers_tell_what_holds_the_card_back() {
        let tree = Tree::new();
        let gt = "drm/card0/gt/gt0/throttle_reason";
        let (status, power, heat) = (
            format!("{gt}_status"),
            format!("{gt}_pl1"),
            format!("{gt}_thermal"),
        );
        let i915 = [
            ("vendor", "0x8086"),
            (&*status, "1\n"),
            (&*power, "1\n"),
            (&*heat, "0\n"),
        ];
        tree.card(0, "pci0000:00/0000:00:02.0", Some("i915"), &i915);
        let xe = [
            ("vendor", "0x8086"),
            ("tile0/gt0/freq0/throttle/reasons", "none\n"),
        ];
        tree.card(1, "pci0000:00/0000:03:00.0", Some("xe"), &xe);
        tree.card(
            2,
            "pci0000:00/0000:04:00.0",
            Some("xe"),
            &[("vendor", "0x8086")],
        );
        let cards = detect(&tree.0);
        let told: Vec<_> = cards.iter().map(|card| read(card).brake).collect();
        assert_eq!(told, [Some(Brake::Power), Some(Brake::Nothing), None]);
        tree.write(
            "sys/devices/pci0000:00/0000:03:00.0/tile0/gt0/freq0/throttle/reasons",
            "pl2 soc_thermal\n",
        );
        assert_eq!(read(&cards[1]).brake, Some(Brake::Heat));
    }

    #[test]
    fn the_connection_is_the_one_of_the_slot_and_not_the_one_inside_the_card() {
        let tree = Tree::new();
        let port = "sys/devices/pci0000:00/0000:00:01.0/0000:01:00.0";
        let files = [
            ("vendor", "0x1002"),
            ("current_link_speed", "2.5 GT/s PCIe\n"),
            ("current_link_width", "1\n"),
            ("hwmon/hwmon3/temp1_label", "edge\n"),
            ("hwmon/hwmon3/temp2_label", "junction\n"),
            ("hwmon/hwmon3/temp2_input", "61000\n"),
        ];
        tree.card(
            0,
            "pci0000:00/0000:00:01.0/0000:01:00.0/0000:02:00.0/0000:03:00.0",
            Some("amdgpu"),
            &files,
        );
        let card = detect(&tree.0).remove(0);
        let inside = Link {
            generation: "1.0",
            lanes: 1,
        };
        assert_eq!(read(&card).link, Some(inside));
        tree.write(format!("{port}/0000:02:00.0/vendor"), "0x1002\n");
        tree.write(format!("{port}/vendor"), "0x1002\n");
        tree.write(format!("{port}/current_link_speed"), "16.0 GT/s PCIe\n");
        tree.write(format!("{port}/current_link_width"), "16\n");
        let details = read(&card);
        let slot = Link {
            generation: "4.0",
            lanes: 16,
        };
        assert_eq!(details.link, Some(slot));
        assert_eq!((details.hot_spot, details.memory_heat), (Some(61.0), None));
    }
}
