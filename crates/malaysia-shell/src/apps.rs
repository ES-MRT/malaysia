use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::JoinHandle;

use bk::extension::connection;
use ctappearance::desktop_entry::{DesktopAction, DesktopEntry};
use ctappearance::file_uri;
use cursetools::apps::data_dirs;
pub use cursetools::apps::{generic_icon, themed_icon};
use zbus::zvariant::Value;

pub const FUSHI: &str = "org.malaysia.Fushi";
pub const SETTINGS: &str = "org.malaysia.Settings";
pub const APPS: &str = "org.malaysia.Apps";
const APPLICATION: &str = "org.freedesktop.Application";

#[derive(Clone, PartialEq)]
pub struct App {
    pub name: String,
    pub id: String,
    pub entry: DesktopEntry,
}

impl From<DesktopEntry> for App {
    fn from(entry: DesktopEntry) -> App {
        App {
            name: entry.name.clone(),
            id: entry.id.trim_end_matches(".desktop").to_owned(),
            entry,
        }
    }
}

impl App {
    pub fn find(id: &str) -> Option<App> {
        cursetools::apps::entry(id).map(App::from)
    }

    pub fn installed() -> Vec<App> {
        cursetools::apps::installed()
            .into_iter()
            .map(App::from)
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

    pub fn picture(&self) -> Option<PathBuf> {
        self.icon_document()
            .or_else(|| self.icon())
            .or_else(generic_icon)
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

    pub fn open_without_token(&self, files: &[PathBuf]) -> JoinHandle<()> {
        self.start(files, None, std::future::ready(None), || {})
    }

    fn launch(
        &self,
        files: &[PathBuf],
        action: Option<String>,
        ended: impl FnOnce() + Send + 'static,
    ) {
        self.start(files, action, bk::portal::activation_token(&self.id), ended);
    }

    fn start(
        &self,
        files: &[PathBuf],
        action: Option<String>,
        token: impl Future<Output = Option<String>> + Send + 'static,
        ended: impl FnOnce() + Send + 'static,
    ) -> JoinHandle<()> {
        let (app, files) = (self.clone(), files.to_vec());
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
        })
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
            if (runs_command(&command, &argv) || is_named(&command, &self.id)) && ours && pid != own
            {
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

fn is_named(command: &[u8], id: &str) -> bool {
    command.split(|byte| *byte == 0).next().and_then(program) == Some(std::ffi::OsStr::new(id))
}

fn program(path: &[u8]) -> Option<&std::ffi::OsStr> {
    Path::new(std::ffi::OsStr::from_bytes(path)).file_name()
}

fn object_path(id: &str) -> String {
    format!("/{}", id.replace('.', "/").replace('-', "_"))
}

async fn own_scope(id: &str, pid: u32) -> zbus::Result<()> {
    let unit = format!("app-malaysia-{}-{pid}.scope", unit_name_escape(id));
    let properties = vec![("PIDs", Value::from(vec![pid]))];
    let auxiliary: Vec<(&str, Vec<(&str, Value)>)> = Vec::new();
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

    #[test]
    fn force_quit_finds_an_app_its_launcher_left_running_by_the_name_of_its_program() {
        assert!(is_named(
            b"/Volumes/SystemRoot/Applications/Text Edit.app/Contents/MacOS/Text Edit\0\0",
            "Text Edit"
        ));
        assert!(!is_named(
            b"/usr/bin/malaysia-darling\0open\0Text Edit\0",
            "Text Edit"
        ));
        assert!(!is_named(b"", ""));
    }
}
