use std::collections::HashMap;
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use ctappearance::backdrop::{TintShift, WallpaperTinting};
use ctappearance::{
    AppearanceConfig, ColorScheme, Resolved, load_appearance, load_bar_luma, load_dominant,
    resolve, store_wallpaper_state,
};
use ctdesign::Rgba;
use malaysia_config::{Change, Watch};
use sctk::reexports::calloop::channel::Sender;
use sctk::reexports::calloop::generic::Generic;
use sctk::reexports::calloop::timer::{TimeoutAction, Timer};
use sctk::reexports::calloop::{Interest, LoopHandle, Mode, PostAction};
use zbus::names::BusName;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

pub type Request = (PathBuf, mpsc::Sender<bool>);

const SUCCESS: u32 = 0;
const FAILED: u32 = 2;
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.impl.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const LIVE: &str = "org.malaysia.appearance";
const GNOME_INTERFACE: &str = "org.gnome.desktop.interface";
const GNOME_WINDOWS: &str = "org.gnome.desktop.wm.preferences";
const LEADING_CONTROLS: [&str; 3] = ["close", "minimize", "maximize"];
const BUTTON_LAYOUT: &str = "close,minimize,maximize:";
const CLOCK_CHECK: Duration = Duration::from_secs(60);
const BEHIND: &str = "--malaysia-behind";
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

    fn values(self) -> Vec<(&'static str, Value<'static>)> {
        vec![
            ("color-scheme", self.color_scheme.into()),
            ("accent-color", self.accent_color.into()),
            ("contrast", self.contrast.into()),
            ("reduced-motion", self.reduced_motion.into()),
            (
                "button-placement",
                (LEADING_CONTROLS.to_vec(), Vec::<&str>::new()).into(),
            ),
        ]
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Live {
    css: String,
    accent: (f64, f64, f64),
}

impl Live {
    fn current() -> Self {
        let config = load_appearance();
        let dominant = load_dominant();
        let in_scheme = |color_scheme| {
            let config = AppearanceConfig {
                color_scheme,
                ..config.clone()
            };
            resolve(&config, dominant, false)
        };
        let dark_scheme = if config.dark_tint {
            ColorScheme::DarkTint
        } else {
            ColorScheme::Dark
        };
        let (light, dark) = (in_scheme(ColorScheme::Light), in_scheme(dark_scheme));
        let shown = if config.color_scheme.is_dark() {
            &dark
        } else {
            &light
        };
        let accent = shown.control_accent;
        let tinted = [&light, &dark]
            .iter()
            .any(|resolved| resolved.window_tint.is_some() || resolved.wallpaper_tinting.is_some());
        Self {
            css: if tinted {
                css_block("light", &light, dominant) + &css_block("dark", &dark, dominant)
            } else {
                String::new()
            },
            accent: (accent.r.into(), accent.g.into(), accent.b.into()),
        }
    }

    fn values(self) -> Vec<(&'static str, Value<'static>)> {
        vec![
            ("gtk4-css", self.css.into()),
            ("accent-color", self.accent.into()),
        ]
    }
}

fn css_block(scheme: &str, resolved: &Resolved, dominant: Option<Rgba>) -> String {
    let fallback = dominant.unwrap_or(resolved.menu_parent);
    let background = |own: Rgba, reference: Rgba, tinting: Option<WallpaperTinting>| match tinting {
        Some(tinting) => behind_css(tinting.shift(own, reference), fallback),
        None => css_color(own),
    };
    let tinting = |part: bool| resolved.wallpaper_tinting.filter(|_| part);
    format!(
        "@media (prefers-color-scheme: {scheme}) {{\n  :root {{\n    --window-bg-color: {};\n    --sidebar-bg-color: {};\n    --popover-bg-color: {};\n  }}\n}}\n",
        background(
            resolved.surfaces.window,
            resolved.menu_parent,
            tinting(resolved.tint_parts.window)
        ),
        background(
            resolved.sidebar.bg,
            resolved.sidebar.bg,
            tinting(resolved.tint_parts.sidebars).map(WallpaperTinting::sidebar)
        ),
        css_color(resolved.menu.bg),
    )
}

fn behind_css(shift: TintShift, fallback: Rgba) -> String {
    let channel =
        |name: &str, offset: f32| format!("calc({name} * {:.4} + {offset:.4})", shift.chroma);
    format!(
        "oklab(from var({BEHIND}, {}) {:.4} {} {})",
        css_color(fallback),
        shift.lightness,
        channel("a", shift.a),
        channel("b", shift.b)
    )
}

fn css_color(color: Rgba) -> String {
    let [r, g, b] = [color.r, color.g, color.b].map(|channel| (channel * 255.0).round());
    format!("rgb({r} {g} {b} / {})", color.a)
}

type Settings = [(&'static str, Vec<(&'static str, Value<'static>)>); 4];

fn settings() -> Settings {
    let resolved = malaysia_config::appearance();
    let theme = if resolved.scheme.is_dark() {
        "Adwaita-dark"
    } else {
        "Adwaita"
    };
    [
        (APPEARANCE, Appearance::of(&resolved).values()),
        (LIVE, Live::current().values()),
        (
            GNOME_INTERFACE,
            vec![
                (
                    "text-scaling-factor",
                    f64::from(load_appearance().text_size).into(),
                ),
                ("gtk-theme", theme.into()),
            ],
        ),
        (GNOME_WINDOWS, vec![("button-layout", BUTTON_LAYOUT.into())]),
    ]
}

fn scheme_of(settings: &Settings) -> &Value<'static> {
    &settings[0].1[0].1
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.portal.Error")]
enum SettingsError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotFound(String),
}

struct SettingsPortal;

#[zbus::interface(name = "org.freedesktop.impl.portal.Settings")]
impl SettingsPortal {
    fn read_all(
        &self,
        namespaces: Vec<String>,
    ) -> HashMap<&'static str, HashMap<&'static str, Value<'static>>> {
        let wanted = |namespace: &str| {
            namespaces.is_empty()
                || namespaces
                    .iter()
                    .any(|pattern| match pattern.strip_suffix('*') {
                        Some(prefix) => namespace.starts_with(prefix),
                        None => pattern.is_empty() || pattern == namespace,
                    })
        };
        settings()
            .into_iter()
            .filter(|(namespace, _)| wanted(namespace))
            .map(|(namespace, values)| (namespace, values.into_iter().collect()))
            .collect()
    }

    fn read(&self, namespace: &str, key: &str) -> Result<OwnedValue, SettingsError> {
        settings()
            .into_iter()
            .filter(|(name, _)| *name == namespace)
            .flat_map(|(_, values)| values)
            .find(|(name, _)| *name == key)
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
        .serve_at(PATH, SettingsPortal)?
        .build()
}

pub fn publish_appearance<T>(
    connection: Option<zbus::blocking::Connection>,
    event_loop: &LoopHandle<'static, T>,
    mut scheme_changed: impl FnMut(&mut T) + 'static,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut watch = Watch::new()?;
    let fd = watch.as_fd().try_clone_to_owned()?;
    let mut published = settings();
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
            let current = settings();
            if scheme_of(&current) != scheme_of(&published) {
                scheme_changed(data);
            }
            for ((namespace, values), (_, old)) in current.iter().zip(&published) {
                for ((key, value), (_, old)) in values.iter().zip(old) {
                    if value != old
                        && let Some(connection) = &connection
                        && let Err(error) = connection.emit_signal(
                            None::<BusName>,
                            PATH,
                            SETTINGS,
                            "SettingChanged",
                            &(namespace, key, value),
                        )
                    {
                        tracing::warn!(%error, key, "the appearance change was not published");
                    }
                }
            }
            published = current;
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
                    accent_color: Some([
                        accent.light.control.r,
                        accent.light.control.g,
                        accent.light.control.b,
                    ]),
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

    #[test]
    fn wallpaper_tinting_gives_libadwaita_the_wallpaper_behind_each_window_and_an_accent_tint_does_not()
     {
        let dark = AppearanceConfig {
            color_scheme: ColorScheme::Dark,
            wallpaper_tinting: true,
            reduce_transparency: false,
            ..AppearanceConfig::default()
        };
        let block = css_block("dark", &resolve(&dark, None, false), None);
        assert!(block.contains("--window-bg-color: oklab(from var(--malaysia-behind"));
        assert!(block.contains("--sidebar-bg-color: oklab(from var(--malaysia-behind"));
        let accent = AppearanceConfig {
            window_color: ctappearance::WindowColorMode::Accent,
            ..dark
        };
        assert!(!css_block("dark", &resolve(&accent, None, false), None).contains(BEHIND));
    }
}
