use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex, PoisonError};

use bk::extension::connection;
use ctappearance::desktop_entry::{self, DesktopAction, DesktopEntry};
use ctappearance::icon_theme::{self, Icons};
use ctappearance::{file_uri, language, xdg};
use zbus::zvariant::Value;

pub const FUSHI: &str = "org.malaysia.Fushi";
pub const APPS: &str = "org.malaysia.Apps";
const APPLICATION: &str = "org.freedesktop.Application";
const ICON_PIXELS: u32 = 256;
const MOST_FOUND_ICONS: usize = 1024;

#[derive(Clone, PartialEq)]
pub struct App {
    pub name: String,
    pub id: String,
    pub entry: DesktopEntry,
}

impl App {
    pub fn find(id: &str) -> Option<App> {
        if id.contains('/') {
            return None;
        }
        let file = format!("applications/{id}.desktop");
        let (path, text) = data_dirs().find_map(|dir| {
            let path = dir.join(&file);
            std::fs::read_to_string(&path).ok().map(|text| (path, text))
        })?;
        let languages = language::requested_languages(None, language::locale_languages);
        let entry = DesktopEntry::parse(format!("{id}.desktop"), path, &text, &languages)?;
        Some(App {
            name: entry.name.clone(),
            id: id.to_owned(),
            entry,
        })
    }

    pub fn installed() -> Vec<App> {
        let languages = language::requested_languages(None, language::locale_languages);
        let mut entries = Vec::new();
        for applications in data_dirs().map(|dir| dir.join("applications")) {
            let mut folders = vec![applications.clone()];
            while let Some(folder) = folders.pop() {
                for file in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                    let path = file.path();
                    if path.is_dir() {
                        folders.push(path);
                    } else if path
                        .extension()
                        .is_some_and(|extension| extension == "desktop")
                        && let Some(id) = desktop_entry::id(&applications, &path)
                        && let Ok(text) = std::fs::read_to_string(&path)
                    {
                        entries.push(
                            DesktopEntry::parse(id.clone(), path.clone(), &text, &languages)
                                .unwrap_or_else(|| DesktopEntry::shadow(id, path)),
                        );
                    }
                }
            }
        }
        let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let desktops: Vec<String> = desktops.split(':').map(str::to_owned).collect();
        desktop_entry::listed(&entries, &desktops)
            .into_iter()
            .map(|entry| App {
                name: entry.name.clone(),
                id: entry.id.trim_end_matches(".desktop").to_owned(),
                entry: entry.clone(),
            })
            .collect()
    }

    pub fn icon(&self) -> Option<PathBuf> {
        themed_icon(self.entry.icon.as_deref()?)
    }

    pub fn icon_document(&self) -> Option<PathBuf> {
        let name = self.entry.icon.as_deref()?;
        data_dirs()
            .map(|dir| dir.join(format!("icons/hicolor/scalable/apps/{name}.icon")))
            .find(|path| path.join("icon.json").is_file())
    }

    pub fn open(&self, files: &[PathBuf]) {
        self.open_then(files, || {});
    }

    pub fn open_then(&self, files: &[PathBuf], ended: impl FnOnce() + Send + 'static) {
        self.launch(files, None, ended);
    }

    pub fn open_action(&self, action: &DesktopAction) {
        let app = App {
            entry: DesktopEntry {
                exec: action.exec.clone(),
                ..self.entry.clone()
            },
            ..self.clone()
        };
        app.launch(&[], Some(action.id.clone()), || {});
    }

    fn launch(
        &self,
        files: &[PathBuf],
        action: Option<String>,
        ended: impl FnOnce() + Send + 'static,
    ) {
        let (app, files) = (self.clone(), files.to_vec());
        let token = bk::portal::activation_token(&self.id);
        std::thread::spawn(move || {
            let token = async_io::block_on(token);
            let bus = app
                .entry
                .dbus_activatable
                .then(|| async_io::block_on(connection()).ok())
                .flatten();
            match bus {
                Some(bus) => {
                    if let Err(error) = async_io::block_on(app.activate(
                        &bus,
                        &files,
                        action.as_deref(),
                        token.as_deref(),
                    )) {
                        eprintln!("{} did not open: {error}", app.name);
                        ended();
                    }
                }
                None => {
                    app.execute(&files, token.as_deref());
                    ended();
                }
            }
        });
    }

    async fn activate(
        &self,
        bus: &zbus::Connection,
        files: &[PathBuf],
        action: Option<&str>,
        token: Option<&str>,
    ) -> zbus::Result<()> {
        let (name, path) = (Some(self.id.as_str()), object_path(&self.id));
        let platform_data: HashMap<&str, Value> = token
            .into_iter()
            .flat_map(|token| [("activation-token", token), ("desktop-startup-id", token)])
            .map(|(key, token)| (key, Value::from(token)))
            .collect();
        if let Some(action) = action {
            bus.call_method(
                name,
                path.as_str(),
                Some(APPLICATION),
                "ActivateAction",
                &(action, Vec::<Value>::new(), platform_data),
            )
            .await
            .map(drop)
        } else if files.is_empty() {
            bus.call_method(
                name,
                path.as_str(),
                Some(APPLICATION),
                "Activate",
                &(platform_data,),
            )
            .await
            .map(drop)
        } else {
            let uris: Vec<String> = files.iter().map(|file| file_uri(file)).collect();
            bus.call_method(
                name,
                path.as_str(),
                Some(APPLICATION),
                "Open",
                &(uris, platform_data),
            )
            .await
            .map(drop)
        }
    }

    fn execute(&self, files: &[PathBuf], token: Option<&str>) {
        let started: Vec<_> = self
            .entry
            .command_lines(files)
            .into_iter()
            .map(|argv| {
                let mut command = Command::new(&argv[0]);
                if let Some(token) = token {
                    command
                        .env("XDG_ACTIVATION_TOKEN", token)
                        .env("DESKTOP_STARTUP_ID", token);
                }
                let child = command.args(&argv[1..]).spawn()?;
                if let Err(error) = async_io::block_on(own_scope(&self.id, child.id())) {
                    eprintln!("{} stays in the shell's unit: {error}", self.name);
                }
                Ok(child)
            })
            .collect();
        for child in started {
            match child.and_then(|mut child| child.wait()) {
                Ok(status) if !status.success() => {
                    eprintln!("{} ({}) ended with {status}", self.name, self.entry.exec)
                }
                Ok(_) => {}
                Err(error) => eprintln!("{} did not open: {error}", self.name),
            }
        }
    }

    pub fn force_quit(&self) {
        let Some(argv) = self.entry.command_lines(&[]).into_iter().next() else {
            return;
        };
        let own = std::process::id().to_string();
        let session: Vec<Vec<u8>> = ["WAYLAND_DISPLAY", "XDG_RUNTIME_DIR"]
            .iter()
            .map(|name| format!("{name}={}", std::env::var(name).unwrap_or_default()).into_bytes())
            .collect();
        for process in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            let pid = process.file_name();
            let Some(pid) = pid
                .to_str()
                .filter(|pid| pid.bytes().all(|byte| byte.is_ascii_digit()))
            else {
                continue;
            };
            let command = std::fs::read(process.path().join("cmdline")).unwrap_or_default();
            let environ = std::fs::read(process.path().join("environ")).unwrap_or_default();
            let ours = session.iter().all(|variable| {
                environ
                    .split(|byte| *byte == 0)
                    .any(|entry| entry == variable.as_slice())
            });
            if runs_command(&command, &argv) && ours && pid != own {
                let _ = std::process::Command::new("kill")
                    .args(["-KILL", pid])
                    .status();
            }
        }
    }
}

