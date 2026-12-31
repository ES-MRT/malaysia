use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use config::{Dock, DoubleClickAction, OtherDesktops, Sound};
use ctappearance::backdrop::{TintShift, WallpaperTinting};
use ctappearance::traffic::ButtonLayout;
use ctappearance::{
    AppearanceConfig, ColorScheme, Resolved, load_appearance, load_dominant, resolve,
};
use ctdesign::Rgba;
use zbus::names::BusName;
use zbus::zvariant::{OwnedValue, Value};

use crate::{firefox, gtk3, qt, window_controls};

pub const NAME: &str = "org.freedesktop.impl.portal.desktop.malaysia.prefs";
pub const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.impl.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const LIVE: &str = "org.malaysia.appearance";
const GNOME_INTERFACE: &str = "org.gnome.desktop.interface";
const GNOME_SOUND: &str = "org.gnome.desktop.sound";
const GNOME_WINDOWS: &str = "org.gnome.desktop.wm.preferences";
const BUTTON_LAYOUT: &str = "button-layout";
const NO_BUTTONS: &str = ":";
const BEHIND: &str = "--malaysia-behind";
const ONE_WINDOW_LINE: &str =
    "@media (prefers-contrast: no-preference) {\n  window.csd { outline: none; }\n}\n";
const PREFER_DARK: u32 = 1;
const PREFER_LIGHT: u32 = 2;
const UNSET_ACCENT: (f64, f64, f64) = (-1.0, -1.0, -1.0);

static WINDOW_BUTTONS_SHOWN: AtomicBool = AtomicBool::new(true);
static PUBLISHED: LazyLock<Mutex<Settings>> = LazyLock::new(|| Mutex::new(settings()));

#[derive(Debug, Clone, Copy, PartialEq)]
struct Appearance {
    color_scheme: u32,
    accent_color: (f64, f64, f64),
    contrast: u32,
    reduced_motion: u32,
    buttons: ButtonLayout,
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
            buttons: resolved.button_layout,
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
                {
                    let names = self.buttons.names().collect::<Vec<_>>();
                    match self.buttons.trailing {
                        true => (Vec::new(), names),
                        false => (names, Vec::new()),
                    }
                }
                .into(),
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
        let tinted = !OtherDesktops::load().own_themes
            && [&light, &dark].iter().any(|resolved| {
                resolved.window_tint.is_some() || resolved.wallpaper_tinting.is_some()
            });
        firefox::keep(&light, &dark);
        let tints = if tinted {
            css_block("light", &light, dominant) + &css_block("dark", &dark, dominant)
        } else {
            String::new()
        };
        Self {
            css: tints
                + ONE_WINDOW_LINE
                + &window_controls::gtk4_css("light", &light.traffic_lights)
                + &window_controls::gtk4_css("dark", &dark.traffic_lights),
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

pub fn css_color(color: Rgba) -> String {
    let [r, g, b] = [color.r, color.g, color.b].map(|channel| (channel * 255.0).round());
    format!("rgba({r}, {g}, {b}, {})", color.a)
}

type Settings = [(&'static str, Vec<(&'static str, Value<'static>)>); 6];

pub fn published() -> MutexGuard<'static, Settings> {
    PUBLISHED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn settings() -> Settings {
    let resolved = resolve(&load_appearance(), load_dominant(), false);
    let desktops = OtherDesktops::load();
    let theme = match (desktops.own_themes, desktops.gtk3_theme.is_empty()) {
        (true, false) => desktops.gtk3_theme,
        (true, true) => match resolved.scheme.is_dark() {
            true => "Adwaita-dark".to_string(),
            false => "Adwaita".to_string(),
        },
        (false, _) => gtk3::theme(&resolved).to_string(),
    };
    let icons = match desktops.icon_pack.is_empty() {
        true => "Adwaita".to_string(),
        false => desktops.icon_pack,
    };
    [
        (APPEARANCE, Appearance::of(&resolved).values()),
        (LIVE, Live::current().values()),
        (qt::NAMESPACE, qt::values()),
        (
            GNOME_INTERFACE,
            vec![
                (
                    "text-scaling-factor",
                    f64::from(load_appearance().text_size).into(),
                ),
                ("gtk-theme", theme.into()),
                ("icon-theme", icons.into()),
            ],
        ),
        (
            GNOME_SOUND,
            vec![("event-sounds", Sound::load().interface_sounds.into())],
        ),
        (
            GNOME_WINDOWS,
            vec![
                (BUTTON_LAYOUT, button_layout(resolved.button_layout).into()),
                (
                    "action-double-click-titlebar",
                    titlebar_double_click(Dock::load().action_on_double_click).into(),
                ),
            ],
        ),
    ]
}

fn button_layout(layout: ButtonLayout) -> String {
    match WINDOW_BUTTONS_SHOWN.load(Ordering::Relaxed) {
        true => layout.into(),
        false => NO_BUTTONS.into(),
    }
}

pub async fn show_window_buttons(connection: &zbus::Connection, shown: bool) -> zbus::Result<()> {
    if WINDOW_BUTTONS_SHOWN.swap(shown, Ordering::Relaxed) == shown {
        return Ok(());
    }
    let layout = button_layout(resolve(&load_appearance(), load_dominant(), false).button_layout);
    for (namespace, values) in published().iter_mut() {
        for (key, value) in values {
            if (*namespace, *key) == (GNOME_WINDOWS, BUTTON_LAYOUT) {
                *value = layout.clone().into();
            }
        }
    }
    connection
        .emit_signal(
            None::<BusName>,
            PATH,
            SETTINGS,
            "SettingChanged",
            &(GNOME_WINDOWS, BUTTON_LAYOUT, Value::from(layout)),
        )
        .await
}

fn titlebar_double_click(action: DoubleClickAction) -> &'static str {
    match action {
        DoubleClickAction::Zoom => "toggle-maximize",
        DoubleClickAction::Minimize => "minimize",
        DoubleClickAction::None => "none",
    }
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.portal.Error")]
enum SettingsError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotFound(String),
}

pub struct SettingsPortal;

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
        firefox::sync();
        published()
            .iter()
            .filter(|(namespace, _)| wanted(namespace))
            .map(|(namespace, values)| (*namespace, values.iter().cloned().collect()))
            .collect()
    }

    fn read(&self, namespace: &str, key: &str) -> Result<OwnedValue, SettingsError> {
        firefox::sync();
        let value = |values: &[(&str, Value<'static>)]| {
            let found = values.iter().find(|(name, _)| *name == key);
            found.map(|(_, value)| value.clone())
        };
        let known = match namespace {
            qt::NAMESPACE => qt::behind(key).or_else(|| value(&qt::values())),
            _ => published()
                .iter()
                .find(|(name, _)| *name == namespace)
                .and_then(|(_, values)| value(values)),
        };
        known
            .and_then(|value| OwnedValue::try_from(value).ok())
            .ok_or_else(|| SettingsError::NotFound(format!("{namespace} {key}")))
    }
}

pub fn publish(connection: &zbus::blocking::Connection) {
    let current = settings();
    let former = std::mem::replace(&mut *published(), current.clone());
    for ((namespace, values), (_, old)) in current.iter().zip(&former) {
        for ((key, value), (_, old)) in values.iter().zip(old) {
            if value != old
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
