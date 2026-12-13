use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;

use bk::extension::connection;
use ctappearance::desktop_entry::DesktopEntry;
use ctappearance::icon_theme::{self, Icons};
use ctappearance::{file_uri, language, xdg};
use zbus::zvariant::Value;

pub const FUSHI: &str = "org.malaysia.Fushi";
const APPLICATION: &str = "org.freedesktop.Application";
const ICON_PIXELS: u32 = 256;

#[derive(Clone)]
pub struct App {
    pub name: String,
    id: String,
    entry: DesktopEntry,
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
        let (app, files) = (self.clone(), files.to_vec());
        std::thread::spawn(move || {
            let bus = app
                .entry
                .dbus_activatable
                .then(|| async_io::block_on(connection()).ok())
                .flatten();
            match bus {
                Some(bus) => {
                    if let Err(error) = async_io::block_on(app.activate(&bus, &files)) {
                        eprintln!("{} did not open: {error}", app.name);
                    }
                }
                None => app.execute(&files),
            }
        });
    }

    async fn activate(&self, bus: &zbus::Connection, files: &[PathBuf]) -> zbus::Result<()> {
        let (name, path) = (Some(self.id.as_str()), object_path(&self.id));
        let platform_data = HashMap::<&str, Value>::new();
        if files.is_empty() {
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

    fn execute(&self, files: &[PathBuf]) {
        for argv in self.entry.command_lines(files) {
            let exited = Command::new(&argv[0]).args(&argv[1..]).status();
            match exited {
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