fn runs_command(command: &[u8], argv: &[OsString]) -> bool {
    let mut running = command.split(|byte| *byte == 0);
    let Some((first, rest)) = argv.split_first() else {
        return false;
    };
    running.next().and_then(program) == program(first.as_bytes())
        && rest
            .iter()
            .all(|argument| running.next() == Some(argument.as_bytes()))
}

fn program(path: &[u8]) -> Option<&std::ffi::OsStr> {
    Path::new(std::ffi::OsStr::from_bytes(path)).file_name()
}

fn object_path(id: &str) -> String {
    format!("/{}", id.replace('.', "/").replace('-', "_"))
}

fn data_dirs() -> impl Iterator<Item = PathBuf> {
    xdg::data_home().into_iter().chain(xdg::data_dirs())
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

async fn own_scope(id: &str, pid: u32) -> zbus::Result<()> {
    let unit = format!("app-malaysia-{}-{pid}.scope", unit_name_escape(id));
    let properties = [("PIDs", Value::from(vec![pid]))];
    let auxiliary: [(&str, [(&str, Value); 0]); 0] = [];
    connection()
        .await?
        .call_method(
            Some("org.freedesktop.systemd1"),
            "/org/freedesktop/systemd1",
            Some("org.freedesktop.systemd1.Manager"),
            "StartTransientUnit",
            &(unit, "fail", properties, auxiliary),
        )
        .await
        .map(drop)
}

fn unit_name_escape(id: &str) -> String {
    id.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'_' | b':' => {
                (byte as char).to_string()
            }
            _ => format!("\\x{byte:02x}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn force_quit_matches_the_whole_command_not_just_its_interpreter() {
        let script = ["python3".into(), "/usr/share/foo/foo.py".into()];
        assert!(runs_command(
            b"/usr/bin/python3\0/usr/share/foo/foo.py\0--x\0",
            &script
        ));
        assert!(!runs_command(
            b"/usr/bin/python3\0/home/u/ide.py\0",
            &script
        ));
        assert!(!runs_command(b"/usr/bin/python3\0", &script));
        assert!(runs_command(
            b"/usr/lib/firefox/firefox\0-contentproc\0",
            &["firefox".into()]
        ));
        assert!(!runs_command(b"", &["firefox".into()]));
    }
}
