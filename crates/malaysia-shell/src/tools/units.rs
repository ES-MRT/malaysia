use std::collections::BTreeMap;
use std::process::Command;

use cursetools::bus::{Properties, call_authorized, get, system};
use malaysia_tools::text;
use serde_json::{Value, json};
use zbus::blocking::Connection;
use zbus::zvariant::OwnedObjectPath;

use super::told;
use crate::menubar::bus::session;

const SYSTEMD: &str = "org.freedesktop.systemd1";
const SYSTEMD_PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const UNIT: &str = "org.freedesktop.systemd1.Unit";
const SERVICE: &str = "org.freedesktop.systemd1.Service";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const SERVICES: &[&str] = &["*.service"];
const DEFAULT_LINES: u64 = 20;
const MOST_LINES: u64 = 100;
const REFUSED: [&str; 21] = [
    "systemd-exit.service",
    "systemd-poweroff.service",
    "systemd-reboot.service",
    "systemd-halt.service",
    "systemd-kexec.service",
    "systemd-soft-reboot.service",
    "systemd-suspend.service",
    "systemd-hibernate.service",
    "systemd-hybrid-sleep.service",
    "systemd-suspend-then-hibernate.service",
    "systemd-logind.service",
    "systemd-user-sessions.service",
    "display-manager.service",
    "gdm.service",
    "sddm.service",
    "lightdm.service",
    "greetd.service",
    "dbus.service",
    "dbus-broker.service",
    "polkit.service",
    "haibarad.service",
];
const REFUSED_PREFIXES: [&str; 3] = ["user@", "user-runtime-dir@", "malaysia-"];

type Listed = (
    String,
    String,
    String,
    String,
    String,
    String,
    OwnedObjectPath,
    u32,
    String,
    OwnedObjectPath,
);
type Change = (String, String, String);

pub(super) fn called(tool: &str, arguments: &Value) -> Result<Value, String> {
    let scope = text(arguments, "scope")?;
    let bus = told(match scope {
        "user" => session(),
        "system" => system(),
        other => return Err(format!("scope must be user or system, not {other}")),
    })?;
    if tool == "list_services" {
        return services(&bus);
    }
    let service = unit_name(text(arguments, "service")?)?;
    let journal = match scope {
        "user" => "--user-unit=",
        _ => "--unit=",
    };
    if tool == "service_status" {
        let lines = arguments["lines"]
            .as_u64()
            .unwrap_or(DEFAULT_LINES)
            .min(MOST_LINES);
        return status(&bus, &service, Some((journal, lines)));
    }
    if refused(&service) {
        return Err(format!(
            "{service} keeps the session, the desktop or the computer running and is not changed here"
        ));
    }
    let files: &[&str] = &[&service];
    let job = |method| manage::<OwnedObjectPath>(&bus, method, &(&service, "replace")).map(drop);
    told(match tool {
        "start_service" => job("StartUnit"),
        "stop_service" => job("StopUnit"),
        "restart_service" => job("RestartUnit"),
        "enable_service" => {
            manage::<(bool, Vec<Change>)>(&bus, "EnableUnitFiles", &(files, false, false))
                .and_then(|_| manage::<()>(&bus, "Reload", &()))
        }
        "disable_service" => manage::<Vec<Change>>(&bus, "DisableUnitFiles", &(files, false))
            .and_then(|_| manage::<()>(&bus, "Reload", &())),
        other => return Err(format!("there is no tool named {other}")),
    })?;
    status(&bus, &service, None)
}

fn refused(service: &str) -> bool {
    REFUSED.contains(&service)
        || REFUSED_PREFIXES
            .iter()
            .any(|prefix| service.starts_with(prefix))
}

fn unit_name(given: &str) -> Result<String, String> {
    let name = match given.ends_with(".service") {
        true => given.to_owned(),
        false => format!("{given}.service"),
    };
    let allowed = name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b":_.\\@-".contains(&byte));
    match allowed && !name.starts_with('-') && !name.ends_with("@.service") {
        true => Ok(name),
        false => Err(format!("{given} is not a service's name")),
    }
}

