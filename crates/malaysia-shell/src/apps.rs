use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;

use bk::extension::connection;
use ctappearance::desktop_entry::{self, DesktopAction, DesktopEntry};
use ctappearance::icon_theme::{self, Icons};
use ctappearance::{file_uri, language, xdg};
use zbus::zvariant::Value;

pub const FUSHI: &str = "org.malaysia.Fushi";
pub const APPS: &str = "org.malaysia.Apps";
const APPLICATION: &str = "org.freedesktop.Application";
const ICON_PIXELS: u32 = 256;

#[derive(Clone, PartialEq)]
pub struct App {
    pub name: String,
    pub id: String,
    pub entry: DesktopEntry,
}

impl App {
    pub fn find(id: &str) -> Option<App> {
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
                command.args(&argv[1..]).spawn()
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
}

fn object_path(id: &str) -> String {
    format!("/{}", id.replace('.', "/").replace('-', "_"))
}

fn data_dirs() -> impl Iterator<Item = PathBuf> {
    xdg::data_home().into_iter().chain(xdg::data_dirs())
}

pub fn themed_icon(name: &str) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(PathBuf::from(name));
    }
    Icons::new(icon_theme::base_dirs()).find(
        &[name],
        ICON_PIXELS,
        1,
        icon_theme::user_theme().as_deref(),
    )
}
