use super::{Failure, Update, told};
use crate::cups::output;
use crate::groups::on_path;

const FLATPAK: &str = "flatpak";
const UNITS: [(&str, f64); 4] = [("kB", 1e3), ("MB", 1e6), ("GB", 1e9), ("TB", 1e12)];

pub(super) fn is_installed() -> bool {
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
