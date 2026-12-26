use std::path::{Path, PathBuf};

use crate::hostname::{HOSTNAMED, PATH};

const DMI: &str = "/sys/class/dmi/id";
const DEVICE_TREE_MODEL: &str = "/proc/device-tree/model";
const OS_RELEASE: [&str; 2] = ["/etc/os-release", "/usr/lib/os-release"];
const DISK_LABELS: &str = "/dev/disk/by-label";
const DEVICE_TREE_SERIAL: &str = "/proc/device-tree/serial-number";
const THINKPAD: &[u8] = include_bytes!("thinkpad.svg");
const GENERIC: &[u8] = include_bytes!("generic.svg");
const CHASSIS_ALL_IN_ONE: &str = "13";
const TOWER: &[u8] = include_bytes!("tower.svg");
const ALL_IN_ONE: &[u8] = include_bytes!("all-in-one.svg");
const MINI_PC: &[u8] = include_bytes!("mini-pc.svg");
const VIRTUAL_MACHINE: &[u8] = include_bytes!("virtual-machine.svg");
const HYPERVISORS: [&str; 11] = [
    "qemu",
    "kvm",
    "vmware",
    "virtualbox",
    "virtualization",
    "virtual machine",
    "dummy-virt",
    "parallels",
    "xen",
    "bochs",
    "bhyve",
];
const NIXOS: &str = "NixOS";
const KERNEL_RELEASE: &str = "/proc/sys/kernel/osrelease";
const KERNEL_COUNTERS: &str = "/proc/stat";
const PLACEHOLDERS: [&str; 8] = [
    "to be filled",
    "system product",
    "default string",
    "not specified",
    "not applicable",
    "serial number",
    "0123456789",
    "o.e.m.",
];
const ARM_IMPLEMENTERS: [(u32, &str); 8] = [
    (0x41, "Arm"),
    (0x42, "Broadcom"),
    (0x43, "Cavium"),
    (0x48, "HiSilicon"),
    (0x4e, "NVIDIA"),
    (0x51, "Qualcomm"),
    (0x61, "Apple"),
    (0xc0, "Ampere"),
];
const ARM_PARTS: [(u32, u32, &str); 30] = [
    (0x41, 0xd03, "Cortex-A53"),
    (0x41, 0xd04, "Cortex-A35"),
    (0x41, 0xd05, "Cortex-A55"),
    (0x41, 0xd07, "Cortex-A57"),
    (0x41, 0xd08, "Cortex-A72"),
    (0x41, 0xd09, "Cortex-A73"),
    (0x41, 0xd0a, "Cortex-A75"),
    (0x41, 0xd0b, "Cortex-A76"),
    (0x41, 0xd0c, "Neoverse N1"),
    (0x41, 0xd0d, "Cortex-A77"),
    (0x41, 0xd40, "Neoverse V1"),
    (0x41, 0xd41, "Cortex-A78"),
    (0x41, 0xd44, "Cortex-X1"),
    (0x41, 0xd46, "Cortex-A510"),
    (0x41, 0xd47, "Cortex-A710"),
    (0x41, 0xd48, "Cortex-X2"),
    (0x41, 0xd49, "Neoverse N2"),
    (0x41, 0xd4d, "Cortex-A715"),
    (0x41, 0xd4e, "Cortex-X3"),
    (0x41, 0xd80, "Cortex-A520"),
    (0x41, 0xd81, "Cortex-A720"),
    (0x41, 0xd82, "Cortex-X4"),
    (0x61, 0x022, "M1"),
    (0x61, 0x023, "M1"),
    (0x61, 0x024, "M1 Pro"),
    (0x61, 0x025, "M1 Pro"),
    (0x61, 0x028, "M1 Max"),
    (0x61, 0x029, "M1 Max"),
    (0x61, 0x032, "M2"),
    (0x61, 0x033, "M2"),
];

