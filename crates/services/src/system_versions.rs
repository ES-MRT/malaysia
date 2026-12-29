use std::io;
use std::path::{Path, PathBuf};

use crate::command::output;
use crate::computer::runs_nixos;

const PROFILES: &str = "/nix/var/nix/profiles";
const CHOSEN: &str = "/nix/var/nix/profiles/system";
const IN_USE: [&str; 2] = ["/run/current-system", "/run/booted-system"];
const SHELL: &str = "/bin/sh";
const CLEAN_UP: &str = include_str!("clean-system-versions.sh");

#[derive(Clone, Debug, PartialEq)]
pub struct Versions {
    pub previous: usize,
    pub removable: Vec<u32>,
    pub kept: Vec<u32>,
}

pub fn read() -> Option<Versions> {
    if !runs_nixos() {
        return None;
    }
    let chosen = number(std::fs::read_link(CHOSEN).ok()?.to_str()?)?;
    let in_use: Vec<PathBuf> = IN_USE
        .iter()
        .filter_map(|system| std::fs::canonicalize(system).ok())
        .collect();
    let listed: Vec<(u32, bool)> = std::fs::read_dir(PROFILES)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let number = number(entry.file_name().to_str()?)?;
            let used = systems(&entry.path()).any(|system| in_use.contains(&system));
            Some((number, used))
        })
        .collect();
    Some(sorted_out(listed, chosen))
}

fn systems(version: &Path) -> impl Iterator<Item = PathBuf> {
    let special = std::fs::read_dir(version.join("specialisation"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path());
    std::iter::once(version.to_owned())
        .chain(special)
        .filter_map(|system| std::fs::canonicalize(system).ok())
}

fn number(link: &str) -> Option<u32> {
    link.strip_prefix("system-")?
        .strip_suffix("-link")?
        .parse()
        .ok()
}

fn sorted_out(mut listed: Vec<(u32, bool)>, chosen: u32) -> Versions {
    listed.sort_unstable();
    let before = listed
        .iter()
        .map(|(number, _)| *number)
        .filter(|number| *number < chosen)
        .max();
    let (kept, removable): (Vec<_>, Vec<_>) = listed
        .iter()
        .partition(|(number, used)| *used || *number == chosen || Some(*number) == before);
    let numbers = |versions: Vec<(u32, bool)>| versions.into_iter().map(|(number, _)| number);
    Versions {
        previous: listed
            .iter()
            .filter(|(number, _)| *number != chosen)
            .count(),
        removable: numbers(removable).collect(),
        kept: numbers(kept).collect(),
    }
}

pub fn ranges(numbers: &[u32]) -> String {
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for number in numbers {
        match ranges.last_mut() {
            Some((_, last)) if *last + 1 == *number => *last = *number,
            _ => ranges.push((*number, *number)),
        }
    }
    let ranges: Vec<String> = ranges
        .into_iter()
        .map(|(first, last)| match first == last {
            true => first.to_string(),
            false => format!("{first}–{last}"),
        })
        .collect();
    ranges.join(", ")
}

pub fn clean_up(numbers: &[u32]) -> io::Result<()> {
    let numbers: Vec<String> = numbers.iter().map(u32::to_string).collect();
    let numbers: Vec<&str> = numbers.iter().map(String::as_str).collect();
    let script = [SHELL, "-c", CLEAN_UP, SHELL];
    output("pkexec", &[&script, &numbers[..]].concat()).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_the_one_before_it_and_the_ones_in_use_are_never_offered_for_deletion() {
        let listed = |used: &[u32]| {
            [9, 3, 4, 7, 8, 12]
                .map(|number| (number, used.contains(&number)))
                .to_vec()
        };
        let versions = sorted_out(listed(&[4, 9]), 9);
        assert_eq!(versions.removable, [3, 7, 12]);
        assert_eq!(versions.kept, [4, 8, 9]);
        assert_eq!(versions.previous, 5);
        assert_eq!(sorted_out(vec![(1, true)], 1).removable, Vec::<u32>::new());
    }

    #[test]
    fn versions_are_told_in_ranges() {
        assert_eq!(ranges(&[3, 4, 5, 7, 9, 10]), "3–5, 7, 9–10");
        assert_eq!(ranges(&[]), "");
        assert_eq!(number("system-42-link"), Some(42));
        assert_eq!(number("system"), None);
        assert_eq!(number("per-user"), None);
    }
}
