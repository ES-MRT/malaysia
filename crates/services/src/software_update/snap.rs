use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::Value;

use super::{Blocked, Failure, Update};

const SOCKET: &str = "/run/snapd.socket";
const REFRESH: &str = r#"{"action": "refresh"}"#;
const HOLD: &str = r#"{"action": "hold", "hold-level": "auto-refresh", "time": "forever"}"#;
const UNHOLD: &str = r#"{"action": "unhold"}"#;
const DAEMON_AWAY: i32 = 7;
const POLL: Duration = Duration::from_millis(500);
const MOST_SILENT_POLLS: u32 = 120;

fn ask(path: &str, change: Option<&str>) -> Result<Value, Failure> {
    let mut curl = Command::new("curl");
    curl.args(["--silent", "--show-error", "--unix-socket", SOCKET])
        .args(["--max-filesize", "32M", "--connect-timeout", "5"]);
    match change {
        Some(change) => curl.args(["--header", "X-Allow-Interaction: true"]).args([
            "--header",
            "Content-Type: application/json",
            "--data",
            change,
        ]),
        None => curl.args(["--max-time", "60"]),
    };
    let output = curl
        .arg("--url")
        .arg(format!("http://localhost{path}"))
        .stdin(Stdio::null())
        .output()
        .map_err(super::told)?;
    match output.status.code() {
        Some(0) => serde_json::from_slice(&output.stdout).map_err(|_| Failure::Unanswered),
        Some(DAEMON_AWAY) => Err(Failure::Unanswered),
        _ => Err(Failure::Told(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        )),
    }
}

fn result(answer: &Value) -> Result<&Value, Failure> {
    let result = &answer["result"];
    if answer["type"] != "error" {
        return Ok(result);
    }
    Err(match result["kind"].as_str() {
        Some("auth-cancelled" | "login-required") => Failure::NotAuthorized,
        Some("network-timeout" | "dns-failure") => Failure::Offline,
        _ => Failure::Told(result["message"].as_str().unwrap_or_default().to_owned()),
    })
}

pub(super) fn updates_itself() -> Option<bool> {
    if !Path::new(SOCKET).exists() {
        return None;
    }
    let answer = ask("/v2/system-info", None).ok()?;
    let system = result(&answer).ok()?;
    Some(!lasts(&system["refresh"]["hold"], &today()))
}

pub(super) fn updates() -> Result<Vec<Update>, Failure> {
    let pending = ask("/v2/find?select=refresh", None)?;
    let installed = ask("/v2/snaps", None)?;
    Ok(listed(result(&pending)?, result(&installed)?, &today()))
}

fn today() -> String {
    let (year, month, day) = ctappearance::civil::date(super::now().div_euclid(24 * 60 * 60));
    format!("{year:04}-{month:02}-{day:02}")
}

fn lasts(until: &Value, today: &str) -> bool {
    until
        .as_str()
        .and_then(|until| until.get(..10))
        .is_some_and(|until| until >= today)
}

