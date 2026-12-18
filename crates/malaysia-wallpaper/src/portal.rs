use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;

use sctk::reexports::calloop::channel::Sender;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

pub type Request = (PathBuf, mpsc::Sender<bool>);

const SUCCESS: u32 = 0;
const FAILED: u32 = 2;
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS_APPS: [&str; 1] = ["org.malaysia.Settings"];
const INTERACTIVE: &str = "interactive";

struct Portal(Sender<Request>);

#[zbus::interface(name = "org.freedesktop.impl.portal.Wallpaper")]
impl Portal {
    #[zbus(name = "SetWallpaperURI")]
    fn set_wallpaper_uri(
        &self,
        _handle: OwnedObjectPath,
        app_id: &str,
        _parent_window: &str,
        uri: &str,
        options: HashMap<String, OwnedValue>,
    ) -> u32 {
        let non_interactive = options
            .get(INTERACTIVE)
            .and_then(|value| (**value).downcast_ref::<u32>().ok())
            != Some(1);
        if non_interactive && !SETTINGS_APPS.contains(&app_id) {
            return FAILED;
        }
        let set_on = options
            .get("set-on")
            .and_then(|value| <&str>::try_from(&**value).ok());
        let Some(path) = ctappearance::file_path(uri).filter(|_| sets_background(set_on)) else {
            return FAILED;
        };
        let (reply, shown) = mpsc::channel();
        if self.0.send((path, reply)).is_ok() && shown.recv() == Ok(true) {
            SUCCESS
        } else {
            FAILED
        }
    }
}

fn sets_background(set_on: Option<&str>) -> bool {
    matches!(set_on, None | Some("background" | "both"))
}

pub fn serve(requests: Sender<Request>) -> zbus::Result<zbus::blocking::Connection> {
    zbus::blocking::connection::Builder::session()?
        .name("org.freedesktop.impl.portal.desktop.malaysia")?
        .allow_name_replacements(true)
        .replace_existing_names(true)
        .serve_at(PATH, Portal(requests))?
        .build()
}
