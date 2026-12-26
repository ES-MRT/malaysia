use std::collections::BTreeMap;

use zbus::blocking::Connection;
use zbus::zvariant::OwnedValue;

const STORE: &str = "org.freedesktop.impl.portal.PermissionStore";
const PATH: &str = "/org/freedesktop/impl/portal/PermissionStore";
const NOT_FOUND: &str = "org.freedesktop.portal.Error.NotFound";

pub type AppPermissions = BTreeMap<String, Vec<String>>;

pub fn lookup(bus: &Connection, table: &str, id: &str) -> zbus::Result<AppPermissions> {
    let reply = bus.call_method(Some(STORE), PATH, Some(STORE), "Lookup", &(table, id));
    let (apps, _): (AppPermissions, OwnedValue) = match reply {
        Err(zbus::Error::MethodError(name, ..)) if name.as_str() == NOT_FOUND => {
            return Ok(AppPermissions::new());
        }
        reply => reply?.body().deserialize()?,
    };
    Ok(apps)
}

pub fn set(
    bus: &Connection,
    table: &str,
    id: &str,
    app: &str,
    permissions: &[&str],
) -> zbus::Result<()> {
    bus.call_method(
        Some(STORE),
        PATH,
        Some(STORE),
        "SetPermission",
        &(table, true, id, app, permissions),
    )
    .map(drop)
}

pub fn grants(bus: &Connection, table: &str) -> zbus::Result<Vec<(String, String)>> {
    let ids: Vec<String> = bus
        .call_method(Some(STORE), PATH, Some(STORE), "List", &(table,))?
        .body()
        .deserialize()?;
    let mut grants = Vec::new();
    for id in ids {
        for app in lookup(bus, table, &id)?.into_keys() {
            grants.push((app, id.clone()));
        }
    }
    grants.sort();
    Ok(grants)
}

pub fn revoke(bus: &Connection, table: &str, id: &str) -> zbus::Result<()> {
    bus.call_method(Some(STORE), PATH, Some(STORE), "Delete", &(table, id))
        .map(drop)
}
