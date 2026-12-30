use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::calloop::channel::{self, Event};
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::{OwnedFd, OwnedObjectPath, OwnedValue};
use zbus::{MatchRule, Message};

use crate::state::State;

const LOGIND: &str = "org.freedesktop.login1";
const MANAGER_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";
const SOUND_CARDS: &str = "/proc/asound";
const LOCK_BEFORE_SLEEP: Duration = Duration::from_secs(4);

pub enum Request {
    Lock,
    Unlock,
    Sleep(mpsc::Sender<()>),
    Woke,
}

pub struct Logind {
    connection: Connection,
    session: OwnedObjectPath,
    _lid_and_sleep_key: Option<OwnedFd>,
}

fn suspend(connection: &Connection) {
    let sent = Message::method_call(MANAGER_PATH, "Suspend")
        .and_then(|message| message.destination(LOGIND))
        .and_then(|message| message.interface(MANAGER))
        .and_then(|message| {
            message
                .with_flags(zbus::message::Flags::NoReplyExpected)?
                .build(&(false,))
        })
        .and_then(|message| connection.send(&message));
    if let Err(error) = sent {
        tracing::warn!(%error, "logind did not take the sleep request");
    }
}

fn blocked(connection: &Connection) -> zbus::Result<String> {
    let blocked: OwnedValue = connection
        .call_method(
            Some(LOGIND),
            MANAGER_PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(MANAGER, "BlockInhibited"),
        )?
        .body()
        .deserialize()?;
    Ok(blocked.try_into()?)
}

fn keeps_awake(blocked: &str) -> bool {
    blocked
        .split(':')
        .any(|what| matches!(what, "idle" | "sleep"))
}

fn sound_plays() -> bool {
    let inside = |folder: PathBuf, named: &'static str| {
        std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(move |path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with(named))
            })
    };
    inside(SOUND_CARDS.into(), "card")
        .flat_map(|card| inside(card, "pcm"))
        .filter(|stream| stream.as_os_str().as_bytes().ends_with(b"p"))
        .flat_map(|playback| inside(playback, "sub"))
        .any(|sub| {
            std::fs::read_to_string(sub.join("status"))
                .is_ok_and(|status| status.contains("RUNNING"))
        })
}

impl Logind {
    pub fn suspend(&self) {
        suspend(&self.connection);
    }

    pub fn suspend_unless_busy(&self) {
        let connection = self.connection.clone();
        std::thread::spawn(move || match blocked(&connection) {
            Ok(blocked) if keeps_awake(&blocked) || sound_plays() => {}
            Ok(_) => {
                tracing::info!("nobody uses the computer: sleeping");
                suspend(&connection);
            }
            Err(error) => tracing::warn!(%error, "logind did not say what keeps it awake"),
        });
    }

    pub fn set_brightness(&self, subsystem: &str, name: &str, level: u32) {
        let sent = Message::method_call(self.session.as_ref(), "SetBrightness")
            .and_then(|message| message.destination(LOGIND))
            .and_then(|message| message.interface(SESSION))
            .and_then(|message| {
                message
                    .with_flags(zbus::message::Flags::NoReplyExpected)?
                    .build(&(subsystem, name, level))
            })
            .and_then(|message| self.connection.send(&message));
        if let Err(error) = sent {
            tracing::warn!(%error, "logind did not take the brightness");
        }
    }

    pub fn set_locked_hint(&self, locked: bool) {
        let sent = Message::method_call(self.session.as_ref(), "SetLockedHint")
            .and_then(|message| message.destination(LOGIND))
            .and_then(|message| message.interface(SESSION))
            .and_then(|message| {
                message
                    .with_flags(zbus::message::Flags::NoReplyExpected)?
                    .build(&(locked,))
            })
            .and_then(|message| self.connection.send(&message));
        if let Err(error) = sent {
            tracing::warn!(%error, "logind did not take the locked hint");
        }
    }
}

pub fn watch(handle: &LoopHandle<'static, State>) -> zbus::Result<Logind> {
    let connection = Connection::system()?;
    let session: OwnedObjectPath = connection
        .call_method(
            Some(LOGIND),
            MANAGER_PATH,
            Some(MANAGER),
            "GetSession",
            &("auto",),
        )?
        .body()
        .deserialize()?;
    let signals = MessageIterator::for_match_rule(
        MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(LOGIND)?
            .build(),
        &connection,
        None,
    )?;
    let (requests, received) = channel::channel();
    handle
        .insert_source(received, |event, _, state| {
            if let Event::Msg(request) = event {
                state.take_logind_request(request);
            }
        })
        .map_err(|error| zbus::Error::Failure(error.to_string()))?;
    let lid_and_sleep_key = connection
        .call_method(
            Some(LOGIND),
            MANAGER_PATH,
            Some(MANAGER),
            "Inhibit",
            &(
                "handle-lid-switch:handle-suspend-key",
                "Malaysia",
                "Keep working with the lid closed, and choose what the sleep key does",
                "block",
            ),
        )
        .and_then(|reply| reply.body().deserialize::<OwnedFd>())
        .inspect_err(
            |error| tracing::warn!(%error, "logind keeps handling the lid and the sleep key"),
        )
        .ok();
    let watched = Logind {
        connection: connection.clone(),
        session: session.clone(),
        _lid_and_sleep_key: lid_and_sleep_key,
    };
    std::thread::spawn(move || {
        if let Err(error) = forward(&connection, &session, signals, &requests) {
            tracing::warn!(%error, "logind's lock and sleep signals are no longer followed");
        }
    });
    Ok(watched)
}

fn forward(
    connection: &Connection,
    session: &OwnedObjectPath,
    signals: MessageIterator,
    requests: &channel::Sender<Request>,
) -> zbus::Result<()> {
    let inhibit = || -> zbus::Result<OwnedFd> {
        connection
            .call_method(
                Some(LOGIND),
                MANAGER_PATH,
                Some(MANAGER),
                "Inhibit",
                &(
                    "sleep",
                    "Malaysia",
                    "Lock the screen before sleeping",
                    "delay",
                ),
            )?
            .body()
            .deserialize()
    };
    let mut inhibitor = Some(inhibit()?);
    for signal in signals {
        let signal = signal?;
        let header = signal.header();
        let on_session = header.path().is_some_and(|path| *path == session.as_ref());
        match header.member().map(|member| member.as_str()) {
            Some("Lock") if on_session => _ = requests.send(Request::Lock),
            Some("Unlock") if on_session => _ = requests.send(Request::Unlock),
            Some("PrepareForSleep") if signal.body().deserialize::<bool>()? => {
                let (locked, waited) = mpsc::channel();
                _ = requests.send(Request::Sleep(locked));
                if waited.recv_timeout(LOCK_BEFORE_SLEEP).is_err() {
                    tracing::warn!("sleeping before the session locked");
                }
                inhibitor = None;
            }
            Some("PrepareForSleep") if inhibitor.is_none() => {
                inhibitor = Some(inhibit()?);
                _ = requests.send(Request::Woke);
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_block_on_idle_or_sleep_keeps_the_computer_awake() {
        assert!(keeps_awake("shutdown:sleep"));
        assert!(keeps_awake("idle"));
        assert!(!keeps_awake("handle-lid-switch:handle-suspend-key"));
        assert!(!keeps_awake(""));
    }
}
