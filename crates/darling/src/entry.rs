use crate::bundle::{App, start_of};
use crate::icns;
use ctappearance::{replace_file, xdg};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const OWNER: &str = "X-Malaysia-Darling-Bundle";
const ICON_BYTES: u64 = 64 << 20;

#[derive(Debug, PartialEq)]
pub enum Change {
    Added(String),
    Taken(String),
    Removed(String),
}

fn escaped(value: &str) -> String {
    value.replace('\\', r"\\").replace('\n', r"\n")
}

fn quoted(argument: &str) -> String {
    let mut quoted = String::from('"');
    for char in argument.chars() {
        match char {
            '"' | '`' | '$' | '\\' => quoted.extend(['\\', char]),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(char),
        }
    }
    quoted + "\""
}

fn text(app: &App, icon: Option<&Path>, comment: &str) -> Option<String> {
    let bundle = app.bundle.to_str()?;
    let icon = match icon {
        Some(icon) => format!("Icon={}\n", escaped(icon.to_str()?)),
        None => String::new(),
    };
    Some(format!(
        "[Desktop Entry]\nType=Application\nName={}\nComment={}\nExec={}\n{icon}{OWNER}={}\n",
        escaped(&app.name),
        escaped(comment),
        escaped(&format!("malaysia-darling open {} %F", quoted(bundle))),
        escaped(bundle),
    ))
}

fn owner(entry: &str) -> Option<PathBuf> {
    let groups = xdg::key_file(entry);
    let bundle = xdg::group(&groups, "Desktop Entry")?.get(OWNER)?;
    Some(PathBuf::from(xdg::unescape(bundle)))
}

fn with_extension(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|found| found.eq_ignore_ascii_case(extension))
        })
        .collect();
    paths.sort();
    paths
}

pub fn sync(
    folders: &[PathBuf],
    data_home: &Path,
    system_data_dirs: &[PathBuf],
    comment: impl Fn(&App) -> String,
) -> io::Result<Vec<Change>> {
    let applications = data_home.join("applications");
    let icons = data_home.join("malaysia-darling");
    let mut changes = Vec::new();
    for entry in with_extension(&applications, "desktop") {
        let gone = fs::read_to_string(&entry)
            .ok()
            .and_then(|entry| owner(&entry))
            .is_some_and(|bundle| !bundle.exists());
        if let (true, Some(id)) = (gone, entry.file_stem().and_then(|id| id.to_str())) {
            fs::remove_file(&entry)?;
            let _ = fs::remove_file(icons.join(format!("{id}.png")));
            changes.push(Change::Removed(id.to_owned()));
        }
    }
    let bundles = folders
        .iter()
        .flat_map(|folder| with_extension(folder, "app"));
    for app in bundles.filter_map(|bundle| App::read(&bundle)) {
        let file = format!("{}.desktop", app.id);
        let entry = applications.join(&file);
        let old = fs::read_to_string(&entry).ok();
        let taken = old
            .as_deref()
            .is_some_and(|old| owner(old).as_deref() != Some(app.bundle.as_path()))
            || system_data_dirs
                .iter()
                .any(|dir| dir.join("applications").join(&file).exists());
        if taken {
            changes.push(Change::Taken(app.name));
            continue;
        }
        let icon = app.icon.as_deref().and_then(|icon| {
            let png = icons.join(format!("{}.png", app.id));
            let icns = start_of(icon, ICON_BYTES)?;
            replace_file(&png, icns::largest_png(&icns)?, 0o644).ok()?;
            Some(png)
        });
        let Some(new) = text(&app, icon.as_deref(), &comment(&app)) else {
            continue;
        };
        if old.as_deref() != Some(&new) {
            replace_file(&entry, new.as_bytes(), 0o644)?;
            changes.push(Change::Added(app.name));
        }
    }
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bundle::tests::{ARM64_PROGRAM, bundle, folder, info};
    use ctappearance::desktop_entry::DesktopEntry;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\x01\0\0\0\x01\0";

    fn icns() -> Vec<u8> {
        let mut icns = b"icns\0\0\0\0ic08".to_vec();
        icns.extend_from_slice(&(PNG.len() as u32 + 8).to_be_bytes());
        icns.extend_from_slice(PNG);
        icns
    }

    fn named(name: &str, program: &str) -> String {
        info(&format!(
            "<key>CFBundleName</key><string>{name}</string>\
             <key>CFBundleExecutable</key><string>{program}</string>"
        ))
    }

    #[test]
    fn syncing_writes_an_entry_the_desktop_can_run_keeps_foreign_entries_and_removes_gone_apps() {
        let home = folder(r#"sync "we$ird" 100% \x"#);
        let (apps, data, system) = (home.join("Apps"), home.join("data"), home.join("system"));
        let pad = bundle(
            &apps,
            "Text Pad.app",
            &named("Text Pad", "textpad"),
            &[
                ("MacOS/textpad", ARM64_PROGRAM),
                ("Resources/Pad.icns", &icns()),
            ],
        );
        bundle(&apps, "Fox.app", &named("Fox", "firefox"), &[]);
        bundle(&apps, "Term.app", &named("Term", "foot"), &[]);
        let foreign = data.join("applications/firefox.desktop");
        fs::create_dir_all(system.join("applications")).unwrap();
        fs::create_dir_all(foreign.parent().unwrap()).unwrap();
        fs::write(
            &foreign,
            "[Desktop Entry]\nType=Application\nExec=firefox\n",
        )
        .unwrap();
        fs::write(system.join("applications/foot.desktop"), "").unwrap();
        let sync = || {
            sync(
                std::slice::from_ref(&apps),
                &data,
                std::slice::from_ref(&system),
                |_| "macOS app".to_owned(),
            )
            .unwrap()
        };

        assert_eq!(
            sync(),
            [
                Change::Taken("Fox".to_owned()),
                Change::Taken("Term".to_owned()),
                Change::Added("Text Pad".to_owned()),
            ]
        );
        let path = data.join("applications/textpad.desktop");
        let icon = data.join("malaysia-darling/textpad.png");
        let entry = DesktopEntry::parse(
            "textpad".to_owned(),
            path.clone(),
            &fs::read_to_string(&path).unwrap(),
            &[],
        )
        .unwrap();
        assert_eq!(
            (entry.name.as_str(), entry.comment.as_deref()),
            ("Text Pad", Some("macOS app"))
        );
        assert_eq!(entry.icon.as_deref(), icon.to_str());
        assert_eq!(
            entry.command_lines(&[]),
            [[
                "malaysia-darling".into(),
                "open".into(),
                pad.clone().into_os_string()
            ]]
        );
        assert_eq!(fs::read(&icon).unwrap(), PNG);
        assert_eq!(
            sync(),
            [
                Change::Taken("Fox".to_owned()),
                Change::Taken("Term".to_owned())
            ]
        );

        fs::remove_dir_all(&pad).unwrap();
        fs::remove_dir_all(apps.join("Fox.app")).unwrap();
        fs::remove_dir_all(apps.join("Term.app")).unwrap();
        assert_eq!(sync(), [Change::Removed("textpad".to_owned())]);
        assert!(!path.exists() && !icon.exists() && foreign.exists());
        fs::remove_dir_all(home).unwrap();
    }
}
