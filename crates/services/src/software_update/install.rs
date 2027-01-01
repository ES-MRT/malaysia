use std::path::{Path, PathBuf};

use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{MatchRule, Message};

use super::{Failure, PROFILE};
use crate::bus::{call_authorized, get, properties};
use crate::firewall::{MANAGER, SYSTEMD, SYSTEMD_PATH};

const UNIT: &str = "malaysia-software-update.service";
const TONIGHT: &str = "malaysia-software-update-tonight.service";
const TIMER: &str = "malaysia-software-update-tonight.timer";
const NIGHT: &str = "*-*-* 02,03:00/30";
const WAIT_FOR_NIGHT: &str = include_str!("wait-for-night.sh");
const INSTALLED: &str = "MALAYSIA_INSTALLED_SYSTEM=";
const SERVICE: &str = "org.freedesktop.systemd1.Service";
const LOG: &str = "/run/malaysia-software-update.log";
const TOLD_LINES: usize = 6;
const TOOLS: &str = "/run/current-system/sw/bin";
const CHANNELS: &str = "/nix/var/nix/profiles/per-user/root/channels";
const NOT_ALLOWED: [&str; 2] = [
    "org.freedesktop.DBus.Error.AccessDenied",
    "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired",
];

pub(super) type Commands = Vec<Vec<String>>;
type Exec = Vec<(String, Vec<String>, Vec<String>)>;
type Unit = Vec<(&'static str, Value<'static>)>;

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

pub(super) fn as_me(command: Vec<String>) -> Vec<String> {
    let (user, group) = unsafe { (libc::getuid(), libc::getgid()) };
    let (user, group) = (format!("--reuid={user}"), format!("--regid={group}"));
    let mut words = self::command(&[&tool("setpriv"), &user, &group, "--clear-groups"]);
    words.extend(command);
    words
}

fn loaded(unit: &str) -> Option<OwnedObjectPath> {
    crate::bus::system()
        .ok()?
        .call_method(
            Some(SYSTEMD),
            SYSTEMD_PATH,
            Some(MANAGER),
            "GetUnit",
            &(unit,),
        )
        .ok()?
        .body()
        .deserialize()
        .ok()
}

pub(super) fn running() -> bool {
    loaded(UNIT).is_some()
}

fn night<T: TryFrom<OwnedValue>>(interface: &str, property: &str) -> Option<T> {
    let bus = crate::bus::system().ok()?;
    let night = properties(&bus, SYSTEMD, &loaded(TONIGHT)?, interface).ok()?;
    get(&night, property)
}

pub(super) fn waits_for_night_over() -> Option<PathBuf> {
    loaded(TIMER)?;
    let environment: Vec<String> = night(SERVICE, "Environment").unwrap_or_default();
    let installed = environment
        .iter()
        .find_map(|variable| variable.strip_prefix(INSTALLED));
    Some(installed.unwrap_or_default().into())
}

fn then_restart(mut commands: Commands) -> Commands {
    commands.push(command(&[&tool("systemctl"), "stop", TIMER]));
    commands.push(command(&[
        &tool("systemctl"),
        "--check-inhibitors=yes",
        "reboot",
    ]));
    commands
}

pub(super) fn tonight(installed: &Path, commands: Commands) -> Result<(), Failure> {
    let mut service = unit(then_restart(commands));
    let wait = command(&["/bin/sh", "-c", WAIT_FOR_NIGHT, TONIGHT, PROFILE, TIMER]);
    service.push(("ExecConditionEx", exec(vec![wait]).into()));
    let installed = format!("{INSTALLED}{}", installed.display());
    service.push(("Environment", vec![installed].into()));
    service.push((
        "Conditions",
        vec![("ConditionACPower", false, false, "true")].into(),
    ));
    let timer: Unit = vec![
        ("Description", "Software Update tonight".into()),
        ("TimersCalendar", vec![("OnCalendar", NIGHT)].into()),
        ("WakeSystem", true.into()),
    ];
    let bus = Connection::system().map_err(refused)?;
    call_authorized::<_, OwnedObjectPath>(
        &bus,
        SYSTEMD,
        SYSTEMD_PATH,
        MANAGER,
        "StartTransientUnit",
        &(TIMER, "fail", timer, vec![(TONIGHT, service)]),
    )
    .map(drop)
    .map_err(refused)
}

pub(super) fn not_tonight() -> Result<(), Failure> {
    if loaded(TIMER).is_none() {
        return Ok(());
    }
    let bus = Connection::system().map_err(refused)?;
    call_authorized::<_, OwnedObjectPath>(
        &bus,
        SYSTEMD,
        SYSTEMD_PATH,
        MANAGER,
        "StopUnit",
        &(TIMER, "replace"),
    )
    .map(drop)
    .map_err(refused)
}

fn refused(error: zbus::Error) -> Failure {
    match &error {
        zbus::Error::MethodError(name, ..) if NOT_ALLOWED.contains(&name.as_str()) => {
            Failure::NotAuthorized
        }
        _ => Failure::Told(error.to_string()),
    }
}

pub(super) fn run(commands: Commands) -> Result<(), Failure> {
    let finished = Connection::system()
        .and_then(|bus| watch(&bus, commands))
        .map_err(refused)?;
    match finished {
        true => Ok(()),
        false => Err(Failure::Told(last_lines(
            &std::fs::read_to_string(LOG).unwrap_or_default(),
        ))),
    }
}

