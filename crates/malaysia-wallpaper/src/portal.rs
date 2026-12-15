use std::collections::HashMap;
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::mpsc;

use ctappearance::Resolved;
use malaysia_config::{Change, Watch};
use sctk::reexports::calloop::channel::Sender;
use sctk::reexports::calloop::generic::Generic;
use sctk::reexports::calloop::{Interest, LoopHandle, Mode, PostAction};
use zbus::names::BusName;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

pub type Request = (PathBuf, mpsc::Sender<bool>);

const SUCCESS: u32 = 0;
const FAILED: u32 = 2;
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.impl.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const PREFER_DARK: u32 = 1;
const PREFER_LIGHT: u32 = 2;
const UNSET_ACCENT: (f64, f64, f64) = (-1.0, -1.0, -1.0);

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

#[derive(Debug, Clone, Copy, PartialEq)]
struct Appearance {
    color_scheme: u32,
    accent_color: (f64, f64, f64),
    contrast: u32,
    reduced_motion: u32,
}

impl Appearance {
    fn of(resolved: &Resolved) -> Self {
        let accent = resolved.accent_colors.control;
        Self {
            color_scheme: if resolved.scheme.is_dark() {
                PREFER_DARK
            } else {
                PREFER_LIGHT
            },
            accent_color: if resolved.automatic_accent {
                UNSET_ACCENT
            } else {
                (accent.r.into(), accent.g.into(), accent.b.into())
            },
            contrast: resolved.contrast.into(),
            reduced_motion: resolved.reduced_motion.into(),
        }
    }

    fn current() -> Self {
        Self::of(&malaysia_config::appearance())
    }

    fn values(self) -> [(&'static str, Value<'static>); 4] {
        [
            ("color-scheme", self.color_scheme.into()),
            ("accent-color", self.accent_color.into()),
            ("contrast", self.contrast.into()),
            ("reduced-motion", self.reduced_motion.into()),
        ]
    }
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.portal.Error")]
enum SettingsError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotFound(String),
}

struct Settings;

#[zbus::interface(name = "org.freedesktop.impl.portal.Settings")]
impl Settings {
    fn read_all(
        &self,
        namespaces: Vec<String>,
    ) -> HashMap<&'static str, HashMap<&'static str, Value<'static>>> {
        let wanted = namespaces.is_empty()
            || namespaces
                .iter()
                .any(|pattern| match pattern.strip_suffix('*') {
                    Some(prefix) => APPEARANCE.starts_with(prefix),
                    None => pattern.is_empty() || pattern == APPEARANCE,
                });
        wanted
            .then(|| (APPEARANCE, Appearance::current().values().into()))
            .into_iter()
            .collect()
    }

    fn read(&self, namespace: &str, key: &str) -> Result<OwnedValue, SettingsError> {
        Appearance::current()
            .values()
            .into_iter()
            .find(|(name, _)| namespace == APPEARANCE && *name == key)
            .and_then(|(_, value)| OwnedValue::try_from(value).ok())
            .ok_or_else(|| SettingsError::NotFound(format!("{namespace} {key}")))
    }
}

pub fn serve(requests: Sender<Request>) -> zbus::Result<zbus::blocking::Connection> {
    zbus::blocking::connection::Builder::session()?
        .name("org.freedesktop.impl.portal.desktop.malaysia")?
        .allow_name_replacements(true)
        .replace_existing_names(true)
        .serve_at(PATH, Portal(requests))?
        .serve_at(PATH, Settings)?
        .build()
}

pub fn publish_appearance<T>(
    connection: Option<zbus::blocking::Connection>,
    event_loop: &LoopHandle<'static, T>,
    mut scheme_changed: impl FnMut(&mut T) + 'static,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut watch = Watch::new()?;
    let fd = watch.as_fd().try_clone_to_owned()?;
    let mut published = Appearance::current();
    event_loop.insert_source(
        Generic::new(fd, Interest::READ, Mode::Level),
        move |_, _, data| {
            let Ok(changes) = watch.drain() else {
                tracing::warn!("the portal no longer follows the appearance");
                return Ok(PostAction::Remove);
            };
            if !changes.iter().any(Change::restyles) {
                return Ok(PostAction::Continue);
            }
            let current = Appearance::current();
            if current.color_scheme != published.color_scheme {
                scheme_changed(data);
            }
            for ((key, value), (_, old)) in current.values().into_iter().zip(published.values()) {
                if value != old
                    && let Some(connection) = &connection
                    && let Err(error) = connection.emit_signal(
                        None::<BusName>,
                        PATH,
                        SETTINGS,
                        "SettingChanged",
                        &(APPEARANCE, key, value),
                    )
                {
                    tracing::warn!(%error, key, "the appearance change was not published");
                }
            }
            published = current;
            Ok(PostAction::Continue)
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use ctappearance::{AppearanceConfig, ColorScheme, resolve};

    use super::*;

    fn published(config: AppearanceConfig) -> Appearance {
        Appearance::of(&resolve(&config, None, false))
    }

    #[test]
    fn dark_and_dark_tint_prefer_dark_and_light_prefers_light() {
        for (scheme, preference) in [
            (ColorScheme::Light, PREFER_LIGHT),
            (ColorScheme::Dark, PREFER_DARK),
            (ColorScheme::DarkTint, PREFER_DARK),
        ] {
            let config = AppearanceConfig {
                color_scheme: scheme,
                ..AppearanceConfig::default()
            };
            assert_eq!(published(config).color_scheme, preference);
        }
    }

    #[test]
    fn each_accent_is_published_as_its_control_colour_in_the_unit_range() {
        for accent in ctdesign::ACCENTS {
            for scheme in [ColorScheme::Light, ColorScheme::Dark] {
                let config = AppearanceConfig {
                    color_scheme: scheme,
                    accent: Some(accent.name.into()),
                    ..AppearanceConfig::default()
                };
                let control = accent.colors(scheme.is_dark(), false).control;
                let (r, g, b) = published(config).accent_color;
                assert_eq!(
                    (r as f32, g as f32, b as f32),
                    (control.r, control.g, control.b)
                );
                assert!(
                    [r, g, b]
                        .iter()
                        .all(|channel| (0.0..=1.0).contains(channel))
                );
            }
        }
    }

    #[test]
    fn multicolor_publishes_an_out_of_range_accent_that_means_unset() {
        let config = AppearanceConfig {
            accent: Some("multicolor".into()),
            ..AppearanceConfig::default()
        };
        assert_eq!(published(config).accent_color, UNSET_ACCENT);
        assert_eq!(
            published(AppearanceConfig::default()).accent_color,
            UNSET_ACCENT
        );
    }

    #[test]
    fn contrast_and_reduced_motion_are_published_as_one_or_zero() {
        let config = AppearanceConfig {
            contrast: true,
            reduced_motion: true,
            ..AppearanceConfig::default()
        };
        let appearance = published(config);
        assert_eq!((appearance.contrast, appearance.reduced_motion), (1, 1));
        let appearance = published(AppearanceConfig::default());
        assert_eq!((appearance.contrast, appearance.reduced_motion), (0, 0));
    }
}
