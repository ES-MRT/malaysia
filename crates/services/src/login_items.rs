use std::io::{ErrorKind, Result};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use ctappearance::desktop_entry::{DesktopEntry, listed};
use ctappearance::{language, xdg};

use crate::apps::current_desktops;

const SWITCHES: [&str; 2] = ["Hidden", "X-GNOME-Autostart-enabled"];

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
    match std::fs::symlink_metadata(&item) {
        Ok(found) if found.is_file() => {
            let entry = std::fs::read_to_string(&item)?;
            return ctappearance::replace_file(&item, switched(&entry, open).as_bytes(), 0o644);
        }
        Ok(_) => std::fs::remove_file(&item)?,
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    if open {
        std::fs::create_dir_all(folder)?;
        symlink(desktop_file, item)?;
    }
    Ok(())
}

fn switched(entry: &str, open: bool) -> String {
    let is_switch = |line: &&str| {
        line.split_once('=')
            .is_some_and(|(key, _)| SWITCHES.contains(&key.trim()))
    };
    let mut lines: Vec<&str> = entry.lines().filter(|line| !is_switch(line)).collect();
    if !open {
        let header = lines
            .iter()
            .position(|line| line.trim() == "[Desktop Entry]");
        lines.insert(header.map_or(0, |header| header + 1), "Hidden=true");
    }
    lines.join("\n") + "\n"
}

fn enabled(entry: &str) -> bool {
    let groups = xdg::key_file(entry);
    xdg::group(&groups, "Desktop Entry")
        .is_some_and(|entry| !entry.flag(SWITCHES[0]) && entry.get(SWITCHES[1]) != Some("false"))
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

    #[test]
    fn an_entry_written_by_hand_is_turned_off_and_on_again_with_its_own_lines() {
        let own = "[Desktop Entry]\nType=Application\nExec=backup --now\n";
        let off = switched(own, false);
        assert!(!enabled(&off) && off.contains("Exec=backup --now"));
        assert_eq!(switched(&off, true), own);
        let off_in_gnome = "[Desktop Entry]\nExec=backup\nX-GNOME-Autostart-enabled = false\n";
        assert!(enabled(&switched(off_in_gnome, true)));
    }
}
