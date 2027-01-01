use std::path::{Path, PathBuf};

use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{MatchRule, Message};

use super::{Failure, PROFILE};
use crate::bus::{QUEUED, call_authorized, get, properties};
use crate::firewall::{MANAGER, SYSTEMD, SYSTEMD_PATH};

const UNIT: &str = "malaysia-software-update.service";
const TONIGHT: &str = "malaysia-software-update-tonight.service";
const TIMER: &str = "malaysia-software-update-tonight.timer";
const NIGHT: &str = "*-*-* 02,03:00/30";
const OR_GO_BACK: &str = include_str!("or-go-back.sh");
const WAIT_FOR_NIGHT: &str = include_str!("wait-for-night.sh");
const INSTALLED: &str = "MALAYSIA_INSTALLED_SYSTEM=";
const SERVICE: &str = "org.freedesktop.systemd1.Service";
const ANY_UNIT: &str = "org.freedesktop.systemd1.Unit";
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

fn or_go_back(words: &[&str]) -> Vec<String> {
    let script = ["/bin/sh", "-c", OR_GO_BACK, UNIT, PROFILE];
    command(&[&script, words].concat())
}

pub(super) fn prepared(system: &Path, lock: Option<(&Path, &Path)>) -> Commands {
    let system = system.to_string_lossy();
    let rebuild = format!("{system}/sw/bin/nixos-rebuild");
    let mut commands = vec![or_go_back(&[&rebuild, "boot", "--store-path", &system])];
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
    vec![or_go_back(&[&tool("nixos-rebuild"), "boot", "--upgrade"])]
}

pub(super) fn generation(number: u32) -> Commands {
    vec![or_go_back(&[
        "/bin/sh",
        "-c",
        r#"nix-env --profile "$0" --switch-generation "$1" && "$0-$1-link/bin/switch-to-configuration" boot"#,
        PROFILE,
        &number.to_string(),
    ])]
}

pub(super) fn as_me(command: Vec<String>) -> Vec<String> {
    let (user, group) = unsafe { (libc::getuid(), libc::getgid()) };
    let (user, group) = (format!("--reuid={user}"), format!("--regid={group}"));
    let mut words = self::command(&[&tool("setpriv"), &user, &group, "--init-groups"]);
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
    loaded(UNIT).is_some() || night_is("activating")
}

pub(super) fn pending() -> bool {
    running() || loaded(TONIGHT).is_some()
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

fn night_is(state: &str) -> bool {
    night::<String>(ANY_UNIT, "ActiveState").as_deref() == Some(state)
}

pub(super) fn failed_night() -> Option<String> {
    night_is("failed").then(end_of_log)
}

fn forget_failed_night(bus: &Connection) -> zbus::Result<()> {
    match failed_night() {
        Some(_) => call_authorized(
            bus,
            SYSTEMD,
            SYSTEMD_PATH,
            MANAGER,
            "ResetFailedUnit",
            &(TONIGHT,),
        ),
        None => Ok(()),
    }
}

fn only_once(commands: Commands) -> Exec {
    let systemctl = tool("systemctl");
    let cancel = command(&[&systemctl, "stop", TIMER]);
    let restart = command(&[&systemctl, "--check-inhibitors=yes", "reboot"]);
    let mut steps = exec([vec![cancel], commands, vec![restart]].concat());
    if let Some((.., restart)) = steps.last_mut() {
        restart.push("ignore-failure".to_owned());
    }
    steps
}

pub(super) fn tonight(installed: &Path, commands: Commands) -> Result<(), Failure> {
    let mut service = unit(only_once(commands));
    service.push(("CollectMode", "inactive".into()));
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
    forget_failed_night(&bus).map_err(refused)?;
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
        false => Err(Failure::Told(end_of_log())),
    }
}

fn end_of_log() -> String {
    last_lines(&std::fs::read_to_string(LOG).unwrap_or_default())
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

fn unit(steps: Exec) -> Unit {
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
        ("ExecStartEx", steps.into()),
    ]
}

fn watch(bus: &Connection, commands: Commands) -> zbus::Result<bool> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SYSTEMD)?
        .interface(MANAGER)?
        .member("JobRemoved")?
        .build();
    let ended = MessageIterator::for_match_rule(rule, bus, Some(QUEUED))?;
    bus.call_method(Some(SYSTEMD), SYSTEMD_PATH, Some(MANAGER), "Subscribe", &())?;
    forget_failed_night(bus)?;
    let auxiliary: Vec<(&str, Unit)> = Vec::new();
    let job: OwnedObjectPath = call_authorized(
        bus,
        SYSTEMD,
        SYSTEMD_PATH,
        MANAGER,
        "StartTransientUnit",
        &(UNIT, "fail", unit(exec(commands)), auxiliary),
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
    fn a_night_cancels_itself_before_installing_and_may_be_left_without_its_restart() {
        let steps = only_once(vec![command(&["install", "boot"])]);
        let steps: Vec<(String, bool)> = steps
            .iter()
            .map(|(_, words, flags)| (words[1..].join(" "), flags.len() > 1))
            .collect();
        assert_eq!(
            steps,
            [
                (format!("stop {TIMER}"), false),
                ("boot".to_owned(), false),
                ("--check-inhibitors=yes reboot".to_owned(), true),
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
    fn an_install_that_fails_goes_back_to_the_generation_it_found() {
        let folder = std::env::temp_dir().join(format!("malaysia-install-{}", std::process::id()));
        let (profile, menu) = (folder.join("system"), folder.join("menu"));
        let found = folder.join("system-7-link/bin");
        std::fs::create_dir_all(&found).unwrap();
        let program = |path: PathBuf, does: &str| {
            std::fs::write(&path, format!("#!/bin/sh\n{does}\n")).unwrap();
            std::fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
        };
        program(folder.join("nix-env"), "ln -sfn system-$4-link $2");
        program(
            found.join("switch-to-configuration"),
            &format!("echo 7 $1 > {}", menu.display()),
        );
        let path = format!("{}:{}", folder.display(), std::env::var("PATH").unwrap());
        let installs = |code: &str| {
            let _ = std::fs::remove_file(&profile);
            std::fs::write(&menu, "9").unwrap();
            std::os::unix::fs::symlink("system-7-link", &profile).unwrap();
            let installed = Command::new("/bin/sh")
                .args(["-c", OR_GO_BACK, "install"])
                .arg(&profile)
                .args(["/bin/sh", "-c", "ln -sfn system-9-link $0; exit $1"])
                .arg(&profile)
                .arg(code)
                .env("PATH", &path)
                .status()
                .unwrap()
                .success();
            (
                installed,
                std::fs::read_link(&profile).unwrap(),
                std::fs::read_to_string(&menu).unwrap(),
            )
        };
        assert_eq!(installs("0"), (true, "system-9-link".into(), "9".into()));
        assert_eq!(
            installs("4"),
            (false, "system-7-link".into(), "7 boot\n".into())
        );
        std::fs::remove_dir_all(&folder).unwrap();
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
                    "/bin/sh",
                    "-c",
                    OR_GO_BACK,
                    UNIT,
                    PROFILE,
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
