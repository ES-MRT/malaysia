pub const KERNEL: &str = "linux";
pub const NVIDIA: &str = "nvidia-x11";
pub const MESA: &str = "mesa";
pub const SYSTEMD: &str = "systemd";
pub const GLIBC: &str = "glibc";
const ARROW: &str = " → ";
const ABSENT: &str = "∅";
const UNVERSIONED: &str = "ε";
const UNITS: [(&str, f64); 5] = [
    ("B", 1.0),
    ("KiB", 1024.0),
    ("MiB", 1_048_576.0),
    ("GiB", 1_073_741_824.0),
    ("TiB", 1_099_511_627_776.0),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub name: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub bytes: i64,
}

impl Change {
    pub(super) fn versions(name: String, before: Option<&str>, after: &str) -> Change {
        Change {
            name,
            before: before.map(str::to_owned),
            after: Some(after.to_owned()),
            bytes: 0,
        }
    }
}

pub(super) fn parse(told: &str) -> Vec<Change> {
    told.lines().filter_map(change).collect()
}

fn change(line: &str) -> Option<Change> {
    let (name, rest) = line.trim().split_once(": ")?;
    let (rest, bytes) = match rest.rsplit_once(", ") {
        Some((versions, last)) => match size(last) {
            Some(bytes) => (versions, bytes),
            None => (rest, 0),
        },
        None => match size(rest) {
            Some(bytes) => ("", bytes),
            None => (rest, 0),
        },
    };
    let (before, after) = match rest.split_once(ARROW) {
        Some((before, after)) => (version(before), version(after)),
        None if rest.is_empty() => (Some(String::new()), Some(String::new())),
        None => return None,
    };
    Some(Change {
        name: name.to_owned(),
        before,
        after,
        bytes,
    })
}

fn version(told: &str) -> Option<String> {
    match told {
        ABSENT => None,
        UNVERSIONED => Some(String::new()),
        version => Some(version.to_owned()),
    }
}

fn size(told: &str) -> Option<i64> {
    let (number, unit) = told.split_once(' ')?;
    let (_, unit) = UNITS.iter().find(|(name, _)| *name == unit)?;
    let number: f64 = number.parse().ok()?;
    Some((number * unit) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(name: &str, before: Option<&str>, after: Option<&str>, bytes: i64) -> Change {
        Change {
            name: name.into(),
            before: before.map(Into::into),
            after: after.map(Into::into),
            bytes,
        }
    }

    #[test]
    fn every_form_nix_prints_keeps_its_versions_and_its_signed_size() {
        let told = "brotli: 1.2.0 → 1.2.1\n\
            curl: 8.22.0 → 8.23.0, -67.4 KiB\n\
            hwdata: 0.412 → 0.413, 66.3 KiB\n\
            older-nix: 1 → 2, +2.0 KiB\n\
            libpciaccess: -134.3 KiB\n\
            linux: 6.18.64, 6.18.64-modules → 6.18.70, 6.18.70-modules, 1.5 MiB\n\
            publicsuffix-list: 0-unstable-2026-09-02 → 0-unstable-2026-10-22\n\
            bash: ∅ → 5.3p20, 3.8 MiB\n\
            unit-usbmuxd.service: ε → ∅\n\
            usbmuxd: 1.1.1+date=2025-12-06 → ∅, -1.0 GiB\n";
        assert_eq!(
            parse(told),
            [
                change("brotli", Some("1.2.0"), Some("1.2.1"), 0),
                change("curl", Some("8.22.0"), Some("8.23.0"), -69_017),
                change("hwdata", Some("0.412"), Some("0.413"), 67_891),
                change("older-nix", Some("1"), Some("2"), 2_048),
                change("libpciaccess", Some(""), Some(""), -137_523),
                change(
                    "linux",
                    Some("6.18.64, 6.18.64-modules"),
                    Some("6.18.70, 6.18.70-modules"),
                    1_572_864
                ),
                change(
                    "publicsuffix-list",
                    Some("0-unstable-2026-09-02"),
                    Some("0-unstable-2026-10-22"),
                    0
                ),
                change("bash", None, Some("5.3p20"), 3_984_588),
                change("unit-usbmuxd.service", Some(""), None, 0),
                change(
                    "usbmuxd",
                    Some("1.1.1+date=2025-12-06"),
                    None,
                    -1_073_741_824
                ),
            ]
        );
    }

    #[test]
    fn a_line_that_is_not_a_change_is_left_out() {
        assert!(parse("warning: ignoring untrusted setting\n\nerror\n").is_empty());
    }
}
