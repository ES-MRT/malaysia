use std::fs;
use std::io;
use std::path::Path;

use ctappearance::{Resolved, load_appearance, load_dominant, resolve};
use ctdesign::Rgba;
use malaysia_config::OtherDesktops;

const SCHEME_FILE: &str = "malaysia-colors.conf";
const TOOLS: [&str; 2] = ["qt6ct", "qt5ct"];

pub fn sync() {
    let Some(config_home) = ctappearance::xdg::config_home() else {
        return;
    };
    let dominant = load_dominant();
    let resolved = resolve(&load_appearance(), dominant, false);
    let resolved = match dominant {
        Some(wallpaper) => resolved.behind_window(wallpaper),
        None => resolved,
    };
    let scheme = color_scheme(&resolved);
    let desktops = OtherDesktops::load();
    let breeze = if resolved.scheme.is_dark() {
        "breeze-dark"
    } else {
        "breeze"
    };
    let chosen = Chosen {
        own: desktops.own_themes,
        style: or(&desktops.qt_style, "Fusion"),
        palette: &desktops.qt_palette,
        icons: match (desktops.icon_pack.is_empty(), desktops.own_themes) {
            (false, _) => &desktops.icon_pack,
            (true, true) => or(&desktops.qt_icons, breeze),
            (true, false) => breeze,
        },
    };
    for tool in TOOLS {
        if let Err(error) = write(&config_home.join(tool), tool, &scheme, &chosen) {
            tracing::warn!(%error, tool, "Qt apps were not given the appearance");
        }
    }
}

struct Chosen<'a> {
    own: bool,
    style: &'a str,
    palette: &'a str,
    icons: &'a str,
}

fn or<'a>(value: &'a str, default: &'a str) -> &'a str {
    if value.is_empty() { default } else { value }
}

fn write(dir: &Path, tool: &str, scheme: &str, chosen: &Chosen) -> io::Result<()> {
    let conf = dir.join(format!("{tool}.conf"));
    if conf.is_symlink() {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    let scheme_path = dir.join(SCHEME_FILE);
    replace(&scheme_path, scheme)?;
    let ours = scheme_path.to_string_lossy();
    let palette = match chosen.own {
        true => chosen.palette,
        false => &ours,
    };
    let style = if chosen.own { chosen.style } else { "Fusion" };
    let mut text = fs::read_to_string(&conf).unwrap_or_default();
    for (key, value) in [
        ("style", style),
        (
            "custom_palette",
            if palette.is_empty() { "false" } else { "true" },
        ),
        ("color_scheme_path", palette),
        ("icon_theme", chosen.icons),
    ] {
        text = set(&text, "Appearance", key, value);
    }
    replace(&conf, &text)
}

fn replace(path: &Path, text: &str) -> io::Result<()> {
    if fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, text)?;
    fs::rename(temporary, path)
}

fn set(text: &str, section: &str, key: &str, value: &str) -> String {
    let header = format!("[{section}]");
    let line = format!("{key}={value}");
    let mut lines: Vec<&str> = text.lines().collect();
    let Some(start) = lines.iter().position(|current| current.trim() == header) else {
        let gap = if text.is_empty() { "" } else { "\n" };
        return format!("{}{gap}{header}\n{line}\n", text.trim_end());
    };
    let end = lines[start + 1..]
        .iter()
        .position(|current| current.starts_with('['))
        .map_or(lines.len(), |offset| start + 1 + offset);
    let existing = (start + 1..end).find(|&index| {
        lines[index]
            .split_once('=')
            .is_some_and(|(name, _)| name.trim() == key)
    });
    match existing {
        Some(index) => lines[index] = &line,
        None => lines.insert(start + 1, &line),
    }
    lines.join("\n") + "\n"
}

fn color_scheme(resolved: &Resolved) -> String {
    let base = resolved.palette();
    let surfaces = resolved.surfaces;
    let roles = |highlight: Rgba, ink: Rgba| {
        [
            ink,
            surfaces.control,
            surfaces.raised,
            surfaces.surface,
            base.line_strong,
            base.line,
            ink,
            resolved.on_accent,
            ink,
            surfaces.surface,
            surfaces.window,
            base.scrim,
            highlight,
            resolved.on_accent,
            resolved.link,
            resolved.link,
            surfaces.sunken,
            surfaces.window,
            surfaces.raised,
            base.ink_strong,
            base.ink_muted,
            highlight,
        ]
        .map(argb)
        .join(", ")
    };
    format!(
        "[ColorScheme]\nactive_colors={}\ninactive_colors={}\ndisabled_colors={}\n",
        roles(resolved.accent, base.ink_strong),
        roles(base.accent_inactive, base.ink_strong),
        roles(base.accent_inactive, base.ink_faint),
    )
}

fn argb(color: Rgba) -> String {
    let [r, g, b, a] = color.to_rgba8();
    format!("#{a:02x}{r:02x}{g:02x}{b:02x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_a_key_replaces_it_in_its_section_and_keeps_the_rest() {
        let text = "[Appearance]\nstyle=Breeze\nicon_theme=Papirus\n\n[Fonts]\nicon_theme=x\n";
        let text = set(text, "Appearance", "icon_theme", "breeze");
        let text = set(&text, "Appearance", "custom_palette", "true");
        assert_eq!(
            text,
            "[Appearance]\ncustom_palette=true\nstyle=Breeze\nicon_theme=breeze\n\n[Fonts]\nicon_theme=x\n"
        );
    }

    #[test]
    fn setting_a_key_in_a_missing_section_appends_the_section() {
        assert_eq!(set("", "Appearance", "a", "1"), "[Appearance]\na=1\n");
        assert_eq!(
            set("[Fonts]\nb=2\n", "Appearance", "a", "1"),
            "[Fonts]\nb=2\n[Appearance]\na=1\n"
        );
    }

    #[test]
    fn the_scheme_lists_every_qt_role_in_each_group() {
        let scheme = color_scheme(&resolve(&Default::default(), None, false));
        for group in ["active_colors", "inactive_colors", "disabled_colors"] {
            let line = scheme.lines().find(|line| line.starts_with(group)).unwrap();
            assert_eq!(line.split(", ").count(), 22, "{group}");
        }
    }
}