fn read(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn dmi(key: &str) -> String {
    read(Path::new(DMI).join(key)).trim().to_owned()
}

fn is_real(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    !value.is_empty() && !PLACEHOLDERS.iter().any(|filler| lower.contains(filler))
}

pub fn model() -> Option<String> {
    let board = format!("{} {}", dmi("sys_vendor"), dmi("board_name"));
    model_name(
        &dmi("sys_vendor"),
        [
            &dmi("product_name"),
            &dmi("product_version"),
            &dmi("product_family"),
            &board,
        ],
    )
    .or_else(|| {
        Some(
            read(DEVICE_TREE_MODEL)
                .trim_end_matches('\0')
                .trim()
                .to_owned(),
        )
    })
    .filter(|model| is_real(model))
}

pub fn all_in_one() -> bool {
    dmi("chassis_type") == CHASSIS_ALL_IN_ONE
}

pub fn drawing() -> &'static [u8] {
    drawing_of(
        dmi("chassis_type").parse().ok(),
        &format!("{} {}", dmi("sys_vendor"), model().unwrap_or_default()),
        config::has_battery(),
    )
}

fn drawing_of(chassis: Option<u32>, model: &str, has_battery: bool) -> &'static [u8] {
    let lower = model.to_ascii_lowercase();
    match chassis {
        _ if HYPERVISORS.iter().any(|name| lower.contains(name)) => VIRTUAL_MACHINE,
        _ if model.contains("ThinkPad") => THINKPAD,
        Some(8..=11 | 14 | 30..=32) => GENERIC,
        Some(13) => ALL_IN_ONE,
        Some(35 | 36) => MINI_PC,
        Some(3..=7 | 15..=17 | 23 | 24) => TOWER,
        _ if has_battery => GENERIC,
        _ => TOWER,
    }
}

pub fn runs_nixos() -> bool {
    system().is_some_and(|(name, _)| name == NIXOS)
}

pub fn kernel() -> Option<String> {
    Some(read(KERNEL_RELEASE).trim().to_owned()).filter(|release| !release.is_empty())
}

pub fn started_at() -> Option<i64> {
    read(KERNEL_COUNTERS)
        .lines()
        .find_map(|line| line.strip_prefix("btime "))?
        .trim()
        .parse()
        .ok()
}

fn model_name(vendor: &str, [product, version, family, board]: [&str; 4]) -> Option<String> {
    let has_board = board.trim() != vendor.trim();
    let candidates = match vendor.eq_ignore_ascii_case("lenovo") {
        true => [version, family, product],
        false => [product, family, if has_board { board } else { "" }],
    };
    candidates
        .into_iter()
        .map(str::trim)
        .find(|candidate| is_real(candidate))
        .map(str::to_owned)
}

pub fn processor() -> Option<String> {
    let cpuinfo = read("/proc/cpuinfo");
    x86_processor(&cpuinfo).or_else(|| arm_processor(&cpuinfo))
}

fn x86_processor(cpuinfo: &str) -> Option<String> {
    let (_, model) = cpuinfo
        .lines()
        .find(|line| line.starts_with("model name"))?
        .split_once(':')?;
    let model = [" with ", " @ "]
        .into_iter()
        .fold(model, |model, cut| model.split(cut).next().unwrap_or(model));
    let words: Vec<&str> = model
        .split_whitespace()
        .map(|word| word.trim_end_matches("(R)").trim_end_matches("(TM)"))
        .filter(|word| !matches!(*word, "CPU" | "Processor" | "Gen") && !word.ends_with("-Core"))
        .filter(|word| {
            !word
                .strip_suffix("th")
                .is_some_and(|number| number.parse::<u32>().is_ok())
        })
        .collect();
    Some(words.join(" "))
}

fn arm_processor(cpuinfo: &str) -> Option<String> {
    let field = |line: &str, key: &str| {
        let (name, value) = line.split_once(':')?;
        (name.trim() == key)
            .then(|| u32::from_str_radix(value.trim().trim_start_matches("0x"), 16).ok())?
    };
    let implementer = cpuinfo
        .lines()
        .find_map(|line| field(line, "CPU implementer"))?;
    let (_, vendor) = ARM_IMPLEMENTERS.iter().find(|(id, _)| *id == implementer)?;
    let mut cores: Vec<&str> = cpuinfo
        .lines()
        .filter_map(|line| field(line, "CPU part"))
        .filter_map(|part| {
            ARM_PARTS
                .iter()
                .find(|(maker, id, _)| *maker == implementer && *id == part)
                .map(|(.., name)| *name)
        })
        .collect();
    cores.dedup();
    match cores.is_empty() {
        true => Some((*vendor).to_owned()),
        false => Some(format!("{vendor} {}", cores.join(" + "))),
    }
}