fn listed(pending: &Value, installed: &Value, today: &str) -> Vec<Update> {
    let snaps = |answer: &Value| answer.as_array().cloned().unwrap_or_default();
    let installed: HashMap<String, Value> = snaps(installed)
        .into_iter()
        .filter_map(|snap| Some((snap["name"].as_str()?.to_owned(), snap)))
        .collect();
    let text = |value: &Value| {
        value
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    snaps(pending)
        .iter()
        .filter_map(|snap| {
            let name = text(&snap["name"])?;
            let own = installed.get(&name).unwrap_or(&Value::Null);
            let desktop_file = own["apps"].as_array().and_then(|apps| {
                apps.iter()
                    .find_map(|app| app["desktop-file"].as_str())
                    .and_then(|file| Path::new(file).file_stem()?.to_str())
            });
            let blocked = if own["refresh-inhibit"].is_object() {
                Some(Blocked::Running)
            } else if lasts(&own["hold"], today) || lasts(&own["gating-hold"], today) {
                Some(Blocked::Held)
            } else {
                None
            };
            Some(Update {
                id: desktop_file.unwrap_or(&name).to_owned(),
                name: text(&own["title"])
                    .or_else(|| text(&snap["title"]))
                    .unwrap_or_else(|| name.clone()),
                version: text(&snap["version"]).unwrap_or_default(),
                bytes: snap["download-size"].as_u64().unwrap_or_default(),
                blocked,
            })
        })
        .collect()
}

pub(super) fn update_all() -> Result<(), Failure> {
    ask_and_wait(REFRESH)
}

pub(super) fn update_themselves(wanted: bool) -> Result<(), Failure> {
    ask_and_wait(match wanted {
        true => UNHOLD,
        false => HOLD,
    })
}

fn ask_and_wait(change: &str) -> Result<(), Failure> {
    let started = ask("/v2/snaps", Some(change))?;
    result(&started)?;
    let Some(change) = started["change"]
        .as_str()
        .filter(|change| change.bytes().all(|digit| digit.is_ascii_digit()))
    else {
        return Err(Failure::Unanswered);
    };
    let mut silent = 0;
    loop {
        std::thread::sleep(POLL);
        match ask(&format!("/v2/changes/{change}"), None) {
            Ok(answer) => {
                silent = 0;
                if let Some(ended) = ended(result(&answer)?) {
                    return ended;
                }
            }
            Err(failure) if silent >= MOST_SILENT_POLLS => return Err(failure),
            Err(_) => silent += 1,
        }
    }
}

fn ended(change: &Value) -> Option<Result<(), Failure>> {
    if change["ready"] != true {
        return None;
    }
    Some(match change["err"].as_str() {
        Some(error) if !error.is_empty() => Err(Failure::Told(error.to_owned())),
        _ => Ok(()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(answer: &str) -> Value {
        serde_json::from_str(answer).unwrap()
    }

    #[test]
    fn a_snap_that_is_held_or_running_says_so_and_takes_the_id_of_its_desktop_file() {
        let pending = read(
            r#"{"type": "sync", "status-code": 200, "status": "OK", "result": [
                {"id": "a", "name": "firefox", "title": "firefox", "summary": "", "version": "147.0-1", "download-size": 262144000, "type": "app"},
                {"id": "b", "name": "core24", "summary": "", "version": "20261201", "download-size": 69000000, "type": "base"},
                {"id": "c", "name": "code", "title": "code", "summary": "", "version": "2.1", "download-size": 1, "type": "app"},
                {"id": "d", "name": "vlc", "title": "VLC", "summary": "", "version": "4.0", "type": "app"}],
                "sources": ["store"]}"#,
        );
        let installed = read(
            r#"{"type": "sync", "status-code": 200, "status": "OK", "result": [
                {"name": "firefox", "title": "Firefox", "version": "146.0-1", "apps": [
                    {"snap": "firefox", "name": "geckodriver"},
                    {"snap": "firefox", "name": "firefox", "desktop-file": "/var/lib/snapd/desktop/applications/firefox_firefox.desktop"}],
                    "refresh-inhibit": {"proceed-time": "2027-01-08T10:00:00Z"}},
                {"name": "core24", "version": "20261101"},
                {"name": "code", "title": "code", "version": "2.0", "hold": "2117-01-01T00:00:00Z"},
                {"name": "vlc", "title": "VLC", "version": "3.0", "hold": "2026-12-01T00:00:00Z"}]}"#,
        );
        let update = |id: &str, name: &str, version: &str, bytes, blocked| Update {
            id: id.into(),
            name: name.into(),
            version: version.into(),
            bytes,
            blocked,
        };
        assert_eq!(
            listed(
                result(&pending).unwrap(),
                result(&installed).unwrap(),
                "2026-12-26"
            ),
            [
                update(
                    "firefox_firefox",
                    "Firefox",
                    "147.0-1",
                    262_144_000,
                    Some(Blocked::Running)
                ),
                update("core24", "core24", "20261201", 69_000_000, None),
                update("code", "code", "2.1", 1, Some(Blocked::Held)),
                update("vlc", "VLC", "4.0", 0, None),
            ]
        );
    }

    #[test]
    fn a_refusal_is_told_apart_from_a_missing_network_and_from_snapds_own_words() {
        let error = |kind: &str| {
            let answer = read(&format!(
                r#"{{"type": "error", "status-code": 400, "status": "Bad Request", "result": {{"message": "snap \"vlc\" has running apps (vlc), pids: 41", "kind": "{kind}"}}}}"#
            ));
            result(&answer).unwrap_err()
        };
        assert_eq!(error("auth-cancelled"), Failure::NotAuthorized);
        assert_eq!(error("dns-failure"), Failure::Offline);
        assert_eq!(
            error(""),
            Failure::Told("snap \"vlc\" has running apps (vlc), pids: 41".into())
        );
    }

    #[test]
    fn a_change_ends_when_it_is_ready_and_fails_with_its_error() {
        let doing =
            read(r#"{"id": "7", "kind": "refresh-snap", "status": "Doing", "ready": false}"#);
        let done = read(r#"{"id": "7", "kind": "refresh-snap", "status": "Done", "ready": true}"#);
        let failed = read(
            r#"{"id": "7", "status": "Error", "ready": true, "err": "cannot perform the following tasks:\n- Download snap"}"#,
        );
        assert_eq!(ended(&doing), None);
        assert_eq!(ended(&done), Some(Ok(())));
        assert!(matches!(ended(&failed), Some(Err(Failure::Told(_)))));
    }
}
