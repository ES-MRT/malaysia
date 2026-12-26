use std::io::{ErrorKind, Result};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use ctappearance::desktop_entry::{DesktopEntry, listed};
use ctappearance::{language, xdg};

use crate::apps::current_desktops;

pub fn folder() -> Option<PathBuf> {
    Some(xdg::config_home()?.join("autostart"))
}

pub fn opens_at_login(id: &str) -> bool {
    folder()
        .and_then(|folder| std::fs::read_to_string(folder.join(format!("{id}.desktop"))).ok())
        .is_some_and(|entry| enabled(&entry))
}

pub fn open_at_login(id: &str, desktop_file: &Path, open: bool) -> Result<()> {
    let folder = folder().ok_or(ErrorKind::NotFound)?;
    let item = folder.join(format!("{id}.desktop"));
    match std::fs::remove_file(&item) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    if open {
        std::fs::create_dir_all(folder)?;
        symlink(desktop_file, item)?;
    }
    Ok(())
}

fn enabled(entry: &str) -> bool {
    let groups = xdg::key_file(entry);
    xdg::group(&groups, "Desktop Entry").is_some_and(|entry| {
        !entry.flag("Hidden") && entry.get("X-GNOME-Autostart-enabled") != Some("false")
    })
}

pub fn login_items() -> Result<Vec<DesktopEntry>> {
    let folder = folder().ok_or(ErrorKind::NotFound)?;
    let files = match std::fs::read_dir(&folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        files => files?,
    };
    let languages = language::requested_languages(None, language::locale_languages);
    let entries: Vec<DesktopEntry> = files
        .flatten()
        .filter_map(|file| {
            let id = file.file_name().into_string().ok()?;
            id.strip_suffix(".desktop")?;
            let text = std::fs::read_to_string(file.path()).ok()?;
            let entry = DesktopEntry::parse(id, file.path(), &text, &languages)?;
            enabled(&text).then_some(DesktopEntry {
                no_display: false,
                ..entry
            })
        })
        .collect();
    Ok(listed(&entries, &current_desktops())
        .into_iter()
        .cloned()
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_turned_off_here_or_in_gnome_does_not_open_at_login() {
        assert!(enabled("[Desktop Entry]\nType=Application\n"));
        assert!(!enabled("[Desktop Entry]\nHidden=true\n"));
        assert!(!enabled(
            "[Desktop Entry]\nX-GNOME-Autostart-enabled=false\n"
        ));
        assert!(!enabled(""));
    }
}
