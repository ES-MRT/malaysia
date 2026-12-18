use std::collections::HashMap;
use std::error::Error;
use std::io;
use std::sync::mpsc;

use ctappearance::config_dir;
use ctappearance::preferences::{
    self, BUS_NAME, Change, OBJECT_PATH, SystemAppearance, appearance_dict, files, parse_value,
};
use zbus::message::Header;
use zbus::names::BusName;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedValue;
use zbus::{Connection, fdo};

use crate::portal;

struct Preferences {
    appearance: SystemAppearance,
}

fn invalid(what: &str) -> fdo::Error {
    fdo::Error::InvalidArgs(what.to_owned())
}

fn failed(error: io::Error) -> fdo::Error {
    match error.kind() {
        io::ErrorKind::InvalidInput => invalid("domain or key"),
        _ => fdo::Error::IOError(error.to_string()),
    }
}

fn sandboxed(pid: u32) -> bool {
    match std::fs::symlink_metadata(format!("/proc/{pid}/root/.flatpak-info")) {
        Ok(_) => true,
        Err(error) => error.kind() != io::ErrorKind::NotFound,
    }
}

async fn admits(connection: &Connection, header: &Header<'_>) -> fdo::Result<()> {
    let sender = header
        .sender()
        .ok_or_else(|| fdo::Error::AccessDenied("no sender".into()))?;
    let credentials = fdo::DBusProxy::new(connection)
        .await?
        .get_connection_credentials(BusName::from(sender.to_owned()))
        .await?;
    match credentials.process_id() {
        Some(pid) if !sandboxed(pid) => Ok(()),
        _ => Err(fdo::Error::AccessDenied(
            "preferences are written by unsandboxed processes".into(),
        )),
    }
}

#[zbus::interface(name = "org.malaysia.Preferences1")]
impl Preferences {
    fn read(&self, domain: &str) -> fdo::Result<String> {
        files::read(&config_dir(), domain).map_err(failed)
    }

    async fn write(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
        domain: &str,
        key: &str,
        value: &str,
    ) -> fdo::Result<()> {
        admits(connection, &header).await?;
        let value = parse_value(value).map_err(|_| invalid("value"))?;
        files::write(&config_dir(), domain, key, value).map_err(failed)
    }

    async fn delete(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
        domain: &str,
        key: &str,
    ) -> fdo::Result<()> {
        admits(connection, &header).await?;
        files::delete(&config_dir(), domain, key).map_err(failed)
    }

    fn domains(&self) -> Vec<String> {
        files::domains(&config_dir())
    }

    #[zbus(property)]
    fn appearance(&self) -> HashMap<String, OwnedValue> {
        appearance_dict(&self.appearance)
    }

    #[zbus(signal)]
    async fn changed(
        emitter: &SignalEmitter<'_>,
        domain: &str,
        keys: &[String],
    ) -> zbus::Result<()>;
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let (changes, received) = mpsc::channel();
    files::watch(move |change| {
        let _ = changes.send(change);
    })?;
    let connection = zbus::blocking::connection::Builder::session()?
        .name(BUS_NAME)?
        .name(portal::NAME)?
        .serve_at(
            OBJECT_PATH,
            Preferences {
                appearance: preferences::appearance(),
            },
        )?
        .serve_at(portal::PATH, portal::SettingsPortal)?
        .build()?;
    let served = connection
        .object_server()
        .interface::<_, Preferences>(OBJECT_PATH)?;
    let emitter = served.signal_emitter();
    let mut published = portal::settings();
    for change in received {
        match change {
            Change::Keys { domain, keys } => {
                zbus::block_on(Preferences::changed(emitter, &domain, &keys))?;
            }
            Change::Appearance(appearance) => {
                served.get_mut().appearance = appearance;
                zbus::block_on(served.get().appearance_changed(emitter))?;
                published = portal::publish(&connection, &published);
            }
        }
    }
    Ok(())
}
