use std::io;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use crate::cups::{DISMISSED, output};

const FILE: &str = "/etc/group";
const PEOPLE: RangeInclusive<u32> = 1000..=29999;
const TOOLS: [&str; 3] = ["groupadd", "gpasswd", "groupdel"];
const NOT_AUTHORIZED: &str = "Not authorized";
const SYSTEM: [&str; 5] = [
    "/run/current-system/sw/bin",
    "/usr/sbin",
    "/usr/bin",
    "/sbin",
    "/bin",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub id: u32,
    pub name: String,
    pub members: Vec<String>,
}

impl Group {
    pub fn is_shared(&self, logins: &[&str]) -> bool {
        PEOPLE.contains(&self.id) && !logins.contains(&self.name.as_str())
    }
}

pub fn read() -> Vec<Group> {
    parse(&std::fs::read_to_string(FILE).unwrap_or_default())
}

fn parse(file: &str) -> Vec<Group> {
    file.lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(':').collect();
            Some(Group {
                name: (*fields.first()?).to_owned(),
                id: fields.get(2)?.parse().ok()?,
                members: fields
                    .get(3)?
                    .split(',')
                    .filter(|member| !member.is_empty())
                    .map(str::to_owned)
                    .collect(),
            })
        })
        .collect()
}

pub fn supported() -> bool {
    can_ask_an_administrator() && TOOLS.iter().all(|tool| installed(tool).is_some())
}

pub(crate) fn can_ask_an_administrator() -> bool {
    on_path("pkexec")
}

pub(crate) fn on_path(tool: &str) -> bool {
    let folders = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&folders).any(|folder| folder.join(tool).is_file())
}

pub fn create(name: &str) -> io::Result<()> {
    administer("groupadd", &["--", name])
}

pub fn set_members(name: &str, shown: &[String], wanted: &[String]) -> io::Result<()> {
    let stored = read().into_iter().find(|group| group.name == name);
    let members = changed(&stored.unwrap_or_default().members, shown, wanted);
    administer("gpasswd", &["-M", &members.join(","), "--", name])
}

fn changed(stored: &[String], shown: &[String], wanted: &[String]) -> Vec<String> {
    let kept = stored
        .iter()
        .filter(|member| !shown.contains(member) || wanted.contains(member));
    let added = wanted
        .iter()
        .filter(|member| !shown.contains(member) && !stored.contains(member));
    kept.chain(added).cloned().collect()
}

pub fn delete(name: &str) -> io::Result<()> {
    administer("groupdel", &["--", name])
}

pub fn refused(error: &io::Error) -> bool {
    let reason = error.to_string();
    [DISMISSED, NOT_AUTHORIZED]
        .iter()
        .any(|word| reason.contains(word))
}

fn administer(tool: &str, arguments: &[&str]) -> io::Result<()> {
    let tool = installed(tool).ok_or(io::ErrorKind::NotFound)?;
    output("pkexec", &[&[&*tool.to_string_lossy()], arguments].concat()).map(drop)
}

pub(crate) fn installed(tool: &str) -> Option<PathBuf> {
    SYSTEM
        .iter()
        .map(|folder| Path::new(folder).join(tool))
        .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_a_group_changes_only_the_members_switched_and_keeps_those_added_meanwhile() {
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        let (shown, stored): (Vec<String>, Vec<String>) =
            (names(&["ana", "eva"]), names(&["ana", "eva", "luis"]));
        assert_eq!(changed(&stored, &shown, &names(&["ana"])), ["ana", "luis"]);
        assert_eq!(
            changed(&stored, &shown, &names(&["ana", "eva", "omar"])),
            ["ana", "eva", "luis", "omar"]
        );
        assert_eq!(changed(&names(&["ana"]), &shown, &shown), ["ana"]);
    }

    #[test]
    fn a_group_people_share_is_neither_of_the_system_nor_one_persons_own() {
        let groups =
            parse("wheel:x:10:ana\nana:x:1000:\nfamilia:x:1001:ana,luis\nnixbld:x:30000:nixbld1\n");
        let shared: Vec<&Group> = groups
            .iter()
            .filter(|group| group.is_shared(&["ana", "luis"]))
            .collect();
        assert_eq!(
            shared,
            [&Group {
                id: 1001,
                name: "familia".into(),
                members: vec!["ana".into(), "luis".into()],
            }]
        );
    }
}
