use std::process::{Command, Stdio};

use super::install::{Commands, command};
use super::packages::common_name;
use super::{Change, Failure, KERNEL, NVIDIA, build, told};
use crate::command::on_path;

const CHECK: &str = "checkupdates";
const CHECK_PACKAGE: &str = "pacman-contrib";
const NOTHING_NEW: i32 = 2;
const NAMES: [(&str, &str); 4] = [
    ("linux-hardened", KERNEL),
    ("linux-lts", KERNEL),
    ("linux-zen", KERNEL),
    ("nvidia-utils", NVIDIA),
];

pub(super) fn changes() -> Result<Vec<Change>, Failure> {
    if !on_path(CHECK) {
        return Err(Failure::Missing(CHECK_PACKAGE));
    }
    let checked = Command::new(CHECK)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .output()
        .map_err(told)?;
    let text = |bytes: &[u8]| build::plain(&String::from_utf8_lossy(bytes));
    match checked.status.code() {
        Some(0) => Ok(parse(&text(&checked.stdout))),
        Some(NOTHING_NEW) => Ok(Vec::new()),
        _ => Err(Failure::Told(text(&checked.stderr))),
    }
}

pub(super) fn install() -> Commands {
    vec![command(&["/usr/bin/pacman", "-Syu", "--noconfirm"])]
}

fn parse(listed: &str) -> Vec<Change> {
    listed
        .lines()
        .filter_map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            let [name, before, "->", after] = words[..] else {
                return None;
            };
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
    fn each_line_of_checkupdates_is_a_change_and_a_kernel_has_one_name() {
        let told = "linux-zen 7.0.4.zen1-1 -> 7.0.6.zen1-1\n\
            mesa 1:26.3.1-1 -> 1:26.3.2-1\n\
            ==> ERROR: Cannot fetch updates\n";
        assert_eq!(
            parse(told),
            [
                Change::versions(KERNEL.into(), Some("7.0.4.zen1-1"), "7.0.6.zen1-1"),
                Change::versions("mesa".into(), Some("1:26.3.1-1"), "1:26.3.2-1"),
            ]
        );
    }
}
