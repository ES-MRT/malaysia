use std::collections::HashMap;

use super::install::{Commands, command};
use super::packages::common_name;
use super::{Change, Failure, KERNEL, MESA, NVIDIA, told};
use crate::command::output;

const NAMES: [(&str, &str); 3] = [
    ("kernel-core", KERNEL),
    ("mesa-dri-drivers", MESA),
    ("xorg-x11-drv-nvidia", NVIDIA),
];

pub(super) fn changes() -> Result<Vec<Change>, Failure> {
    let newer = [
        "repoquery",
        "--refresh",
        "--upgrades",
        "--latest-limit=1",
        "--queryformat",
        "%{name} %{evr}\n",
    ];
    let newer = output("dnf5", &newer).map_err(told)?;
    let format = "%{INSTALLTIME} %{NAME} %{EVR}\n";
    let installed = output("rpm", &["-qa", "--queryformat", format]).map_err(told)?;
    Ok(parse(&newer, &installed))
}

pub(super) fn install() -> Commands {
    vec![
        command(&["/usr/bin/dnf5", "upgrade", "--offline", "-y"]),
        command(&[
            "/usr/bin/env",
            "DNF_SYSTEM_UPGRADE_NO_REBOOT=1",
            "/usr/bin/dnf5",
            "offline",
            "reboot",
            "-y",
        ]),
    ]
}

fn parse(newer: &str, installed: &str) -> Vec<Change> {
    let mut installed: Vec<(u64, &str, &str)> = installed
        .lines()
        .filter_map(|line| {
            let mut words = line.split(' ');
            Some((words.next()?.parse().ok()?, words.next()?, words.next()?))
        })
        .collect();
    installed.sort_unstable();
    let latest: HashMap<&str, &str> = installed
        .into_iter()
        .map(|(_, name, version)| (name, version))
        .collect();
    newer
        .lines()
        .filter_map(|line| {
            let (name, after) = line.split_once(' ')?;
            let before = latest.get(name)?;
            Some(Change::versions(
                common_name(name, &NAMES),
                Some(before),
                after,
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upgrade_is_told_against_the_version_installed_last() {
        let newer = "Repositories loaded.\n\
            kernel-core 7.0.6-300.fc45\n\
            bash 5.3.9-1.fc45\n\n";
        let installed = "1798000000 kernel-core 7.0.4-300.fc45\n\
            1797000000 kernel-core 7.0.2-300.fc45\n\
            1790000000 bash 5.3.8-1.fc45\n";
        assert_eq!(
            parse(newer, installed),
            [
                Change::versions(KERNEL.into(), Some("7.0.4-300.fc45"), "7.0.6-300.fc45"),
                Change::versions("bash".into(), Some("5.3.8-1.fc45"), "5.3.9-1.fc45"),
            ]
        );
    }
}