fn last_lines(log: &str) -> String {
    let lines: Vec<&str> = log.lines().filter(|line| !line.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(TOLD_LINES)..].join("\n")
}

fn exec(commands: Commands) -> Exec {
    commands
        .into_iter()
        .map(|words| (words[0].clone(), words, vec!["no-env-expand".to_owned()]))
        .collect()
}

fn unit(commands: Commands) -> Unit {
    let environment = vec![
        "HOME=/root".to_owned(),
        "LC_ALL=C.UTF-8".to_owned(),
        format!("PATH=/run/wrappers/bin:{TOOLS}:/usr/sbin:/usr/bin:/sbin:/bin"),
        format!(
            "NIX_PATH=nixpkgs={CHANNELS}/nixos:nixos-config=/etc/nixos/configuration.nix:{CHANNELS}"
        ),
    ];
    vec![
        ("Description", "Software Update".into()),
        ("Type", "oneshot".into()),
        ("CollectMode", "inactive-or-failed".into()),
        ("Environment", environment.into()),
        ("StandardOutputFileToTruncate", LOG.into()),
        ("ExecStartEx", exec(commands).into()),
    ]
}

fn watch(bus: &Connection, commands: Commands) -> zbus::Result<bool> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SYSTEMD)?
        .interface(MANAGER)?
        .member("JobRemoved")?
        .build();
    let ended = MessageIterator::for_match_rule(rule, bus, None)?;
    bus.call_method(Some(SYSTEMD), SYSTEMD_PATH, Some(MANAGER), "Subscribe", &())?;
    let auxiliary: Vec<(&str, Unit)> = Vec::new();
    let job: OwnedObjectPath = call_authorized(
        bus,
        SYSTEMD,
        SYSTEMD_PATH,
        MANAGER,
        "StartTransientUnit",
        &(UNIT, "fail", unit(commands), auxiliary),
    )?;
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
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    use super::*;

    #[test]
    fn the_night_comes_locked_from_two_to_four_and_is_cancelled_if_the_system_changed() {
        let tools = std::env::temp_dir().join(format!("malaysia-night-{}", std::process::id()));
        std::fs::create_dir_all(&tools).unwrap();
        let cancelled = tools.join("cancelled");
        for (name, answer) in [
            ("date", "echo $HOUR"),
            ("readlink", "echo $SYSTEM"),
            ("systemctl", "echo $* > $CANCELLED"),
            (
                "loginctl",
                "case $1 in list-sessions) printf ' c1 120 gdm\\n 2 1000 ana\\n' ;; \
                 *) [ $2 = 2 ] && printf 'Class=user\\nLockedHint=%s\\n' $LOCKED || \
                 printf 'Class=greeter\\nLockedHint=no\\n' ;; esac",
            ),
        ] {
            let file = tools.join(name);
            std::fs::write(&file, format!("#!/bin/sh\n{answer}\n")).unwrap();
            std::fs::set_permissions(&file, PermissionsExt::from_mode(0o755)).unwrap();
        }
        let comes = |system: &str, hour: &str, locked: &str| {
            let came = Command::new("/bin/sh")
                .args(["-c", WAIT_FOR_NIGHT, "night", "profile", "night.timer"])
                .env("PATH", &tools)
                .env(INSTALLED.trim_end_matches('='), "old")
                .env("CANCELLED", &cancelled)
                .envs([("SYSTEM", system), ("HOUR", hour), ("LOCKED", locked)])
                .status()
                .unwrap()
                .success();
            (came, std::fs::read_to_string(&cancelled).ok())
        };
        assert_eq!(comes("old", "02", "yes"), (true, None));
        assert_eq!(comes("old", "03", "yes"), (true, None));
        assert_eq!(comes("old", "02", "no"), (false, None));
        assert_eq!(comes("old", "08", "yes"), (false, None));
        assert_eq!(comes("old", "01", "yes"), (false, None));
        let cancel = Some("stop night.timer\n".to_owned());
        assert_eq!(comes("new", "02", "yes"), (false, cancel));
        std::fs::remove_dir_all(&tools).unwrap();
    }

    #[test]
    fn a_night_whose_install_fails_keeps_its_timer_and_tries_again() {
        let commands = then_restart(vec![command(&["install", "boot"])]);
        let words: Vec<String> = commands.iter().map(|words| words[1..].join(" ")).collect();
        assert_eq!(
            words,
            [
                "boot",
                "stop malaysia-software-update-tonight.timer",
                "--check-inhibitors=yes reboot"
            ]
        );
    }

    #[test]
    fn a_failed_install_tells_its_last_lines_and_not_the_whole_log() {
        let log = "unpacking 1\nunpacking 2\n\nunpacking 3\nunpacking 4\nunpacking 5\n\
                   error: 1\nerror: 2\n\n";
        assert_eq!(
            last_lines(log),
            "unpacking 2\nunpacking 3\nunpacking 4\nunpacking 5\nerror: 1\nerror: 2"
        );
        assert_eq!(last_lines("error: 1\n"), "error: 1");
        assert_eq!(last_lines(""), "");
    }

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
