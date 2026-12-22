use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ctappearance::Resolved;
use malaysia_config::OtherDesktops;

use crate::gtk3::replace;
use crate::window_controls;

const STYLESHEET: &str = "malaysia-traffic-lights.css";
const IMPORT: &str = "@import url(\"malaysia-traffic-lights.css\");";
const PREF: &str = "user_pref(\"toolkit.legacyUserProfileCustomizations.stylesheets\", true);";
const MARK: &str = " // added by Malaysia for its traffic lights";

#[derive(Clone, Copy)]
enum Edge {
    First,
    Last,
}

pub fn sync(light: &Resolved, dark: &Resolved) {
    let shown = OtherDesktops::load().firefox_traffic_lights;
    let css = window_controls::firefox_css(&light.traffic_lights, &dark.traffic_lights);
    for profile in profiles() {
        let result = match shown {
            true => install(&profile, &css),
            false => uninstall(&profile),
        };
        if let Err(error) = result {
            tracing::warn!(%error, profile = %profile.display(), "Firefox's traffic lights were not updated");
        }
    }
}

fn profiles() -> Vec<PathBuf> {
    let roots = [
        ctappearance::xdg::config_home().map(|config| config.join("mozilla/firefox")),
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".mozilla/firefox")),
    ];
    roots
        .into_iter()
        .flatten()
        .filter_map(|root| fs::read_dir(root).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|profile| profile.join("prefs.js").is_file())
        .collect()
}

fn install(profile: &Path, css: &str) -> io::Result<()> {
    let chrome = profile.join("chrome");
    replace(&chrome.join(STYLESHEET), css)?;
    edit(&chrome.join("userChrome.css"), |text| {
        with_line(text, IMPORT, Edge::First)
    })?;
    let enabled = fs::read_to_string(profile.join("prefs.js"))
        .is_ok_and(|prefs| prefs.lines().any(|line| line == PREF));
    if enabled && !has_line(&profile.join("user.js"), &marked()) {
        return Ok(());
    }
    edit(&profile.join("user.js"), |text| {
        with_line(text, &marked(), Edge::Last)
    })
}

fn marked() -> String {
    format!("{PREF}{MARK}")
}

fn has_line(path: &Path, line: &str) -> bool {
    fs::read_to_string(path).is_ok_and(|text| text.lines().any(|existing| existing == line))
}

fn running(profile: &Path) -> bool {
    fs::symlink_metadata(profile.join("lock")).is_ok()
}

fn uninstall(profile: &Path) -> io::Result<()> {
    let chrome = profile.join("chrome");
    let removed = match fs::remove_file(chrome.join(STYLESHEET)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        result => result.is_ok(),
    };
    edit(&chrome.join("userChrome.css"), |text| {
        without_line(text?, IMPORT, Edge::First)
    })?;
    if removed && fs::read_dir(&chrome).is_ok_and(|mut entries| entries.next().is_none()) {
        fs::remove_dir(&chrome)?;
    }
    let user_js = profile.join("user.js");
    if !has_line(&user_js, &marked()) || running(profile) {
        return Ok(());
    }
    edit(&profile.join("prefs.js"), |text| {
        let text = text?;
        text.lines()
            .any(|line| line == PREF)
            .then(|| Some(text.replacen(&format!("{PREF}\n"), "", 1)))
    })?;
    edit(&user_js, |text| without_line(text?, &marked(), Edge::Last))
}

fn edit(path: &Path, change: impl Fn(Option<&str>) -> Option<Option<String>>) -> io::Result<()> {
    if path.is_symlink() {
        return Ok(());
    }
    let text = fs::read_to_string(path).ok();
    match change(text.as_deref()) {
        None => Ok(()),
        Some(Some(text)) => replace(path, &text),
        Some(None) => fs::remove_file(path),
    }
}

fn joined(line: &str, edge: Edge) -> String {
    match edge {
        Edge::First => format!("{line}\n"),
        Edge::Last => format!("\n{line}"),
    }
}

fn with_line(text: Option<&str>, line: &str, edge: Edge) -> Option<Option<String>> {
    let Some(text) = text else {
        return Some(Some(line.to_string()));
    };
    if text.lines().any(|existing| existing == line) {
        return None;
    }
    let added = joined(line, edge);
    Some(Some(match edge {
        Edge::First => added + text,
        Edge::Last => text.to_string() + &added,
    }))
}

fn without_line(text: &str, line: &str, edge: Edge) -> Option<Option<String>> {
    if text == line {
        return Some(None);
    }
    let added = joined(line, edge);
    text.contains(&added)
        .then(|| Some(text.replacen(&added, "", 1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taking_a_line_away_gives_back_the_file_as_it_was_byte_for_byte_or_no_file() {
        for edge in [Edge::First, Edge::Last] {
            for original in [
                None,
                Some(""),
                Some("a {}"),
                Some("a {}\n"),
                Some("\n\nb {}\n"),
            ] {
                let added = with_line(original, "ours", edge).unwrap();
                let added = added.as_deref().unwrap();
                assert_eq!(with_line(Some(added), "ours", edge), None);
                let restored = without_line(added, "ours", edge).unwrap();
                assert_eq!(restored.as_deref(), original);
            }
            assert_eq!(without_line("a {}\n", "ours", edge), None);
        }
    }
}
