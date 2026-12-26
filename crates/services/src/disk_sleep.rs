use std::collections::HashMap;

use futures_channel::mpsc::UnboundedSender;
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::bus::{Feed, Properties, call_authorized, follow, get, managed_objects};

const UDISKS: &str = "org.freedesktop.UDisks2";
const UDISKS_PATH: &str = "/org/freedesktop/UDisks2";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const ATA: &str = "org.freedesktop.UDisks2.Drive.Ata";
const STANDBY: &str = "ata-pm-standby";
const TEN_MINUTES: i32 = 120;
const NEVER: i32 = 0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiskSleep(pub Option<bool>);

pub fn watch(sender: UnboundedSender<Feed<DiskSleep>>) {
    follow(
        UDISKS,
        |bus, _| {
            let sleeping: Vec<bool> = spinning(bus)?
                .iter()
                .map(|(_, kept)| get::<i32>(kept, STANDBY).is_some_and(|after| after != NEVER))
                .collect();
            let found = !sleeping.is_empty();
            Ok(DiskSleep(
                found.then(|| sleeping.iter().all(|sleeps| *sleeps)),
            ))
        },
        sender,
    );
}

fn spinning(bus: &Connection) -> zbus::Result<Vec<(OwnedObjectPath, Properties)>> {
    Ok(managed_objects(bus, UDISKS, UDISKS_PATH)?
        .into_iter()
        .filter_map(|(path, interfaces)| {
            let drive = interfaces.get(DRIVE)?;
            let turns = get::<i32>(drive, "RotationRate").is_some_and(|rate| rate != 0);
            let stops = get(interfaces.get(ATA)?, "PmSupported") == Some(true);
            let kept: HashMap<String, OwnedValue> = get(drive, "Configuration").unwrap_or_default();
            (turns && stops).then_some((path, kept))
        })
        .collect())
}

pub fn set(bus: &Connection, sleeps: bool) -> zbus::Result<()> {
    let after = match sleeps {
        true => TEN_MINUTES,
        false => NEVER,
    };
    for (path, mut kept) in spinning(bus)? {
        kept.insert(STANDBY.to_owned(), after.into());
        call_authorized::<_, ()>(
            bus,
            UDISKS,
            path.as_str(),
            DRIVE,
            "SetConfiguration",
            &(kept, HashMap::<&str, Value>::new()),
        )?;
    }
    Ok(())
}
