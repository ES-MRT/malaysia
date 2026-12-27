use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use bk::styles::{FolderPalette, Rgba};
use ctappearance::desktop_entry::{self, DesktopEntry};
use ctappearance::icon_theme::{self, Icons};
use ctappearance::{language, load_appearance, xdg};
use freya_core::prelude::Bytes;

const ICON_PIXELS: u32 = 256;
const MOST_FOUND_ICONS: usize = 1024;
const SNAPS: &str = "/var/lib/snapd/desktop/applications";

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
    let (path, text) = data_dirs()
        .map(|dir| dir.join(&file))
        .chain(std::iter::once_with(|| of_snap(Path::new(SNAPS), id)).flatten())
        .find_map(|path| std::fs::read(&path).ok().map(|text| (path, text)))?;
    let languages = language::requested_languages(None, language::locale_languages);
    DesktopEntry::parse(
        format!("{id}.desktop"),
        path,
        &String::from_utf8_lossy(&text),
        &languages,
    )
}

fn of_snap(applications: &Path, id: &str) -> Option<PathBuf> {
    let ending = format!("_{id}.desktop");
    std::fs::read_dir(applications)
        .ok()?
        .flatten()
        .find(|file| file.file_name().to_string_lossy().ends_with(&ending))
        .map(|file| file.path())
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

type ColoredFolders = (Option<[f32; 3]>, HashMap<String, Option<Bytes>>);

pub fn colored_folder(name: &str) -> Option<Bytes> {
    static MALAYSIA: LazyLock<Option<(PathBuf, FolderPalette)>> = LazyLock::new(|| {
        icon_theme::base_dirs().into_iter().find_map(|base| {
            let theme = base.join("Malaysia");
            let palette = std::fs::read(theme.join("folder-palette.json")).ok()?;
            Some((
                theme.join("scalable/places"),
                serde_json::from_slice(&palette).ok()?,
            ))
        })
    });
    static COLORED: LazyLock<Mutex<ColoredFolders>> = LazyLock::new(Mutex::default);
    let [r, g, b] = load_appearance().icon_color?;
    let (places, palette) = MALAYSIA.as_ref()?;
    let mut colored = COLORED.lock().unwrap_or_else(PoisonError::into_inner);
    if colored.0 != Some([r, g, b]) {
        *colored = (Some([r, g, b]), HashMap::new());
    }
    colored
        .1
        .entry(name.to_owned())
        .or_insert_with(|| {
            let light = std::fs::read_to_string(places.join(format!("{name}.svg"))).ok()?;
            let tint = Rgba { r, g, b, a: 1.0 };
            Some(palette.tint(&light, tint).into_bytes().into())
        })
        .clone()
}

pub fn generic_icon() -> Option<PathBuf> {
    themed_icon("org.malaysia.GenericApp")
}

#[cfg(test)]
mod tests {
    use super::{app_id, of_snap};

    #[test]
    fn an_app_id_drops_the_desktop_ending_once_so_org_telegram_desktop_keeps_its_name() {
        assert_eq!(
            app_id("org.telegram.desktop.desktop"),
            "org.telegram.desktop"
        );
        assert_eq!(app_id("foot.desktop"), "foot");
        assert_eq!(app_id("foot"), "foot");
    }

    #[test]
    fn a_snap_is_found_by_the_name_its_desktop_file_had_before_snapd_renamed_it() {
        let folder = std::env::temp_dir().join(format!("snaps-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("telegram-desktop_org.telegram.desktop.desktop");
        std::fs::write(&file, "").unwrap();
        assert_eq!(of_snap(&folder, "org.telegram.desktop"), Some(file));
        assert_eq!(of_snap(&folder, "telegram"), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
