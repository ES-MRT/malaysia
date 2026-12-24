use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};

use ctappearance::{Resolved, load_appearance, load_dominant, resolve};
use ctdesign::{BODY, Font, MONO, Rgba};
use malaysia_config::OtherDesktops;
use zbus::zvariant::Value;

pub const NAMESPACE: &str = "org.malaysia.qt";
const GROUPS: [&str; 3] = ["active-colors", "inactive-colors", "disabled-colors"];
const QT_LIGHT: u32 = 1;
const QT_DARK: u32 = 2;
const PALETTE_FILE_LIMIT: u64 = 64 * 1024;

pub fn values() -> Vec<(&'static str, Value<'static>)> {
    vec![("theme", theme(None).into())]
}

pub fn behind(key: &str) -> Option<Value<'static>> {
    let rgb = u32::from_str_radix(key.strip_prefix("theme-")?, 16).ok()?;
    let [_, red, green, blue] = rgb.to_be_bytes();
    Some(theme(Some(Rgba::rgb8(red, green, blue))).into())
}

fn theme(behind: Option<Rgba>) -> HashMap<&'static str, Value<'static>> {
    let appearance = load_appearance();
    let dominant = load_dominant();
    let resolved = resolve(&appearance, dominant, false);
    let resolved = match behind.or(dominant) {
        Some(wallpaper) => resolved.behind_window(wallpaper),
        None => resolved,
    };
    let desktops = OtherDesktops::load();
    let dark = resolved.scheme.is_dark();
    let breeze = if dark { "breeze-dark" } else { "breeze" };
    let icons = match (desktops.icon_pack.is_empty(), desktops.own_themes) {
        (false, _) => desktops.icon_pack.clone(),
        (true, true) => or(&desktops.qt_icons, breeze).to_string(),
        (true, false) => breeze.to_string(),
    };
    let (style, palette) = match desktops.own_themes {
        true => (
            or(&desktops.qt_style, "Fusion").to_string(),
            small_regular_file(&desktops.qt_palette)
                .map(|text| palette_file(&text))
                .unwrap_or_default(),
        ),
        false => ("Fusion".to_string(), palette(&resolved)),
    };
    let points = |font: Font| f64::from(font.size) * 0.75 * f64::from(appearance.text_size);
    let mut theme = HashMap::from([
        (
            "color-scheme",
            Value::from(if dark { QT_DARK } else { QT_LIGHT }),
        ),
        ("icon-theme", icons.into()),
        ("style", style.into()),
        ("font", BODY.family.into()),
        ("font-size", points(BODY).into()),
        ("fixed-font", MONO.family.into()),
        ("fixed-font-size", points(MONO).into()),
    ]);
    for (group, colors) in GROUPS.into_iter().zip(palette) {
        theme.insert(group, colors.into());
    }
    theme
}

fn or<'a>(value: &'a str, default: &'a str) -> &'a str {
    if value.is_empty() { default } else { value }
}

fn small_regular_file(path: &str) -> io::Result<String> {
    let mut text = String::new();
    if fs::metadata(path)?.is_file() {
        File::open(path)?
            .take(PALETTE_FILE_LIMIT)
            .read_to_string(&mut text)?;
    }
    Ok(text)
}

fn palette_file(text: &str) -> [Vec<String>; 3] {
    GROUPS.map(|group| {
        let key = format!("{}=", group.replace('-', "_"));
        text.lines()
            .find_map(|line| line.trim().strip_prefix(key.as_str()))
            .map(|colors| {
                colors
                    .split(',')
                    .map(|color| color.trim().to_string())
                    .collect()
            })
            .unwrap_or_default()
    })
}

fn palette(resolved: &Resolved) -> [Vec<String>; 3] {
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
        .map(|color| {
            argb(Rgba {
                a: 1.0,
                ..surfaces.window.mix(color, color.a)
            })
        })
        .to_vec()
    };
    [
        roles(resolved.accent, base.ink_strong),
        roles(base.accent_inactive, base.ink_strong),
        roles(base.accent_inactive, base.ink_faint),
    ]
}

fn argb(color: Rgba) -> String {
    let [r, g, b, a] = color.to_rgba8();
    format!("#{a:02x}{r:02x}{g:02x}{b:02x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_theme_key_with_a_hex_color_reads_as_the_theme_behind_a_window() {
        assert!(behind("theme-336699").is_some());
        assert!(behind("theme").is_none());
        assert!(behind("theme-sky").is_none());
        assert!(behind("icons-336699").is_none());
    }

    #[test]
    fn each_group_lists_every_qt_6_role() {
        for group in palette(&resolve(&Default::default(), None, false)) {
            assert_eq!(group.len(), 22);
        }
    }

    #[test]
    fn a_palette_file_gives_its_three_groups_and_misses_none() {
        let text = "[ColorScheme]\nactive_colors=#ff000000, #ffffffff\ninactive_colors=#ff111111\n";
        assert_eq!(
            palette_file(text),
            [
                vec!["#ff000000".to_string(), "#ffffffff".to_string()],
                vec!["#ff111111".to_string()],
                Vec::new(),
            ]
        );
    }
}
