use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use ctappearance::xdg::{config_home, home};

const LISTED: &str = "/etc/shells";
const NIX_STORE: &str = "/nix/store";
const ANSWER_LIMIT: Duration = Duration::from_secs(2);
const LOOK_AGAIN: Duration = Duration::from_millis(10);
const MOST_READ: usize = 512;

pub fn listed(current: &str) -> Vec<String> {
    all(
        &std::fs::read_to_string(LISTED).unwrap_or_default(),
        current,
    )
}

fn all(file: &str, current: &str) -> Vec<String> {
    let mut shells: Vec<String> = file
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('/'))
        .chain([current])
        .map(str::to_owned)
        .collect();
    shells.sort();
    shells.dedup();
    shells
}

pub fn installed(current: &str) -> Vec<String> {
    let mut found = listed(current);
    found.retain(|shell| shell == current || Path::new(shell).is_file());
    one_for_each_name(found, current)
}

fn one_for_each_name(mut shells: Vec<String>, current: &str) -> Vec<String> {
    shells.sort_by_key(|shell| {
        (
            name(shell).to_owned(),
            shell != current,
            shell.starts_with(NIX_STORE),
        )
    });
    shells.dedup_by(|one, other| name(one) == name(other));
    shells
}

pub fn name(shell: &str) -> &str {
    shell.rsplit('/').next().unwrap_or(shell)
}

pub fn version(shell: &str) -> Option<String> {
    let mut asked = Command::new(shell)
        .arg("--version")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut answer = asked.stdout.take()?;
    let asked_at = Instant::now();
    while asked.try_wait().ok()?.is_none() {
        if asked_at.elapsed() >= ANSWER_LIMIT {
            let _ = asked.kill();
            let _ = asked.wait();
            return None;
        }
        std::thread::sleep(LOOK_AGAIN);
    }
    let mut text = [0; MOST_READ];
    let read = answer.read(&mut text).ok()?;
    version_in(&String::from_utf8_lossy(&text[..read]))
}

fn version_in(answer: &str) -> Option<String> {
    answer
        .lines()
        .next()?
        .split_whitespace()
        .map(|word| {
            let word = word.strip_prefix('v').unwrap_or(word);
            let end = word.find(|letter: char| !letter.is_ascii_digit() && letter != '.');
            word[..end.unwrap_or(word.len())].trim_matches('.')
        })
        .find(|number| number.contains('.'))
        .map(str::to_owned)
}

pub fn configuration(shell: &str) -> Option<PathBuf> {
    match name(shell) {
        "bash" => Some(home()?.join(".bashrc")),
        "zsh" => Some(
            std::env::var_os("ZDOTDIR")
                .map(PathBuf::from)
                .or_else(home)?
                .join(".zshrc"),
        ),
        "fish" => Some(config_home()?.join("fish/config.fish")),
        "nu" => Some(config_home()?.join("nushell/config.nu")),
        "ksh" => Some(home()?.join(".kshrc")),
        "tcsh" => Some(home()?.join(".tcshrc")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_shell_is_offered_once_by_name_and_the_one_in_use_or_a_lasting_path_wins() {
        let file = "# shells\n/nix/store/abc-fish/bin/fish\n/run/current-system/sw/bin/fish\n\
            /bin/sh\n/run/current-system/sw/bin/bash\n/usr/bin/bash\n";
        let offered = |current: &str| one_for_each_name(all(file, current), current);
        assert_eq!(
            offered("/usr/bin/bash"),
            [
                "/usr/bin/bash",
                "/run/current-system/sw/bin/fish",
                "/bin/sh"
            ]
        );
        assert_eq!(
            offered("/opt/zsh"),
            [
                "/run/current-system/sw/bin/bash",
                "/run/current-system/sw/bin/fish",
                "/bin/sh",
                "/opt/zsh"
            ]
        );
    }

    #[test]
    fn the_version_is_the_first_dotted_number_a_shell_answers() {
        for (answer, version) in [
            (
                "GNU bash, version 5.3.3(1)-release (x86_64-pc-linux-gnu)\nCopyright 2025",
                Some("5.3.3"),
            ),
            ("zsh 5.9 (x86_64-unknown-linux-gnu)", Some("5.9")),
            ("fish, version 4.2.1", Some("4.2.1")),
            ("BusyBox v1.36.1 (2024) multi-call binary.", Some("1.36.1")),
            ("0.108.0", Some("0.108.0")),
            ("sh: 0: Illegal option --", None),
            ("", None),
        ] {
            assert_eq!(version_in(answer).as_deref(), version, "{answer}");
        }
    }
}
