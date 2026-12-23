use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use bk::trash::trash_directory;
use ctappearance::xdg;
use malaysia_config::Dock as Settings;
use nix::fcntl::OFlag;

use super::{arrange, stored_folder};

pub fn hold(folder: &Path) -> Option<File> {
    let home = xdg::home()?.metadata().ok()?.dev();
    let held = OpenOptions::new()
        .read(true)
        .custom_flags((OFlag::O_PATH | OFlag::O_DIRECTORY).bits())
        .open(folder)
        .ok()?;
    (held.metadata().ok()?.dev() == home).then_some(held)
}

fn place_of(held: &File) -> io::Result<Option<PathBuf>> {
    let path = std::fs::read_link(format!("/proc/self/fd/{}", held.as_raw_fd()))?;
    let (here, there) = (held.metadata()?, path.metadata()?);
    Ok(((here.dev(), here.ino()) == (there.dev(), there.ino())).then_some(path))
}

pub fn follow(folder: &Path, held: &File) {
    let Ok(Some(place)) = place_of(held) else {
        return;
    };
    if trash_directory().is_some_and(|trash| place.starts_with(trash)) {
        return;
    }
    let mut folders = Settings::load().persistent_others;
    let Some(kept) = folders.iter_mut().find(|kept| arrange::is_at(kept, folder)) else {
        return;
    };
    kept.path = stored_folder(&place);
    if let Err(error) = Settings::store_folders(folders) {
        eprintln!("the moved folder is not saved: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_folder_is_found_after_it_or_its_parent_is_renamed_but_not_once_deleted() {
        let root = std::env::temp_dir().join(format!("malaysia-moved-{}", std::process::id()));
        std::fs::create_dir_all(root.join("a/kept")).unwrap();
        let root = root.canonicalize().unwrap();
        let held = OpenOptions::new()
            .read(true)
            .custom_flags(OFlag::O_PATH.bits())
            .open(root.join("a/kept"))
            .unwrap();
        std::fs::rename(root.join("a/kept"), root.join("a/renamed")).unwrap();
        std::fs::rename(root.join("a"), root.join("b")).unwrap();
        assert_eq!(place_of(&held).unwrap(), Some(root.join("b/renamed")));
        std::fs::remove_dir_all(&root).unwrap();
        assert!(place_of(&held).is_err());
    }
}
