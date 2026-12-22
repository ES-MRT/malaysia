use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ctappearance::Resolved;

use crate::gtk3::replace;
use crate::window_controls;

const STYLESHEET: &str = "malaysia-traffic-lights.css";
const IMPORT: &str = "@import url(\"malaysia-traffic-lights.css\");";
const USER_CHROME: &str =
    "user_pref(\"toolkit.legacyUserProfileCustomizations.stylesheets\", true);";

pub fn sync(light: &Resolved, dark: &Resolved) {
    let css = window_controls::firefox_css(&light.traffic_lights, &dark.traffic_lights);
    for profile in profiles() {
        if let Err(error) = install(&profile, &css) {
            tracing::warn!(%error, profile = %profile.display(), "Firefox was not given the traffic lights");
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
    with_line(&chrome.join("userChrome.css"), IMPORT, |line, rest| {
        format!("{line}\n{rest}")
    })?;
    with_line(&profile.join("user.js"), USER_CHROME, |line, rest| {
        format!(
            "{rest}{}{line}\n",
            if rest.ends_with('\n') || rest.is_empty() {
                ""
            } else {
                "\n"
            }
        )
    })
}

fn with_line(path: &Path, line: &str, add: impl Fn(&str, &str) -> String) -> io::Result<()> {
    if path.is_symlink() {
        return Ok(());
    }
    let text = fs::read_to_string(path).unwrap_or_default();
    if text.lines().any(|existing| existing.trim() == line) {
        return Ok(());
    }
    replace(path, &add(line, &text))
}
