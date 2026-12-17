use std::collections::HashMap;
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use ctappearance::{load_appearance, load_bar_luma, load_dominant, store_wallpaper_state};
use malaysia_config::{Change, Watch};
use sctk::reexports::calloop::channel::Sender;
use sctk::reexports::calloop::generic::Generic;
use sctk::reexports::calloop::timer::{TimeoutAction, Timer};
use sctk::reexports::calloop::{Interest, LoopHandle, Mode, PostAction};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

pub type Request = (PathBuf, mpsc::Sender<bool>);

const SUCCESS: u32 = 0;
const FAILED: u32 = 2;
const PATH: &str = "/org/freedesktop/portal/desktop";
const CLOCK_CHECK: Duration = Duration::from_secs(60);

struct Portal(Sender<Request>);

#[zbus::interface(name = "org.freedesktop.impl.portal.Wallpaper")]
impl Portal {
    #[zbus(name = "SetWallpaperURI")]
    fn set_wallpaper_uri(
        &self,
        _handle: OwnedObjectPath,
        _app_id: &str,
        _parent_window: &str,
        uri: &str,
        options: HashMap<String, OwnedValue>,
    ) -> u32 {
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

pub fn follow_appearance<T>(
    event_loop: &LoopHandle<'static, T>,
    mut restyled: impl FnMut(&mut T, bool) + 'static,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut watch = Watch::new()?;
    let fd = watch.as_fd().try_clone_to_owned()?;
    let mut dark = malaysia_config::appearance().scheme.is_dark();
    event_loop.insert_source(
        Generic::new(fd, Interest::READ, Mode::Level),
        move |_, _, data| {
            let Ok(changes) = watch.drain() else {
                tracing::warn!("the wallpaper no longer follows the appearance");
                return Ok(PostAction::Remove);
            };
            if changes.iter().any(Change::restyles) {
                let now_dark = malaysia_config::appearance().scheme.is_dark();
                restyled(data, now_dark != dark);
                dark = now_dark;
            }
            Ok(PostAction::Continue)
        },
    )?;
    follow_clock(event_loop)?;
    Ok(())
}

fn follow_clock<T>(event_loop: &LoopHandle<'static, T>) -> Result<(), Box<dyn std::error::Error>> {
    let mut shown = load_appearance().color_scheme;
    event_loop.insert_source(Timer::from_duration(CLOCK_CHECK), move |_, _, _| {
        let config = load_appearance();
        if config.automatic_scheme
            && config.color_scheme != shown
            && let Err(error) =
                store_wallpaper_state(load_bar_luma().unwrap_or(f32::NAN), load_dominant())
        {
            tracing::warn!(%error, "the automatic appearance waits for the next change");
        }
        shown = config.color_scheme;
        TimeoutAction::ToDuration(CLOCK_CHECK)
    })?;
    Ok(())
}
