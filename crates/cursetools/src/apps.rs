use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, PoisonError};

use ctappearance::desktop_entry::{self, DesktopEntry};
use ctappearance::icon_theme::{self, Icons};
use ctappearance::{language, xdg};

const ICON_PIXELS: u32 = 256;
const MOST_FOUND_ICONS: usize = 1024;

pub fn data_dirs() -> impl Iterator<Item = PathBuf> {
    xdg::data_home().into_iter().chain(xdg::data_dirs())
}

pub fn current_desktops() -> Vec<String> {
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    desktops.split(':').map(str::to_owned).collect()
}

pub fn app_id(desktop_file: &str) -> &str {
    desktop_file
        .strip_suffix(".desktop")
        .unwrap_or(desktop_file)
}

pub fn entry(id: &str) -> Option<DesktopEntry> {
    if id.contains('/') {
        return None;
    }
    let file = format!("applications/{id}.desktop");
    let (path, text) = data_dirs().find_map(|dir| {
        let path = dir.join(&file);
        std::fs::read(&path).ok().map(|text| (path, text))
    })?;
    let languages = language::requested_languages(None, language::locale_languages);
    DesktopEntry::parse(
        format!("{id}.desktop"),
        path,
        &String::from_utf8_lossy(&text),
        &languages,
    )
}

pub fn installed() -> Vec<DesktopEntry> {
    let languages = language::requested_languages(None, language::locale_languages);
    let data_dirs: Vec<PathBuf> = data_dirs().collect();
    desktop_entry::installed(&data_dirs, &languages, &current_desktops())
}

type FoundIcons = HashMap<(Option<String>, String), Option<PathBuf>>;

static ICONS: LazyLock<Mutex<(Icons, FoundIcons)>> = LazyLock::new(|| {
    let bases = icon_theme::base_dirs()
        .into_iter()
        .filter(|base| base.is_dir());
    Mutex::new((Icons::new(bases.collect()), HashMap::new()))
});

pub fn themed_icon(name: &str) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    let mut icons = ICONS.lock().unwrap_or_else(PoisonError::into_inner);
    let (icons, found) = &mut *icons;
    if found.len() >= MOST_FOUND_ICONS {
        found.clear();
    }
    found
        .entry((icon_theme::user_theme(), name.to_owned()))
        .or_insert_with_key(|(theme, name)| icons.find(&[name], ICON_PIXELS, 1, theme.as_deref()))
        .clone()
}

pub fn generic_icon() -> Option<PathBuf> {
    themed_icon("org.malaysia.GenericApp")
}

#[cfg(test)]
mod tests {
    use super::app_id;

    #[test]
    fn an_app_id_drops_the_desktop_ending_once_so_org_telegram_desktop_keeps_its_name() {
        assert_eq!(
            app_id("org.telegram.desktop.desktop"),
            "org.telegram.desktop"
        );
        assert_eq!(app_id("foot.desktop"), "foot");
        assert_eq!(app_id("foot"), "foot");
    }
}
