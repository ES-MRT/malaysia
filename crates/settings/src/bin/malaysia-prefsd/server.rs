use std::collections::HashMap;
use std::error::Error;
use std::io;
use std::sync::mpsc;

use config::{LogOutput, Logs, OtherDesktops};
use ctappearance::config_dir;
use ctappearance::preferences::{
    self, BUS_NAME, Change, OBJECT_PATH, SystemAppearance, appearance_dict, files, parse_value,
};
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedValue;
use zbus::{Connection, fdo};

use crate::location::LocationAgent;
use crate::{portal, tools};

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
        ::tools::admits(connection, &header).await?;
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
        ::tools::admits(connection, &header).await?;
        files::delete(&config_dir(), domain, key).map_err(failed)
    }

    async fn show_window_buttons(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
        shown: bool,
    ) -> fdo::Result<()> {
        ::tools::admits(connection, &header).await?;
        portal::show_window_buttons(connection, shown).await?;
        Ok(())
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
        .name(tools::NAME)?
        .serve_at(::tools::PATH, tools::provider())?
        .build()?;
    std::thread::spawn(services::software_update::keep_updated);
    let location = LocationAgent::start(&connection)
        .inspect_err(|error| tracing::warn!(%error, "location services have no agent"))
        .ok();
    let served = connection
        .object_server()
        .interface::<_, Preferences>(OBJECT_PATH)?;
    let emitter = served.signal_emitter();
    let mut published = portal::settings();
    let logs = LogOutput::open();
    if let Some(logs) = &logs {
        logs.follow_setting();
    }
    for change in received {
        match change {
            Change::Keys { domain, keys } => {
                if let Some(logs) = logs.as_ref().filter(|_| domain == Logs::DOMAIN) {
                    logs.follow_setting();
                }
                zbus::block_on(Preferences::changed(emitter, &domain, &keys))?;
                if let Some(Err(error)) = location
                    .as_ref()
                    .filter(|_| domain == "privacy")
                    .map(LocationAgent::publish)
                {
                    tracing::warn!(%error, "GeoClue was not told about Location Services");
                }
                if ["dock", "sound", OtherDesktops::DOMAIN].contains(&domain.as_str()) {
                    published = portal::publish(&connection, &published);
                }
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
