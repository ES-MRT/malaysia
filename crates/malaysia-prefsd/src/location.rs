use std::collections::HashMap;

use malaysia_config::Privacy;
use zbus::blocking::{Connection, connection::Builder, fdo::DBusProxy};
use zbus::message::Header;
use zbus::names::BusName;
use zbus::zvariant::OwnedValue;

const GEOCLUE: &str = "org.freedesktop.GeoClue2";
const MANAGER: &str = "org.freedesktop.GeoClue2.Manager";
const MANAGER_PATH: &str = "/org/freedesktop/GeoClue2/Manager";
const AGENT_PATH: &str = "/org/freedesktop/GeoClue2/Agent";
const AGENT_ID: &str = "org.malaysia.Preferences";
const PORTAL_ID: &str = "xdg-desktop-portal";
const STORE: &str = "org.freedesktop.impl.portal.PermissionStore";
const STORE_PATH: &str = "/org/freedesktop/impl/portal/PermissionStore";
const TABLE: &str = "location";
const NO_ACCESS: u32 = 0;
const EXACT: u32 = 8;
const LEVELS: [(&str, u32); 6] = [
    ("NONE", NO_ACCESS),
    ("COUNTRY", 1),
    ("CITY", 4),
    ("NEIGHBORHOOD", 5),
    ("STREET", 6),
    ("EXACT", EXACT),
];

struct Agent {
    session: zbus::Connection,
}

#[zbus::interface(name = "org.freedesktop.GeoClue2.Agent")]
impl Agent {
    #[zbus(out_args("authorized", "allowed_accuracy_level"))]
    async fn authorize_app(
        &self,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
        desktop_id: &str,
        requested: u32,
    ) -> zbus::fdo::Result<(bool, u32)> {
        let geoclue = zbus::fdo::DBusProxy::new(connection)
            .await?
            .get_name_owner(BusName::try_from(GEOCLUE).map_err(zbus::Error::from)?)
            .await?;
        if header.sender().map(|sender| sender.as_str()) != Some(geoclue.as_str()) {
            return Err(zbus::fdo::Error::AccessDenied("not GeoClue".to_owned()));
        }
        if !Privacy::load().location_services {
            return Ok((false, NO_ACCESS));
        }
        if desktop_id == PORTAL_ID {
            return Ok((true, requested));
        }
        let allowed = match self.stored_level(desktop_id).await {
            Some(level) => level.min(requested),
            None => {
                if let Err(error) = self.list_as_denied(desktop_id).await {
                    tracing::warn!(%error, desktop_id, "the app is not listed in Location Services");
                }
                NO_ACCESS
            }
        };
        Ok((allowed != NO_ACCESS, allowed))
    }

    #[zbus(property)]
    fn max_accuracy_level(&self) -> u32 {
        match Privacy::load().location_services {
            true => EXACT,
            false => NO_ACCESS,
        }
    }
}

impl Agent {
    async fn stored_level(&self, desktop_id: &str) -> Option<u32> {
        let reply = self
            .session
            .call_method(
                Some(STORE),
                STORE_PATH,
                Some(STORE),
                "Lookup",
                &(TABLE, TABLE),
            )
            .await
            .ok()?;
        let (apps, _): (HashMap<String, Vec<String>>, OwnedValue) =
            reply.body().deserialize().ok()?;
        Some(level(apps.get(desktop_id)?))
    }

    async fn list_as_denied(&self, desktop_id: &str) -> zbus::Result<()> {
        self.session
            .call_method(
                Some(STORE),
                STORE_PATH,
                Some(STORE),
                "SetPermission",
                &(TABLE, true, TABLE, desktop_id, ["NONE", "0"].as_slice()),
            )
            .await
            .map(drop)
    }
}

fn level(permissions: &[String]) -> u32 {
    permissions
        .first()
        .and_then(|stored| LEVELS.iter().find(|(name, _)| name == stored))
        .map_or(NO_ACCESS, |(_, level)| *level)
}

pub struct LocationAgent(Connection);

impl LocationAgent {
    pub fn start(session: &Connection) -> zbus::Result<LocationAgent> {
        let agent = Agent {
            session: session.inner().clone(),
        };
        let bus = Builder::system()?.serve_at(AGENT_PATH, agent)?.build()?;
        let registering = bus.clone();
        std::thread::spawn(move || {
            if let Err(error) = register(&registering) {
                tracing::warn!(%error, "location services have no agent");
            }
        });
        Ok(LocationAgent(bus))
    }

    pub fn publish(&self) -> zbus::Result<()> {
        let agent = self.0.object_server().interface::<_, Agent>(AGENT_PATH)?;
        zbus::block_on(
            agent
                .get()
                .max_accuracy_level_changed(agent.signal_emitter()),
        )
    }
}

fn register(bus: &Connection) -> zbus::Result<()> {
    let dbus = DBusProxy::new(bus)?;
    let owners = dbus.receive_name_owner_changed_with_args(&[(0, GEOCLUE)])?;
    if dbus.name_has_owner(BusName::try_from(GEOCLUE)?)? {
        add_agent(bus);
    }
    for change in owners {
        if change.args()?.new_owner().is_some() {
            add_agent(bus);
        }
    }
    Ok(())
}

fn add_agent(bus: &Connection) {
    let added = bus.call_method(
        Some(GEOCLUE),
        MANAGER_PATH,
        Some(MANAGER),
        "AddAgent",
        &(AGENT_ID,),
    );
    if let Err(error) = added {
        tracing::warn!(%error, "GeoClue does not list Malaysia among its agents");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_known_level_gives_access_to_the_location() {
        let level = |stored: &[&str]| {
            level(
                &stored
                    .iter()
                    .map(|part| (*part).to_owned())
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(level(&["EXACT", "1766500000"]), EXACT);
        assert_eq!(level(&["CITY", "0"]), 4);
        assert_eq!(level(&["NONE", "0"]), NO_ACCESS);
        assert_eq!(level(&["yes"]), NO_ACCESS);
        assert_eq!(level(&[]), NO_ACCESS);
    }
}
