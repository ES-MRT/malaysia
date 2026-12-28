use std::ffi::{CString, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use ctappearance::mounts::unescape;

use crate::computer::volume_label;

const BLOCK_DEVICES: &str = "/sys/class/block";
const SYSTEM_MOUNTS: [&str; 3] = ["/boot", "/efi", "/nix/store"];
const MOST_LAYERS: u8 = 8;
const DISK_BLOCK: u64 = 512;

#[derive(Clone, Debug, PartialEq)]
pub struct Volume {
    pub label: Option<String>,
    pub mount_point: PathBuf,
    pub size: u64,
    pub available: u64,
}

pub fn volumes() -> Vec<Volume> {
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    mounted(&mounts)
        .into_iter()
        .filter_map(|(device, mount_point)| {
            let (size, available) = space(&mount_point)?;
            (size > 0).then(|| Volume {
                label: volume_label(Path::new(&device)),
                mount_point,
                size,
                available,
            })
        })
        .collect()
}

fn mounted(mounts: &str) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for line in mounts.lines() {
        let mut fields = line.split(' ');
        let (Some(device), Some(mount_point)) = (fields.next(), fields.next()) else {
            continue;
        };
        let on_disk = device.starts_with("/dev/") && !device.starts_with("/dev/loop");
        let mount_point = PathBuf::from(OsString::from_vec(unescape(mount_point.as_bytes())));
        let hidden = SYSTEM_MOUNTS
            .iter()
            .any(|system| mount_point.starts_with(system));
        if !(on_disk || mount_point == Path::new("/")) || hidden {
            continue;
        }
        match found.iter_mut().find(|(known, _)| known == device) {
            Some((_, known)) if known.as_os_str().len() > mount_point.as_os_str().len() => {
                *known = mount_point;
            }
            Some(_) => {}
            None => found.push((device.to_owned(), mount_point)),
        }
    }
    found.sort_by(|(_, one), (_, other)| one.cmp(other));
    found
}

pub fn folder_size(folder: &Path, device: u64) -> u64 {
    let mut waiting = vec![folder.to_owned()];
    let mut bytes = 0;
    while let Some(folder) = waiting.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.dev() != device {
                continue;
            }
            bytes += metadata.blocks() * DISK_BLOCK / metadata.nlink().max(1);
            if metadata.is_dir() {
                waiting.push(entry.path());
            }
        }
    }
    bytes
}

pub fn space(mount_point: &Path) -> Option<(u64, u64)> {
    let path = CString::new(mount_point.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let read = unsafe { libc::statvfs(path.as_ptr(), &mut stat) } == 0;
    read.then(|| (stat.f_blocks * stat.f_frsize, stat.f_bavail * stat.f_frsize))
}

pub fn startup_disk_encrypted() -> Option<bool> {
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    let (device, _) = mounted(&mounts)
        .into_iter()
        .find(|(_, mount_point)| mount_point == Path::new("/"))?;
    let device = std::fs::canonicalize(device).ok()?;
    let node = Path::new(BLOCK_DEVICES).join(device.file_name()?);
    node.exists().then(|| encrypted(&node, MOST_LAYERS))
}

fn encrypted(node: &Path, layers: u8) -> bool {
    let mapped = std::fs::read_to_string(node.join("dm/uuid")).unwrap_or_default();
    if mapped.starts_with("CRYPT-") {
        return true;
    }
    let mut below = std::fs::read_dir(node.join("slaves"))
        .into_iter()
        .flatten()
        .flatten()
        .peekable();
    layers > 0 && below.peek().is_some() && below.all(|slave| encrypted(&slave.path(), layers - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_device_is_listed_once_by_its_shortest_mount_and_system_mounts_are_hidden() {
        let mounts = "tmpfs /run tmpfs rw 0 0\n\
            /dev/mapper/root /home btrfs rw,subvol=/home 0 0\n\
            /dev/mapper/root / btrfs rw,subvol=/root 0 0\n\
            /dev/mapper/root /nix/store btrfs ro 0 0\n\
            /dev/nvme0n1p1 /boot/efi vfat rw 0 0\n\
            /dev/loop3 /snap/core squashfs ro 0 0\n\
            /dev/sda1 /run/media/ana/My\\040Disk ext4 rw 0 0\n";
        assert_eq!(
            mounted(mounts),
            [
                ("/dev/mapper/root".to_owned(), PathBuf::from("/")),
                (
                    "/dev/sda1".to_owned(),
                    PathBuf::from("/run/media/ana/My Disk")
                ),
            ]
        );
        assert_eq!(
            mounted("rpool/root / zfs rw 0 0\n"),
            [("rpool/root".to_owned(), PathBuf::from("/"))]
        );
    }
}
