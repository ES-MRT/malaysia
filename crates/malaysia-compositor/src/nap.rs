use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use smithay::reexports::wayland_server::{DisplayHandle, Resource};
use zbus::blocking::Connection;
use zbus::blocking::fdo::DBusProxy;
use zbus::zvariant::Value;

use crate::windows::frame::Window;

const IDLE_WEIGHT: u64 = 0;
const DEFAULT_WEIGHT: u64 = u64::MAX;
const RECLAIM_AFTER: Duration = Duration::from_secs(30);
const RECLAIM_STEP: u64 = 32 << 20;
const REPLY_TIMEOUT: Duration = Duration::from_secs(10);
const PLAYER_PREFIX: &str = "org.mpris.MediaPlayer2.";

#[derive(Clone, Default, PartialEq)]
struct Pids {
    hidden: Vec<i32>,
    shown: Vec<i32>,
}

pub struct Nap {
    changes: Sender<Pids>,
    sent: Pids,
}

struct Reclaim {
    at: Instant,
    left: u64,
}

impl Nap {
    pub fn update<'a>(
        &mut self,
        display: &DisplayHandle,
        hidden: impl Iterator<Item = &'a Window>,
        shown: impl Iterator<Item = &'a Window>,
    ) {
        let pid = |window: &Window| {
            let client = window.toplevel()?.wl_surface().client()?;
            Some(client.get_credentials(display).ok()?.pid)
        };
        let pids = Pids {
            hidden: hidden.filter_map(pid).collect(),
            shown: shown.filter_map(pid).collect(),
        };
        if self.sent != pids {
            self.sent = pids.clone();
            let _ = self.changes.send(pids);
        }
    }
}