fn manage<R>(
    bus: &Connection,
    method: &str,
    body: &(impl zbus::export::serde::Serialize + zbus::zvariant::DynamicType),
) -> zbus::Result<R>
where
    R: for<'d> zbus::zvariant::DynamicDeserialize<'d> + Default,
{
    call_authorized(bus, SYSTEMD, SYSTEMD_PATH, MANAGER, method, body)
}

fn services(bus: &Connection) -> Result<Value, String> {
    let empty: &[&str] = &[];
    let call = |method: &str| {
        bus.call_method(
            Some(SYSTEMD),
            SYSTEMD_PATH,
            Some(MANAGER),
            method,
            &(empty, SERVICES),
        )
    };
    let loaded: Vec<Listed> =
        told(call("ListUnitsByPatterns").and_then(|reply| reply.body().deserialize()))?;
    let files: Vec<(String, String)> =
        told(call("ListUnitFilesByPatterns").and_then(|reply| reply.body().deserialize()))?;
    let mut services = BTreeMap::new();
    for (path, enabled) in files {
        let Some(name) = path
            .rsplit('/')
            .next()
            .filter(|name| !name.ends_with("@.service"))
        else {
            continue;
        };
        services.insert(
            name.to_owned(),
            json!({"service": name, "description": "", "active": "inactive", "sub": "dead", "enabled": enabled}),
        );
    }
    for (name, description, _, active, sub, ..) in loaded {
        let entry = services
            .entry(name.clone())
            .or_insert_with(|| json!({"service": name, "enabled": ""}));
        entry["description"] = json!(description);
        entry["active"] = json!(active);
        entry["sub"] = json!(sub);
    }
    Ok(json!({"services": services.into_values().collect::<Vec<_>>()}))
}

fn all(bus: &Connection, path: &OwnedObjectPath, interface: &str) -> zbus::Result<Properties> {
    bus.call_method(
        Some(SYSTEMD),
        path,
        Some(PROPERTIES),
        "GetAll",
        &(interface,),
    )?
    .body()
    .deserialize()
}

fn status(bus: &Connection, service: &str, journal: Option<(&str, u64)>) -> Result<Value, String> {
    let path: OwnedObjectPath = told(
        bus.call_method(
            Some(SYSTEMD),
            SYSTEMD_PATH,
            Some(MANAGER),
            "LoadUnit",
            &(service,),
        )
        .and_then(|reply| reply.body().deserialize()),
    )?;
    let unit = told(all(bus, &path, UNIT))?;
    let process = all(bus, &path, SERVICE).unwrap_or_default();
    let read =
        |properties: &Properties, key: &str| get::<String>(properties, key).unwrap_or_default();
    let mut status = json!({
        "service": service,
        "description": read(&unit, "Description"),
        "loaded": read(&unit, "LoadState"),
        "active": read(&unit, "ActiveState"),
        "sub": read(&unit, "SubState"),
        "enabled": read(&unit, "UnitFileState"),
        "main_pid": get::<u32>(&process, "MainPID").unwrap_or_default(),
        "result": read(&process, "Result"),
    });
    if let Some((unit_flag, lines)) = journal {
        status["log"] = json!(log(unit_flag, service, lines));
    }
    Ok(status)
}

fn log(unit_flag: &str, service: &str, lines: u64) -> Vec<String> {
    let output = Command::new("journalctl")
        .args([
            &format!("{unit_flag}{service}"),
            &format!("--lines={lines}"),
            "--no-pager",
            "--quiet",
            "--output=short-iso",
        ])
        .env("LC_ALL", "C")
        .output();
    output.map_or_else(
        |_| Vec::new(),
        |output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::to_owned)
                .collect()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_service_name_gets_its_suffix_and_options_templates_and_other_characters_are_refused() {
        assert_eq!(unit_name("syncthing").as_deref(), Ok("syncthing.service"));
        assert_eq!(
            unit_name("getty@tty1.service").as_deref(),
            Ok("getty@tty1.service")
        );
        assert!(unit_name("--help").is_err());
        assert!(unit_name("getty@.service").is_err());
        assert!(unit_name("a b").is_err());
        assert!(unit_name("../x").is_err());
    }

    #[test]
    fn a_service_that_ends_the_session_or_the_computer_is_refused() {
        assert!(refused("systemd-exit.service"));
        assert!(refused("systemd-poweroff.service"));
        assert!(refused("user@1000.service"));
        assert!(!refused("syncthing.service"));
    }
}
