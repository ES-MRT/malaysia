use std::path::{Path, PathBuf};

use super::power_limit::PowerLimit;
use super::{Brand, Card, Kind, entries, text};

const MILLI: f32 = 1e3;
const MICRO: f32 = 1e6;
const HERTZ: u64 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fan {
    Turns { now: u32, most: Option<u32> },
    Percent(u32),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figures {
    pub usage: Option<f32>,
    pub temperature: Option<f32>,
    pub power: Option<f32>,
    pub most_power: Option<f32>,
    pub fan: Option<Fan>,
    pub memory: Option<u64>,
    pub most_memory: Option<u64>,
    pub frequency: Option<u32>,
    pub most_frequency: Option<u32>,
    pub limit: Option<PowerLimit>,
}

pub fn read(card: &Card) -> Figures {
    let device = &card.device;
    let hwmon = hwmon(device);
    let sensor = |files: &[&str]| {
        let hwmon = hwmon.as_ref()?;
        files.iter().find_map(|file| number(&hwmon.join(file)))
    };
    let turns = |file: &str| sensor(&[file]).and_then(|turns| u32::try_from(turns).ok());
    let limit = (card.brand == Brand::Amd)
        .then(|| hwmon.as_deref().and_then(PowerLimit::of_amd))
        .flatten();
    let (frequency, most_frequency) = frequency(card, sensor(&["freq1_input"]));
    let (memory, most_memory) = memory(card);
    Figures {
        usage: number(&device.join("gpu_busy_percent")).map(|usage| usage as f32),
        temperature: sensor(&["temp1_input", "temp2_input"]).map(|heat| heat as f32 / MILLI),
        power: sensor(&["power1_average", "power1_input"]).map(|power| power as f32 / MICRO),
        most_power: sensor(&["power1_cap", "power1_max"])
            .filter(|most| *most > 0)
            .map(|most| most as f32 / MICRO),
        fan: turns("fan1_input").map(|now| Fan::Turns {
            now,
            most: turns("fan1_max").filter(|most| *most > 0),
        }),
        memory,
        most_memory,
        frequency,
        most_frequency,
        limit,
    }
}

pub fn energy(card: &Card) -> Option<u64> {
    let hwmon = hwmon(&card.device)?;
    ["energy1_input", "energy2_input"]
        .iter()
        .find_map(|file| number(&hwmon.join(file)))
}

pub fn hwmon(device: &Path) -> Option<PathBuf> {
    entries(&device.join("hwmon")).into_iter().next()
}

fn memory(card: &Card) -> (Option<u64>, Option<u64>) {
    let size = |file: &str| number(&card.device.join(file));
    let own = size("mem_info_vram_used");
    match card.kind {
        Kind::Integrated => (
            own.map(|own| own + size("mem_info_gtt_used").unwrap_or(0)),
            None,
        ),
        _ => (own, size("mem_info_vram_total")),
    }
}

fn frequency(card: &Card, hertz: Option<u64>) -> (Option<u32>, Option<u32>) {
    let megahertz = |files: &[PathBuf]| {
        files
            .iter()
            .find_map(|file| number(file))
            .and_then(|frequency| u32::try_from(frequency).ok())
    };
    let i915 = |file: &str| {
        card.nodes
            .iter()
            .map(|node| card.device.join("drm").join(node).join(file))
            .collect::<Vec<_>>()
    };
    let xe = |file: &str| [card.device.join("tile0/gt0/freq0").join(file)];
    let now = hertz
        .and_then(|hertz| u32::try_from(hertz / HERTZ).ok())
        .or_else(|| megahertz(&i915("gt_act_freq_mhz")))
        .or_else(|| megahertz(&xe("act_freq")));
    let most = megahertz(&i915("gt_RP0_freq_mhz"))
        .or_else(|| megahertz(&xe("rp0_freq")))
        .or_else(|| fastest_state(&text(&card.device.join("pp_dpm_sclk"))?));
    (now, most)
}

fn fastest_state(states: &str) -> Option<u32> {
    states
        .lines()
        .filter_map(|line| {
            let (_, state) = line.split_once(':')?;
            let state = state.trim().trim_end_matches('*').trim().to_lowercase();
            state.strip_suffix("mhz")?.trim().parse().ok()
        })
        .max()
}

pub fn number(path: &Path) -> Option<u64> {
    text(path)?.parse().ok()
}

pub fn crash_dump(card: &Card) -> Option<PathBuf> {
    let i915 = card
        .nodes
        .iter()
        .map(|node| card.device.join("drm").join(node).join("error"))
        .find(|error| card.driver == "i915" && error.exists());
    let kept = card.device.join("devcoredump/data");
    kept.exists().then_some(kept).or(i915)
}

#[cfg(test)]
mod tests {
    use super::super::detect;
    use super::super::fixtures::Tree;
    use super::*;

    #[test]
    fn amd_publishes_every_figure_in_its_own_units() {
        let tree = Tree::new();
        let files = [
            ("vendor", "0x1002"),
            ("gpu_busy_percent", "23\n"),
            ("mem_busy_percent", "4\n"),
            ("mem_info_vram_used", "3100000000\n"),
            ("mem_info_vram_total", "8589934592\n"),
            (
                "pp_dpm_sclk",
                "0: 500Mhz\n1: 1230Mhz *\n2: 2755Mhz\nnot a state\n",
            ),
            ("hwmon/hwmon3/temp1_input", "50000\n"),
            ("hwmon/hwmon3/power1_average", "57000000\n"),
            ("hwmon/hwmon3/power1_cap", "165000000\n"),
            ("hwmon/hwmon3/power1_cap_min", "100000000\n"),
            ("hwmon/hwmon3/power1_cap_max", "190000000\n"),
            ("hwmon/hwmon3/power1_cap_default", "165000000\n"),
            ("hwmon/hwmon3/fan1_input", "1107\n"),
            ("hwmon/hwmon3/fan1_max", "3300\n"),
            ("hwmon/hwmon3/freq1_input", "1230000000\n"),
        ];
        tree.card(0, "pci0000:00/0000:03:00.0", Some("amdgpu"), &files);
        assert_eq!(
            read(&detect(&tree.0)[0]),
            Figures {
                usage: Some(23.0),
                temperature: Some(50.0),
                power: Some(57.0),
                most_power: Some(165.0),
                fan: Some(Fan::Turns {
                    now: 1107,
                    most: Some(3300)
                }),
                memory: Some(3_100_000_000),
                most_memory: Some(8_589_934_592),
                frequency: Some(1230),
                most_frequency: Some(2755),
                limit: Some(PowerLimit {
                    now: 165.0,
                    least: 100.0,
                    most: 190.0,
                    usual: 165.0,
                }),
            }
        );
    }

    #[test]
    fn intel_gives_its_frequency_with_either_driver_and_nothing_it_does_not_have() {
        let tree = Tree::new();
        tree.card(
            0,
            "pci0000:00/0000:00:02.0",
            Some("i915"),
            &[
                ("vendor", "0x8086"),
                ("drm/card0/gt_act_freq_mhz", "650\n"),
                ("drm/card0/gt_RP0_freq_mhz", "1550\n"),
            ],
        );
        tree.card(
            1,
            "pci0000:00/0000:03:00.0",
            Some("xe"),
            &[
                ("vendor", "0x8086"),
                ("tile0/gt0/freq0/act_freq", "400\n"),
                ("tile0/gt0/freq0/rp0_freq", "2850\n"),
                ("hwmon/hwmon1/temp2_input", "41000\n"),
                ("hwmon/hwmon1/power1_max", "0\n"),
                ("hwmon/hwmon1/energy2_input", "9000000\n"),
            ],
        );
        let cards = detect(&tree.0);
        assert_eq!(
            read(&cards[0]),
            Figures {
                frequency: Some(650),
                most_frequency: Some(1550),
                ..Figures::default()
            }
        );
        assert_eq!(
            read(&cards[1]),
            Figures {
                temperature: Some(41.0),
                frequency: Some(400),
                most_frequency: Some(2850),
                ..Figures::default()
            }
        );
        assert_eq!(energy(&cards[1]), Some(9_000_000));
    }

    #[test]
    fn an_integrated_amd_card_adds_what_it_borrows_and_has_no_total() {
        let tree = Tree::new();
        let files = [
            ("vendor", "0x1002"),
            ("gpu_busy_percent", "5"),
            ("mem_info_vram_used", "400"),
            ("mem_info_vram_total", "512"),
            ("mem_info_gtt_used", "1000"),
        ];
        tree.card(0, "pci0000:00/0000:c4:00.0", Some("amdgpu"), &files);
        let figures = read(&detect(&tree.0)[0]);
        assert_eq!((figures.memory, figures.most_memory), (Some(1400), None));
    }

    #[test]
    fn an_unknown_card_or_one_with_unreadable_files_gives_no_figure() {
        let tree = Tree::new();
        let files = [
            ("vendor", "0x1af4"),
            ("gpu_busy_percent", "N/A"),
            ("hwmon/hwmon0/temp1_input", ""),
        ];
        tree.card(0, "pci0000:00/0000:00:01.0", Some("virtio_gpu"), &files);
        assert_eq!(read(&detect(&tree.0)[0]), Figures::default());
    }
}