pub fn memory_gigabytes() -> Option<u32> {
    let kib: f64 = read("/proc/meminfo")
        .lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let installed_gb = (kib / 1024.0 / 1024.0 / 2.0).ceil() * 2.0;
    Some(installed_gb as u32)
}

pub fn serial_number() -> Option<String> {
    [
        Some(dmi("product_serial")),
        hostnamed_serial(),
        Some(
            read(DEVICE_TREE_SERIAL)
                .trim_end_matches('\0')
                .trim()
                .to_owned(),
        ),
    ]
    .into_iter()
    .flatten()
    .find(|serial| is_real(serial))
}

fn hostnamed_serial() -> Option<String> {
    crate::bus::system()
        .and_then(|bus| {
            bus.call_method(
                Some(HOSTNAMED),
                PATH,
                Some(HOSTNAMED),
                "GetHardwareSerial",
                &(),
            )
        })
        .and_then(|reply| reply.body().deserialize::<String>())
        .ok()
}

pub fn startup_disk() -> Option<String> {
    let mounts = read("/proc/mounts");
    let root = mounts.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        let device = fields.next()?;
        (fields.next() == Some("/")).then(|| device.to_owned())
    })?;
    volume_label(Path::new(&root))
}

pub fn volume_label(device: &Path) -> Option<String> {
    let device = std::fs::canonicalize(device).ok()?;
    std::fs::read_dir(DISK_LABELS)
        .ok()?
        .flatten()
        .find(|label| std::fs::canonicalize(label.path()).ok() == Some(device.clone()))
        .map(|label| label.file_name().to_string_lossy().replace("\\x20", " "))
}

pub fn system() -> Option<(String, String)> {
    os_release(&os_release_text()?)
}

pub(crate) fn os_release_text() -> Option<String> {
    OS_RELEASE.iter().map(read).find(|text| !text.is_empty())
}

pub(crate) fn os_release_field(text: &str, key: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .map(|value| value.trim().trim_matches('"').to_owned())
        .filter(|value| !value.is_empty())
}

fn os_release(text: &str) -> Option<(String, String)> {
    let field = |key: &str| os_release_field(text, key);
    Some((
        field("NAME")?,
        ["VERSION", "VERSION_ID", "BUILD_ID"]
            .into_iter()
            .find_map(field)
            .unwrap_or_default(),
    ))
}

pub fn screen_inches() -> Option<u32> {
    std::fs::read_dir("/sys/class/drm")
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            name.contains("-eDP-") || name.contains("-LVDS-")
        })
        .find_map(|path: PathBuf| edid_inches(&std::fs::read(path.join("edid")).ok()?))
}

