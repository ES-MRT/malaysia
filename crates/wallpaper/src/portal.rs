use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;

use sctk::reexports::calloop::channel::Sender;
use zbus::fdo;
use zbus::message::Header;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

pub enum Request {
    Show(PathBuf, mpsc::Sender<bool>),
    SaveScene,
}

const SUCCESS: u32 = 0;
const FAILED: u32 = 2;
const PATH: &str = "/org/freedesktop/portal/desktop";
const SCENE_PATH: &str = "/org/malaysia/Wallpaper";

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
        _app_id: &str,
        _parent_window: &str,
        uri: &str,
        options: HashMap<String, OwnedValue>,
    ) -> fdo::Result<u32> {
        config::from_the_portal(bus, &header).await?;
        let Some(path) = desktop_picture(uri, &options) else {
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

fn desktop_picture(uri: &str, options: &HashMap<String, OwnedValue>) -> Option<PathBuf> {
    let option = |key| options.get(key).map(|value| &**value);
    let previewed = option("show-preview").is_some_and(|value| *value == Value::Bool(true));
    let set_on = option("set-on").and_then(|value| <&str>::try_from(value).ok());
    let for_the_desktop = matches!(set_on, None | Some("background" | "both"));
    ctappearance::file_path(uri).filter(|_| for_the_desktop && !previewed)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_taken_unless_it_asks_for_a_preview_or_only_for_the_lock_screen() {
        let taken = |options: &[(&str, Value<'static>)]| {
            let options = options
                .iter()
                .map(|(key, value)| (key.to_string(), value.try_to_owned().unwrap()))
                .collect();
            desktop_picture("file:///home/ana/My%20sea.jpg", &options)
        };
        let sea = Some(PathBuf::from("/home/ana/My sea.jpg"));
        assert_eq!(taken(&[]), sea);
        assert_eq!(
            taken(&[
                ("show-preview", false.into()),
                ("set-on", "background".into())
            ]),
            sea
        );
        assert_eq!(taken(&[("set-on", "both".into())]), sea);
        assert_eq!(taken(&[("show-preview", true.into())]), None);
        assert_eq!(taken(&[("set-on", "lockscreen".into())]), None);
    }
}
