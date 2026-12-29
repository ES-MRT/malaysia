use std::io;
use std::time::Duration;

use config::SoftwareUpdate;

use super::{Failure, Update, cache, told};
use crate::command::on_path;
use crate::command::output;

const FLATPAK: &str = "flatpak";
const FLATHUB: &str = "flathub";
const FLATHUB_FILE: &str = "https://dl.flathub.org/repo/flathub.flatpakrepo";
const INSTALL: [&str; 5] = [
    "install",
    "--user",
    "--noninteractive",
    "--or-update",
    FLATHUB,
];
const LAST: &str = "flatpaks-updated";
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const LOOK_AGAIN: Duration = Duration::from_secs(30 * 60);
const UNITS: [(&str, f64); 4] = [("kB", 1e3), ("MB", 1e6), ("GB", 1e9), ("TB", 1e12)];

pub fn is_installed() -> bool {
    on_path(FLATPAK)
}

pub(super) fn updates() -> Result<Vec<Update>, Failure> {
    let columns = "--columns=application,name,version,download-size";
    output(FLATPAK, &["remote-ls", "--updates", columns])
        .map(|listed| parse(&listed))
        .map_err(told)
}

pub(super) fn update_all() -> Result<(), Failure> {
    output(FLATPAK, &["update", "--noninteractive"])
        .map(drop)
        .map_err(told)
}

pub fn install_apps(apps: &[String]) -> io::Result<()> {
    output(
        FLATPAK,
        &[
            "remote-add",
            "--user",
            "--if-not-exists",
            FLATHUB,
            FLATHUB_FILE,
        ],
    )?;
    let apps: Vec<&str> = apps.iter().map(String::as_str).collect();
    output(FLATPAK, &[&INSTALL[..], &apps].concat()).map(drop)
}

pub fn keep_updated() {
    let Some(last) = cache(LAST) else {
        return;
    };
    let mut wait = LOOK_AGAIN;
    loop {
        std::thread::sleep(wait);
        let updated_today = std::fs::metadata(&last)
            .and_then(|last| last.modified())
            .is_ok_and(|last| last.elapsed().is_ok_and(|elapsed| elapsed < DAY));
        if updated_today
            || !SoftwareUpdate::load().flatpaks
            || !is_installed()
            || crate::nm::costs_money()
        {
            continue;
        }
        let updated = update_all().and_then(|()| {
            let folder = last.parent().unwrap_or(&last);
            std::fs::create_dir_all(folder)
                .and_then(|()| std::fs::write(&last, ""))
                .map_err(told)
        });
        wait = wait_after(wait, updated.is_ok());
        if let Err(failure) = updated {
            eprintln!("the Flatpak apps were not updated: {failure:?}");
        }
    }
}

fn wait_after(waited: Duration, updated: bool) -> Duration {
    match updated {
        true => LOOK_AGAIN,
        false => (waited * 2).min(DAY),
    }
}

fn parse(listed: &str) -> Vec<Update> {
    listed
        .lines()
        .filter_map(|line| {
            let [id, name, version, size] = line.split('\t').collect::<Vec<_>>().try_into().ok()?;
            Some(Update {
                id: id.to_owned(),
                name: name.to_owned(),
                version: version.to_owned(),
                bytes: bytes(size),
                blocked: None,
            })
        })
        .collect()
}

fn bytes(size: &str) -> u64 {
    let mut words = size.split_whitespace();
    let number: f64 = words
        .next()
        .and_then(|word| word.parse().ok())
        .unwrap_or_default();
    let unit = words
        .next()
        .and_then(|word| UNITS.iter().find(|(unit, _)| *unit == word))
        .map_or(1.0, |(_, unit)| *unit);
    (number * unit) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_update_waits_twice_as_long_up_to_a_day_and_a_good_one_starts_over() {
        assert_eq!(wait_after(LOOK_AGAIN, false), LOOK_AGAIN * 2);
        assert_eq!(wait_after(DAY - LOOK_AGAIN, false), DAY);
        assert_eq!(wait_after(DAY, false), DAY);
        assert_eq!(wait_after(DAY, true), LOOK_AGAIN);
    }

    #[test]
    fn an_update_keeps_an_empty_version_and_its_size_in_bytes() {
        let told = "org.gimp.GIMP\tGNU Image Manipulation Program\t3.2.0\t123.4\u{a0}MB\n\
            org.gnome.Platform\tGNOME Application Platform version 50\t\t56\u{a0}kB\n\
            Looking for updates…\n";
        let update = |id: &str, name: &str, version: &str, bytes| Update {
            id: id.into(),
            name: name.into(),
            version: version.into(),
            bytes,
            blocked: None,
        };
        assert_eq!(
            parse(told),
            [
                update(
                    "org.gimp.GIMP",
                    "GNU Image Manipulation Program",
                    "3.2.0",
                    123_400_000
                ),
                update(
                    "org.gnome.Platform",
                    "GNOME Application Platform version 50",
                    "",
                    56_000
                ),
            ]
        );
    }
}
