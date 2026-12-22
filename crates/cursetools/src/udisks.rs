use std::collections::HashMap;

use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, Value};

use crate::bus::{call_authorized, get, managed_objects};

const UDISKS: &str = "org.freedesktop.UDisks2";
const UDISKS_PATH: &str = "/org/freedesktop/UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";

#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    pub path: OwnedObjectPath,
    pub device: String,
    pub label: String,
    pub filesystem: String,
    pub size: u64,
    pub mount_points: Vec<String>,
    pub drive: Option<OwnedObjectPath>,
    pub ejectable: bool,
}

pub fn disks(bus: &Connection) -> zbus::Result<Vec<Disk>> {
    let objects = managed_objects(bus, UDISKS, UDISKS_PATH)?;
    let mut disks: Vec<Disk> = objects
        .iter()
        .filter_map(|(path, interfaces)| {
            let (block, filesystem) = (interfaces.get(BLOCK)?, interfaces.get(FILESYSTEM)?);
            let system = get(block, "HintSystem").unwrap_or(true);
            if system || get(block, "HintIgnore").unwrap_or(false) {
                return None;
            }
            let drive =
                get::<OwnedObjectPath>(block, "Drive").filter(|drive| drive.as_str() != "/");
            let ejectable = drive
                .as_ref()
                .and_then(|drive| objects.get(drive)?.get(DRIVE))
                .and_then(|drive| get(drive, "Ejectable"))
                .unwrap_or(false);
            let mount_points: Vec<Vec<u8>> = get(filesystem, "MountPoints").unwrap_or_default();
            Some(Disk {
                path: path.clone(),
                device: text(get(block, "PreferredDevice").unwrap_or_default()),
                label: get(block, "IdLabel").unwrap_or_default(),
                filesystem: get(block, "IdType").unwrap_or_default(),
                size: get(block, "Size").unwrap_or_default(),
                mount_points: mount_points.into_iter().map(text).collect(),
                drive,
                ejectable,
            })
        })
        .collect();
    disks.sort_by(|one, other| one.device.cmp(&other.device));
    Ok(disks)
}

fn text(bytes: Vec<u8>) -> String {
    let bytes = bytes.strip_suffix(&[0]).unwrap_or(&bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

fn no_options() -> HashMap<&'static str, Value<'static>> {
    HashMap::new()
}

pub fn mount(bus: &Connection, disk: &Disk) -> zbus::Result<String> {
    call_authorized(
        bus,
        UDISKS,
        &disk.path,
        FILESYSTEM,
        "Mount",
        &(no_options(),),
    )
}

pub fn unmount(bus: &Connection, disk: &Disk) -> zbus::Result<()> {
    call_authorized(
        bus,
        UDISKS,
        &disk.path,
        FILESYSTEM,
        "Unmount",
        &(no_options(),),
    )
}

pub fn eject(bus: &Connection, disk: &Disk) -> zbus::Result<()> {
    let Some(drive) = disk.drive.as_ref().filter(|_| disk.ejectable) else {
        return Err(zbus::Error::Failure(format!(
            "{} cannot be ejected",
            disk.device
        )));
    };
    if !disk.mount_points.is_empty() {
        unmount(bus, disk)?;
    }
    call_authorized(bus, UDISKS, drive, DRIVE, "Eject", &(no_options(),))
}
