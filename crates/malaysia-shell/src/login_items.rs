use std::io::{ErrorKind, Result};
use std::os::unix::fs::symlink;
use std::path::PathBuf;

use ctappearance::desktop_entry::{DesktopEntry, listed};
use ctappearance::{language, xdg};

use crate::apps::App;

fn folder() -> Option<PathBuf> {
    Some(xdg::config_home()?.join("autostart"))
}

pub fn opens_at_login(id: &str) -> bool {
    folder()
        .and_then(|folder| std::fs::read_to_string(folder.join(format!("{id}.desktop"))).ok())
        .is_some_and(|entry| enabled(&entry))
}

pub fn open_at_login(app: &App, open: bool) -> Result<()> {
    let folder = folder().ok_or(ErrorKind::NotFound)?;
    let item = folder.join(format!("{}.desktop", app.id));
    match std::fs::remove_file(&item) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    if open {
        std::fs::create_dir_all(folder)?;
        symlink(&app.entry.path, item)?;
    }
    Ok(())
}

fn enabled(entry: &str) -> bool {
    let groups = xdg::key_file(entry);
    xdg::group(&groups, "Desktop Entry").is_some_and(|entry| {
        !entry.flag("Hidden") && entry.get("X-GNOME-Autostart-enabled") != Some("false")
    })
}

pub fn run() -> Result<()> {
    let folder = folder().ok_or(ErrorKind::NotFound)?;
    let files = match std::fs::read_dir(&folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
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
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let desktops: Vec<String> = desktops.split(':').map(str::to_owned).collect();
    let opened: Vec<_> = listed(&entries, &desktops)
        .into_iter()
        .map(|entry| App::from(entry.clone()).open_without_token(&[]))
        .collect();
    for app in opened {
        let _ = app.join();
    }
    Ok(())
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
