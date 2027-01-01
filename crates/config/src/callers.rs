use std::io;

use zbus::message::Header;
use zbus::names::{BusName, WellKnownName};
use zbus::{Connection, fdo};

const FRONTEND: WellKnownName<'static> =
    WellKnownName::from_static_str_unchecked("org.freedesktop.portal.Desktop");

pub async fn from_the_portal(bus: &Connection, header: &Header<'_>) -> fdo::Result<()> {
    let frontend = fdo::DBusProxy::new(bus)
        .await?
        .get_name_owner(FRONTEND.into())
        .await?;
    match header.sender() == Some(frontend.inner()) {
        true => Ok(()),
        false => Err(fdo::Error::AccessDenied(
            "only the desktop portal may ask".to_owned(),
        )),
    }
}

pub async fn from_outside_a_sandbox(bus: &Connection, header: &Header<'_>) -> fdo::Result<u32> {
    let sender = header
        .sender()
        .ok_or_else(|| fdo::Error::AccessDenied("no sender".into()))?;
    let credentials = fdo::DBusProxy::new(bus)
        .await?
        .get_connection_credentials(BusName::from(sender.to_owned()))
        .await?;
    match credentials.process_id() {
        Some(pid) if !sandboxed(pid) => Ok(pid),
        _ => Err(fdo::Error::AccessDenied(
            "only unsandboxed processes may do this".into(),
        )),
    }
}

fn sandboxed(pid: u32) -> bool {
    match std::fs::symlink_metadata(format!("/proc/{pid}/root/.flatpak-info")) {
        Ok(_) => true,
        Err(error) => error.kind() != io::ErrorKind::NotFound,
    }
}
