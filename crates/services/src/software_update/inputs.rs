use std::process::{Command, Stdio};

use serde_json::Value;

use super::Failure;

const NIXPKGS: (&str, &str) = ("NixOS", "nixpkgs");
const REGISTRY_BRANCH: &str = "nixpkgs-unstable";
const DEFAULT_BRANCH: &str = "HEAD";
const UNREACHABLE: [i32; 4] = [5, 6, 7, 28];

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Input {
    pub name: String,
    pub owner: String,
    pub repo: String,
    pub branch: String,
    pub rev: String,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Inputs {
    pub followed: Vec<Input>,
    pub unknown: Vec<String>,
}

pub(super) struct Published {
    pub rev: String,
    pub date: String,
}

impl Inputs {
    pub fn rev(&self, name: &str) -> Option<&str> {
        self.followed
            .iter()
            .find(|input| input.name == name)
            .map(|input| input.rev.as_str())
    }
}

impl Input {
    pub fn channel(branch: &str, rev: String) -> Input {
        Input {
            name: NIXPKGS.1.to_owned(),
            owner: NIXPKGS.0.to_owned(),
            repo: NIXPKGS.1.to_owned(),
            branch: branch.to_owned(),
            rev,
        }
    }
}

pub(super) fn of_lock(lock: &str) -> Option<Inputs> {
    let lock: Value = serde_json::from_str(lock).ok()?;
    let nodes = lock.get("nodes")?;
    let root = nodes.get(lock.get("root")?.as_str()?)?;
    let mut inputs = Inputs::default();
    let Some(named) = root.get("inputs").and_then(Value::as_object) else {
        return Some(inputs);
    };
    for (name, node) in named {
        let Some(node) = node.as_str().and_then(|node| nodes.get(node)) else {
            continue;
        };
        if node["original"].get("rev").is_some() {
            continue;
        }
        match followed(name, node) {
            Some(input) => inputs.followed.push(input),
            None => inputs.unknown.push(name.clone()),
        }
    }
    Some(inputs)
}

fn followed(name: &str, node: &Value) -> Option<Input> {
    let (locked, original) = (node.get("locked")?, node.get("original")?);
    let text = |value: &Value, key: &str| value.get(key)?.as_str().map(str::to_owned);
    if text(locked, "type")? != "github" || locked.get("host").is_some() {
        return None;
    }
    let unnamed = match text(original, "type")?.as_str() {
        "indirect" => REGISTRY_BRANCH,
        _ => DEFAULT_BRANCH,
    };
    let input = Input {
        name: name.to_owned(),
        owner: text(locked, "owner")?,
        repo: text(locked, "repo")?,
        branch: text(original, "ref").unwrap_or_else(|| unnamed.to_owned()),
        rev: text(locked, "rev")?,
    };
    let plain = |text: &str, more: &str| {
        !text.is_empty()
            && !text.contains("..")
            && text
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || more.contains(letter))
    };
    (plain(&input.owner, "-_.") && plain(&input.repo, "-_.") && plain(&input.branch, "-_./"))
        .then_some(input)
}

pub(super) fn published(input: &Input) -> Result<Published, Failure> {
    let Input {
        owner,
        repo,
        branch,
        ..
    } = input;
    let output = Command::new("curl")
        .args(["--silent", "--fail", "--location", "--globoff"])
        .args(["--proto", "=https", "--max-filesize", "8M"])
        .args(["--connect-timeout", "5", "--max-time", "20", "--url"])
        .arg(format!(
            "https://api.github.com/repos/{owner}/{repo}/commits/{branch}?per_page=1"
        ))
        .stdin(Stdio::null())
        .output()
        .map_err(|error| Failure::Told(error.to_string()))?;
    match output.status.code() {
        Some(0) => newest(&output.stdout).ok_or(Failure::Unanswered),
        Some(code) if UNREACHABLE.contains(&code) => Err(Failure::Offline),
        _ => Err(Failure::Unanswered),
    }
}

fn newest(answer: &[u8]) -> Option<Published> {
    let answer: Value = serde_json::from_slice(answer).ok()?;
    let date = answer.pointer("/commit/committer/date")?.as_str()?;
    Some(Published {
        rev: answer.get("sha")?.as_str()?.to_owned(),
        date: date.get(..10)?.to_owned(),
    })
}

pub(super) fn channel_name(version: &str, suffix: &str) -> String {
    match suffix.trim().starts_with("pre") {
        true => "nixos-unstable".to_owned(),
        false => format!("nixos-{}", version.trim()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_gives_the_branches_it_follows_and_names_the_ones_it_cannot_check() {
        let lock = r#"{"nodes": {
            "malaysia": {"inputs": {"nixpkgs": ["nixpkgs"]},
                "locked": {"lastModified": 1, "narHash": "sha256-a", "owner": "ES-MRT", "repo": "malaysia", "rev": "aaa", "type": "github"},
                "original": {"owner": "ES-MRT", "ref": "the-culling-branch", "repo": "malaysia", "type": "github"}},
            "nixpkgs_2": {
                "locked": {"owner": "NixOS", "repo": "nixpkgs", "rev": "bbb", "type": "github"},
                "original": {"id": "nixpkgs", "type": "indirect"}},
            "pinned": {
                "locked": {"owner": "a", "repo": "b", "rev": "ccc", "type": "github"},
                "original": {"owner": "a", "repo": "b", "rev": "ccc", "type": "github"}},
            "odd": {
                "locked": {"owner": "a", "repo": "b", "rev": "ddd", "type": "github"},
                "original": {"owner": "a", "repo": "b", "ref": "x?y=z", "type": "github"}},
            "local": {
                "locked": {"path": "/etc/hardware", "type": "path"},
                "original": {"path": "/etc/hardware", "type": "path"}},
            "root": {"inputs": {"malaysia": "malaysia", "nixpkgs": "nixpkgs_2", "pinned": "pinned", "odd": "odd", "local": "local", "same": ["malaysia", "nixpkgs"]}}
        }, "root": "root", "version": 7}"#;
        let inputs = of_lock(lock).unwrap();
        let input = |name: &str, owner: &str, branch: &str, rev: &str| Input {
            name: name.into(),
            owner: owner.into(),
            repo: name.into(),
            branch: branch.into(),
            rev: rev.into(),
        };
        assert_eq!(
            inputs.followed,
            [
                input("malaysia", "ES-MRT", "the-culling-branch", "aaa"),
                input("nixpkgs", "NixOS", "nixpkgs-unstable", "bbb"),
            ]
        );
        assert_eq!(inputs.unknown, ["local", "odd"]);
    }

    #[test]
    fn a_channel_is_unstable_when_its_version_is_a_prerelease() {
        assert_eq!(
            channel_name("27.05\n", "pre1151249.cdaea047fcab"),
            "nixos-unstable"
        );
        assert_eq!(channel_name("26.11", ".4021.abcdef"), "nixos-26.11");
    }
}
