use super::install::{Commands, command};
use super::packages::common_name;
use super::{Change, Failure, GLIBC, KERNEL, MESA, NVIDIA, cache, told};
use crate::command::output;

const APT: &str = "apt-get";
const KERNEL_IMAGE: &str = "linux-image-";
const NVIDIA_DRIVER: &str = "nvidia-driver";
const NAMES: [(&str, &str); 2] = [("libc6", GLIBC), ("libgl1-mesa-dri", MESA)];

pub(super) fn changes() -> Result<Vec<Change>, Failure> {
    let lists = cache("apt").ok_or(Failure::Unanswered)?;
    std::fs::create_dir_all(lists.join("partial")).map_err(told)?;
    let lists = format!("Dir::State::lists={}", lists.display());
    let own = [
        "-o",
        &lists,
        "-o",
        "Dir::Cache::pkgcache=",
        "-o",
        "Dir::Cache::srcpkgcache=",
        "-o",
        "APT::Update::Error-Mode=any",
    ];
    output(APT, &[&own[..], &["-q", "update"]].concat()).map_err(told)?;
    let simulated = ["-s", "--with-new-pkgs", "upgrade"];
    output(APT, &[&own[..], &simulated].concat())
        .map(|listed| parse(&listed))
        .map_err(told)
}

pub(super) fn install() -> Commands {
    let quiet = ["/usr/bin/env", "DEBIAN_FRONTEND=noninteractive"];
    let apt = ["/usr/bin/apt-get", "-y"];
    let keep_settings = [
        "-o",
        "Dpkg::Options::=--force-confdef",
        "-o",
        "Dpkg::Options::=--force-confold",
    ];
    vec![
        command(&[&apt[..], &["update"]].concat()),
        command(
            &[
                &quiet[..],
                &apt,
                &keep_settings,
                &["--with-new-pkgs", "upgrade"],
            ]
            .concat(),
        ),
    ]
}

fn parse(simulated: &str) -> Vec<Change> {
    simulated.lines().filter_map(change).collect()
}

fn change(line: &str) -> Option<Change> {
    let (name, rest) = line.strip_prefix("Inst ")?.split_once(' ')?;
    let (before, rest) = match rest.strip_prefix('[') {
        Some(rest) => {
            let (before, rest) = rest.split_once("] ")?;
            (Some(before), rest)
        }
        None => (None, rest),
    };
    let after = rest.strip_prefix('(')?.split([' ', ')']).next()?;
    let newest_kernel = name
        .strip_prefix(KERNEL_IMAGE)
        .is_some_and(|flavour| !flavour.starts_with(|letter: char| letter.is_ascii_digit()));
    let name = match name {
        _ if newest_kernel => KERNEL.to_owned(),
        name if name.starts_with(NVIDIA_DRIVER) => NVIDIA.to_owned(),
        name => common_name(name, &NAMES),
    };
    Some(Change::versions(name, before, after))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_simulated_upgrade_lists_what_it_unpacks_with_both_versions() {
        let told = "Reading package lists...\n\
            Inst libc6 [2.41-12] (2.41-13 Debian:13.2/stable [amd64]) []\n\
            Inst linux-image-6.12.57+deb13-amd64 (6.12.57-1 Debian:13.2/stable [amd64])\n\
            Inst linux-image-amd64 [6.12.48-1] (6.12.57-1 Debian:13.2/stable [amd64])\n\
            Conf libc6 (2.41-13 Debian:13.2/stable [amd64])\n";
        assert_eq!(
            parse(told),
            [
                Change::versions(GLIBC.into(), Some("2.41-12"), "2.41-13"),
                Change::versions("linux-image-6.12.57+deb13-amd64".into(), None, "6.12.57-1"),
                Change::versions(KERNEL.into(), Some("6.12.48-1"), "6.12.57-1"),
            ]
        );
    }
}
