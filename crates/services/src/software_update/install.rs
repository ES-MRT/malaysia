use std::path::Path;

use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::{OwnedObjectPath, Value};
use zbus::{MatchRule, Message};

use super::{Failure, PROFILE};
use crate::bus::call_authorized;
use crate::firewall::{MANAGER, SYSTEMD, SYSTEMD_PATH};

const UNIT: &str = "malaysia-software-update.service";
const LOG: &str = "/run/malaysia-software-update.log";
const TOOLS: &str = "/run/current-system/sw/bin";
const CHANNELS: &str = "/nix/var/nix/profiles/per-user/root/channels";
const NOT_ALLOWED: [&str; 2] = [
    "org.freedesktop.DBus.Error.AccessDenied",
    "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired",
];

pub(super) type Commands = Vec<Vec<String>>;
type Exec = Vec<(String, Vec<String>, Vec<String>)>;

fn tool(name: &str) -> String {
    format!("{TOOLS}/{name}")
}

pub(super) fn command(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

pub(super) fn prepared(system: &Path, lock: Option<(&Path, &Path)>) -> Commands {
    let system = system.to_string_lossy();
    let rebuild = format!("{system}/sw/bin/nixos-rebuild");
    let mut commands = vec![command(&[&rebuild, "boot", "--store-path", &system])];
    if let Some((from, to)) = lock {
        commands.push(command(&[
            &tool("cp"),
            "--no-preserve=mode,ownership",
            &from.to_string_lossy(),
            &to.to_string_lossy(),
        ]));
    }
    commands
}

pub(super) fn channel() -> Commands {
    vec![command(&[&tool("nixos-rebuild"), "boot", "--upgrade"])]
}

pub(super) fn generation(number: u32) -> Commands {
    vec![
        command(&[
            &tool("nix-env"),
            "--profile",
            PROFILE,
            "--switch-generation",
            &number.to_string(),
        ]),
        command(&[
            &format!("{PROFILE}-{number}-link/bin/switch-to-configuration"),
            "boot",
        ]),
    ]
}

pub(super) fn running() -> bool {
    crate::bus::system().is_ok_and(|bus| {
        bus.call_method(
            Some(SYSTEMD),
            SYSTEMD_PATH,
            Some(MANAGER),
            "GetUnit",
            &(UNIT,),
        )
        .is_ok()
    })
}

pub(super) fn run(commands: Commands, started: impl FnOnce()) -> Result<(), Failure> {
    let finished = Connection::system()
        .and_then(|bus| watch(&bus, commands, started))
        .map_err(|error| match &error {
            zbus::Error::MethodError(name, ..) if NOT_ALLOWED.contains(&name.as_str()) => {
                Failure::NotAuthorized
            }
            _ => Failure::Told(error.to_string()),
        })?;
    match finished {
        true => Ok(()),
        false => Err(Failure::Told(
            std::fs::read_to_string(LOG).unwrap_or_default(),
        )),
    }
}

fn watch(bus: &Connection, commands: Commands, started: impl FnOnce()) -> zbus::Result<bool> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SYSTEMD)?
        .interface(MANAGER)?
        .member("JobRemoved")?
        .build();
    let ended = MessageIterator::for_match_rule(rule, bus, None)?;
    bus.call_method(Some(SYSTEMD), SYSTEMD_PATH, Some(MANAGER), "Subscribe", &())?;
    let exec: Exec = commands
        .into_iter()
        .map(|words| (words[0].clone(), words, vec!["no-env-expand".to_owned()]))
        .collect();
    let environment = vec![
        "HOME=/root".to_owned(),
        format!("PATH=/run/wrappers/bin:{TOOLS}:/usr/sbin:/usr/bin:/sbin:/bin"),
        format!(
            "NIX_PATH=nixpkgs={CHANNELS}/nixos:nixos-config=/etc/nixos/configuration.nix:{CHANNELS}"
        ),
    ];
    let properties: Vec<(&str, Value)> = vec![
        ("Description", "Software Update".into()),
        ("Type", "oneshot".into()),
        ("CollectMode", "inactive-or-failed".into()),
        ("Environment", environment.into()),
        ("StandardOutputFileToTruncate", LOG.into()),
        ("ExecStartEx", exec.into()),
    ];
    let auxiliary: Vec<(&str, Vec<(&str, Value)>)> = Vec::new();
    let job: OwnedObjectPath = call_authorized(
        bus,
        SYSTEMD,
        SYSTEMD_PATH,
        MANAGER,
        "StartTransientUnit",
        &(UNIT, "fail", properties, auxiliary),
    )?;
    started();
    let result = |message: Message| {
        let (_, path, _, result): (u32, OwnedObjectPath, String, String) =
            message.body().deserialize().ok()?;
        (path == job).then(|| result == "done")
    };
    ended
        .filter_map(Result::ok)
        .find_map(result)
        .ok_or(zbus::Error::InvalidReply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_runs_only_what_was_shown_and_then_keeps_its_lock() {
        let lock = (
            Path::new("/nix/store/a-flake.lock"),
            Path::new("/etc/nixos/flake.lock"),
        );
        assert_eq!(
            prepared(Path::new("/nix/store/b-nixos-system"), Some(lock)),
            [
                vec![
                    "/nix/store/b-nixos-system/sw/bin/nixos-rebuild",
                    "boot",
                    "--store-path",
                    "/nix/store/b-nixos-system"
                ],
                vec![
                    "/run/current-system/sw/bin/cp",
                    "--no-preserve=mode,ownership",
                    "/nix/store/a-flake.lock",
                    "/etc/nixos/flake.lock"
                ],
            ]
        );
    }
}
