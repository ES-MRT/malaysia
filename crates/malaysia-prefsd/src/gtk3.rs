use std::fs;
use std::io;
use std::path::Path;
use std::time::SystemTime;

use ctappearance::Resolved;

use crate::window_controls;

const THEMES: [&str; 2] = ["Malaysia-Live-A", "Malaysia-Live-B"];
const ADWAITA: &str = "resource:///org/gtk/libgtk/theme/Adwaita/gtk-contained";

pub fn theme(resolved: &Resolved) -> &'static str {
    let dark = resolved.scheme.is_dark();
    let fallback = if dark { "Adwaita-dark" } else { "Adwaita" };
    let css = format!(
        "@import url(\"{ADWAITA}{}.css\");\n{}",
        if dark { "-dark" } else { "" },
        window_controls::gtk3_css(&resolved.traffic_lights)
    );
    let glyphs = window_controls::gtk3_glyphs(&resolved.traffic_lights);
    let files = |dir: &Path| {
        let dir = dir.join("gtk-3.0");
        let mut files = vec![(dir.join("gtk.css"), css.as_str())];
        for (index, svg) in glyphs.iter().enumerate() {
            files.push((
                dir.join(window_controls::glyph_file_name(index)),
                svg.as_str(),
            ));
        }
        files
    };
    let Some(themes) = ctappearance::xdg::data_home().map(|data| data.join("themes")) else {
        return fallback;
    };
    let theme_files = |name: &str| files(&themes.join(name));
    if let Some(current) = THEMES.into_iter().find(|name| {
        theme_files(name)
            .iter()
            .all(|(path, text)| fs::read_to_string(path).is_ok_and(|old| old == *text))
    }) {
        return current;
    }
    let modified = |name: &&str| {
        fs::metadata(themes.join(name).join("gtk-3.0").join("gtk.css"))
            .and_then(|metadata| metadata.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH)
    };
    let next = THEMES.into_iter().min_by_key(modified).unwrap_or(THEMES[0]);
    match theme_files(next)
        .iter()
        .try_for_each(|(path, text)| replace(path, text))
    {
        Ok(()) => next,
        Err(error) => {
            tracing::warn!(%error, "GTK 3 apps were not given the traffic lights");
            fallback
        }
    }
}

pub fn replace(path: &Path, text: &str) -> io::Result<()> {
    if fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, text)?;
    fs::rename(temporary, path)
}