fn edid_inches(edid: &[u8]) -> Option<u32> {
    let (width_cm, height_cm) = (f64::from(*edid.get(21)?), f64::from(*edid.get(22)?));
    (width_cm > 0.0 && height_cm > 0.0).then(|| (width_cm.hypot(height_cm) / 2.54).round() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_distribution_without_a_version_number_is_still_named() {
        let named = |text: &str| os_release(text).unwrap();
        assert_eq!(
            named("NAME=\"Arch Linux\"\nBUILD_ID=rolling\n"),
            ("Arch Linux".to_owned(), "rolling".to_owned())
        );
        assert_eq!(named("NAME=Void\n"), ("Void".to_owned(), String::new()));
    }

    #[test]
    fn the_drawing_follows_the_case_the_computer_says_it_has() {
        for (chassis, model, has_battery, drawing) in [
            (Some(10), "LENOVO ThinkPad L14 Gen 2", true, THINKPAD),
            (Some(31), "Dell Inc. XPS 13", true, GENERIC),
            (Some(3), "ASUSTeK PRIME B550M-A", false, TOWER),
            (Some(13), "HP All-in-One 24", false, ALL_IN_ONE),
            (Some(35), "Intel NUC11", false, MINI_PC),
            (
                Some(1),
                "QEMU Standard PC (Q35 + ICH9, 2009)",
                false,
                VIRTUAL_MACHINE,
            ),
            (
                Some(3),
                "Microsoft Corporation Virtual Machine",
                true,
                VIRTUAL_MACHINE,
            ),
            (None, " Apple MacBook Air (M1, 2020)", true, GENERIC),
            (Some(2), "", false, TOWER),
        ] {
            assert!(
                drawing_of(chassis, model, has_battery) == drawing,
                "{model}"
            );
        }
    }

    #[test]
    fn a_thinkpad_is_named_by_its_version_a_bare_board_by_its_vendor_and_placeholders_are_skipped()
    {
        let thinkpad = [
            "20X1S0QE00",
            "ThinkPad L14 Gen 2",
            "ThinkPad L14 Gen 2",
            "LENOVO 20X1",
        ];
        assert_eq!(
            model_name("LENOVO", thinkpad).as_deref(),
            Some("ThinkPad L14 Gen 2")
        );
        assert_eq!(
            model_name("Dell Inc.", ["XPS 13 9310", "", "XPS", "Dell Inc. 0DXP1F"]).as_deref(),
            Some("XPS 13 9310")
        );
        assert_eq!(
            model_name(
                "ASUSTeK",
                [
                    "System Product Name",
                    "",
                    "To be filled by O.E.M.",
                    "ASUSTeK PRIME B550M-A"
                ]
            )
            .as_deref(),
            Some("ASUSTeK PRIME B550M-A")
        );
        assert_eq!(
            model_name("ASUSTeK", ["Default string", "", "", "ASUSTeK "]),
            None
        );
    }

    #[test]
    fn x86_reads_its_model_name_and_arm_its_implementer_and_parts() {
        let x86 = |model: &str| x86_processor(&format!("processor\t: 0\nmodel name\t: {model}\n"));
        assert_eq!(
            x86("AMD Ryzen 5 PRO 5650U with Radeon Graphics").as_deref(),
            Some("AMD Ryzen 5 PRO 5650U")
        );
        assert_eq!(
            x86("11th Gen Intel(R) Core(TM) i5-1135G7 @ 2.40GHz").as_deref(),
            Some("Intel Core i5-1135G7")
        );
        let arm = |parts: &[&str]| {
            let cores: String = parts
                .iter()
                .map(|part| {
                    format!("processor\t: 0\nCPU implementer\t: 0x41\nCPU part\t: {part}\n\n")
                })
                .collect();
            arm_processor(&cores)
        };
        assert_eq!(
            arm(&["0xd05", "0xd05", "0xd0b"]).as_deref(),
            Some("Arm Cortex-A55 + Cortex-A76")
        );
        assert_eq!(
            arm_processor("CPU implementer\t: 0x61\nCPU part\t: 0x000\n").as_deref(),
            Some("Apple")
        );
        assert_eq!(arm_processor("CPU implementer\t: 0x99\n"), None);
    }

    #[test]
    fn os_release_and_edid_give_the_system_and_the_screen() {
        assert_eq!(
            os_release("NAME=NixOS\nVERSION=\"26.05 (Yarara)\"\nVERSION_ID=\"26.05\"\n"),
            Some(("NixOS".to_owned(), "26.05 (Yarara)".to_owned()))
        );
        assert_eq!(
            os_release("NAME=\"Arch Linux\"\nVERSION_ID=rolling\n"),
            Some(("Arch Linux".to_owned(), "rolling".to_owned()))
        );
        assert_eq!(
            edid_inches(&[[0u8; 21].as_slice(), &[31, 17]].concat()),
            Some(14)
        );
        assert_eq!(edid_inches(&[]), None);
    }
}
