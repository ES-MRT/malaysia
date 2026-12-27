use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;

use sctk::reexports::calloop::channel::Sender;
use zbus::fdo;
use zbus::message::Header;
use zbus::names::WellKnownName;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

pub enum Request {
    Show(PathBuf, mpsc::Sender<bool>),
    SaveScene,
}

const SUCCESS: u32 = 0;
const FAILED: u32 = 2;
const PATH: &str = "/org/freedesktop/portal/desktop";
const SCENE_PATH: &str = "/org/malaysia/Wallpaper";
const SETTINGS_APPS: [&str; 1] = ["org.malaysia.Settings"];
const INTERACTIVE: &str = "interactive";
const FRONTEND: WellKnownName<'static> =
    WellKnownName::from_static_str_unchecked("org.freedesktop.portal.Desktop");

struct Portal(Sender<Request>);

#[zbus::interface(name = "org.freedesktop.impl.portal.Wallpaper")]
impl Portal {
    #[zbus(name = "SetWallpaperURI")]
    #[allow(clippy::too_many_arguments)]
    async fn set_wallpaper_uri(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
        _handle: OwnedObjectPath,
        app_id: &str,
        _parent_window: &str,
        uri: &str,
        options: HashMap<String, OwnedValue>,
    ) -> fdo::Result<u32> {
        let frontend = fdo::DBusProxy::new(bus)
            .await?
            .get_name_owner(FRONTEND.into())
            .await?;
        if header.sender() != Some(frontend.inner()) {
            return Err(fdo::Error::AccessDenied(
                "only the desktop portal may ask".to_owned(),
            ));
        }
        let non_interactive = options
            .get(INTERACTIVE)
            .and_then(|value| (**value).downcast_ref::<u32>().ok())
            != Some(1);
        if non_interactive && !SETTINGS_APPS.contains(&app_id) {
            return Ok(FAILED);
        }
        let set_on = options
            .get("set-on")
            .and_then(|value| <&str>::try_from(&**value).ok());
        let Some(path) = ctappearance::file_path(uri).filter(|_| sets_background(set_on)) else {
            return Ok(FAILED);
        };
        let (reply, shown) = mpsc::channel();
        if self.0.send(Request::Show(path, reply)).is_ok() && shown.recv() == Ok(true) {
            Ok(SUCCESS)
        } else {
            Ok(FAILED)
        }
    }
}

struct Scene(Sender<Request>);

#[zbus::interface(name = "org.malaysia.Wallpaper")]
impl Scene {
    fn save_scene(&self) {
        let _ = self.0.send(Request::SaveScene);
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
        .serve_at(SCENE_PATH, Scene(requests.clone()))?
        .serve_at(PATH, Portal(requests))?
        .build()
}