pub fn spawn() -> Nap {
    let (changes, wanted) = channel();
    std::thread::spawn(move || {
        let mut asleep = HashMap::new();
        loop {
            let due = asleep
                .values()
                .filter(|reclaim: &&Reclaim| reclaim.left > 0)
                .map(|reclaim| reclaim.at)
                .min();
            let change = match due {
                Some(at) => wanted.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => wanted.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match change {
                Ok(pids) => {
                    if let Err(error) = settle(&pids, &mut asleep) {
                        tracing::warn!(%error, "hidden apps keep their usual share of the processor");
                    }
                }
                Err(RecvTimeoutError::Timeout) => reclaim_due(&mut asleep),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    Nap {
        changes,
        sent: Pids::default(),
    }
}

fn settle(pids: &Pids, asleep: &mut HashMap<String, Reclaim>) -> zbus::Result<()> {
    let shown: HashSet<String> = pids.shown.iter().filter_map(cgroup_of).collect();
    let mut hidden: HashSet<String> = pids.hidden.iter().filter_map(cgroup_of).collect();
    hidden.retain(|cgroup| !shown.contains(cgroup));
    if hidden.len() == asleep.len() && hidden.iter().all(|cgroup| asleep.contains_key(cgroup)) {
        return Ok(());
    }
    let bus = zbus::blocking::connection::Builder::session()?
        .method_timeout(REPLY_TIMEOUT)
        .build()?;
    for (cgroup, _) in asleep.extract_if(|cgroup, _| !hidden.contains(cgroup)) {
        if let Err(error) = set_weight(&bus, &cgroup, DEFAULT_WEIGHT) {
            tracing::debug!(%error, cgroup, "the app ended while it was hidden");
        }
    }
    hidden.retain(|cgroup| !asleep.contains_key(cgroup));
    let playing = playing(&bus)?;
    for cgroup in hidden
        .into_iter()
        .filter(|cgroup| !playing.contains(cgroup))
    {
        set_weight(&bus, &cgroup, IDLE_WEIGHT)?;
        tracing::info!(cgroup, "hidden app naps");
        let reclaim = Reclaim {
            at: Instant::now() + RECLAIM_AFTER,
            left: memory(&cgroup),
        };
        asleep.insert(cgroup, reclaim);
    }
    Ok(())
}

fn set_weight(bus: &Connection, cgroup: &str, weight: u64) -> zbus::Result<()> {
    let unit = cgroup.rsplit('/').next().unwrap_or_default();
    bus.call_method(
        Some("org.freedesktop.systemd1"),
        "/org/freedesktop/systemd1",
        Some("org.freedesktop.systemd1.Manager"),
        "SetUnitProperties",
        &(unit, true, [("CPUWeight", Value::from(weight))].as_slice()),
    )
    .map(drop)
}

fn playing(bus: &Connection) -> zbus::Result<HashSet<String>> {
    let dbus = DBusProxy::new(bus)?;
    let names = dbus.list_names()?;
    let players = names.iter().filter(|name| name.starts_with(PLAYER_PREFIX));
    Ok(players
        .filter_map(|name| {
            let reply = bus
                .call_method(
                    Some(name.as_str()),
                    "/org/mpris/MediaPlayer2",
                    Some("org.freedesktop.DBus.Properties"),
                    "Get",
                    &("org.mpris.MediaPlayer2.Player", "PlaybackStatus"),
                )
                .ok()?;
            let body = reply.body();
            let status: Value = body.deserialize().ok()?;
            if status != Value::from("Playing") {
                return None;
            }
            let pid = dbus
                .get_connection_unix_process_id(name.inner().clone())
                .ok()?;
            cgroup_of(&(pid as i32))
        })
        .collect())
}

fn reclaim_due(asleep: &mut HashMap<String, Reclaim>) {
    let now = Instant::now();
    for (cgroup, reclaim) in asleep
        .iter_mut()
        .filter(|(_, reclaim)| reclaim.left > 0 && reclaim.at <= now)
    {
        let step = reclaim.left.min(RECLAIM_STEP);
        let freed = std::fs::OpenOptions::new()
            .write(true)
            .open(format!("/sys/fs/cgroup/{cgroup}/memory.reclaim"))
            .and_then(|mut file| file.write_all(step.to_string().as_bytes()));
        reclaim.left = match freed {
            Ok(()) => reclaim.left - step,
            Err(_) => 0,
        };
        if reclaim.left == 0 {
            tracing::info!(
                cgroup,
                bytes = memory(cgroup),
                "hidden app gave its idle memory back"
            );
        }
    }
}

fn memory(cgroup: &str) -> u64 {
    std::fs::read_to_string(format!("/sys/fs/cgroup/{cgroup}/memory.current"))
        .ok()
        .and_then(|bytes| bytes.trim().parse().ok())
        .unwrap_or(0)
}

fn cgroup_of(pid: &i32) -> Option<String> {
    app_cgroup(&std::fs::read_to_string(format!("/proc/{pid}/cgroup")).ok()?).map(str::to_owned)
}

fn app_cgroup(cgroups: &str) -> Option<&str> {
    let path = cgroups.lines().find_map(|line| line.strip_prefix("0::/"))?;
    let mut end = 0;
    for part in path.split('/') {
        end += part.len();
        let app = part.starts_with("app-") || part.starts_with("dbus-:");
        if app && (part.ends_with(".scope") || part.ends_with(".service")) {
            return Some(&path[..end]);
        }
        end += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_unit_of_an_app_naps_never_the_session_or_the_shell() {
        let user = "user.slice/user-1000.slice/user@1000.service";
        let app = format!("{user}/app.slice/app-malaysia-foot-42.scope");
        let activated = format!("{user}/app.slice/dbus-:1.2-org.gnome.TextEditor@0.service");
        for unit in [&app, &activated] {
            assert_eq!(app_cgroup(&format!("0::/{unit}\n")), Some(unit.as_str()));
            assert_eq!(
                app_cgroup(&format!("0::/{unit}/tab\n")),
                Some(unit.as_str())
            );
        }
        for unit in [
            "user.slice/user-1000.slice/session-2.scope".to_owned(),
            format!("{user}/app.slice/malaysia-shell@dock.service"),
            format!("{user}/app.slice/dbus.service"),
            format!("{user}/app.slice"),
        ] {
            assert_eq!(app_cgroup(&format!("0::/{unit}\n")), None);
        }
    }
}
