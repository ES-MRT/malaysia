mod accessibility;
mod appearance;
mod arrangement;
mod black_hole;
mod callers;
mod color_profile;
mod control_center;
mod dictation;
mod displays;
mod dock;
mod energy;
mod expansion;
mod fluid_ink;
mod focus;
mod game_controllers;
mod game_mode;
mod haibara;
mod hidpp;
mod internet_accounts;
mod keyboard;
mod lock_custom;
mod lock_screen;
mod logs;
mod menubar;
mod mouse;
mod mouse_memory;
mod notifications;
mod other_desktops;
mod person;
mod printing;
mod privacy;
mod ratbag;
mod saving;
mod screen_frame;
mod screen_time;
mod screenshot;
mod settings;
mod shortcuts;
mod software_update;
mod solar_system;
mod sound;
mod stage_manager;
mod sun;
mod tiling;
mod time_limits;
mod touch_bar;
mod trackpad;
mod wallpaper;
mod wallpaper_settings;
mod widgets;
mod wifi;

pub use accessibility::{
    Accessibility, AccessibilityFeature, COLOR_FILTER_INTENSITY, ColorFilter, DISPLAY_CONTRAST,
    MOUSE_KEYS_DELAY, MOUSE_KEYS_SPEED, POINTER_FILL, POINTER_OUTLINE, POINTER_SIZE,
    SLOW_KEYS_DELAY, ZOOM,
};
pub use appearance::{appearance, store_dark_tint, store_scheme};
pub use arrangement::{Place, joined, overlaps, snapped};
pub use black_hole::{
    BLACK_HOLE, Behind, BlackHole, HOLE_LIGHT, HoleEvent, HoleLook, HolePath, HoleScene,
    HoleSpread, MOST_HOLES, OneHole, hole_light,
};
pub use callers::{from_outside_a_sandbox, from_the_portal};
pub use color_profile::{
    ColorCorrection, ColorProfile, OWN_COLOR_PROFILE, RAMP_STEPS, SRGB_COLOR_PROFILE,
    color_profile_choices, import_color_profile,
};
pub use control_center::{ControlCenter, Module, ModuleSize};
pub use ctappearance::preferences::{Change, subscribe};
pub use ctappearance::{AppearanceConfig, load_appearance};
pub use dictation::{
    DICTATION_MODEL_FILES, NO_MICROPHONE, dictation_language, dictation_model, has_dictation_model,
    heard_language,
};
pub use displays::{
    ColorRange, Displays, Hdr, ImageFit, Layout, Offer, RefreshRate, SATURATION, SDR_BRIGHTNESS,
    TEMPERATURE, current_desktop, current_desktop_path, display_identity, local_date, local_minute,
    local_time, offers, publish_current_desktop, publish_offers, publish_session_display,
    runtime_path, setup, wallpaper_miniature_path, white_at,
};
pub use dock::{
    DOCK_ICON_SIZES, Dock, DoubleClickAction, KeptFolder, MinimizeEffect, Orientation,
    StackDisplay, StackSort, StackView,
};
pub use energy::{AppliesOn, Energy, EnergyMode, has_battery, on_battery, power_changes};
pub use expansion::{DomainsAxis, Expansion};
pub use fluid_ink::{
    CUSTOM_INK_THUMBNAILS, FLUID_INK, FluidInk, INK_SPEEDS, InkCrossing, InkEvent, InkFlow,
    InkPalette, MOST_INKS, fluid_ink_thumbnail,
};
pub use focus::{Focus, Focuses, Schedule};
pub use game_controllers::{
    Adaptive, AppControls, Assigned, Curve, DEFAULT_PROFILE, Device, Force, GAMEPAD_LAYER_PHYS,
    GameControllers, HandbrakeKind, HomeLight, HomeOpens, LightBar, Motion, PadAction, PadLayout,
    PadMode, Pads, Pedal, Pedals, PlayerLight, Positions, Profile, Reverse, Rumble, ShareAction,
    Shift, Shifter, Stick, Travel, Triggers, Wheel, merged, store_controllers, unset_controllers,
};
pub use game_mode::{
    Game, GameFigures, GameMode, GameModeChoice, GameOverlay, GameScaling, Sharpness, VerticalSync,
    store_game,
};
pub use haibara::{AppsLayout, Haibara};
pub use hidpp::{Look, MouseLink, apply_to_mice, ask_mouse, save_on_mice};
pub use internet_accounts::InternetAccounts;
pub use keyboard::{
    BACKLIGHT_OFF_AFTER, DICTATION_SHORTCUTS, DOUBLE_QUOTES, GlobeKeyAction, INPUT_SOURCES,
    KEYBOARD_LED, KeyLabels, Keyboard, KeyboardType, LEDS, MODIFIER_KEYS, ModifierKey,
    SINGLE_QUOTES, apple_keyboard, connected_keyboards, input_devices, input_source_parts,
    kernel_sends_function_keys_first, keyboard_id,
};
pub use lock_custom::{
    BesideDate, ClockSide, LOCK_CLOCK_SIZES, LOCK_CLOCK_STRETCH, LOCK_ROW_SLOTS, LOCK_USER_SIZES,
    LockCustom, LockDate, LockDisplay, LockPlayer, PlayerPieces, SongPlace, WidgetLook,
    WidgetStyle, lock_displays,
};
pub use lock_screen::{CLOCK_WEIGHTS, ClockTypeface, LockScreen, NEVER_ASK};
pub use logs::{LogOutput, Logs, follow_logs_setting};
pub use menubar::{MenuBar, RECENT_ITEMS, Shown, UserShown};
pub use mouse::{
    AppButtons, BTN_BACK, BTN_EXTRA, BTN_FORWARD, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, BTN_SIDE,
    BTN_TASK, ButtonAction, FoundMouse, FreeSpin, HOLD_DISTANCES, HoldAndMove, LightColor,
    LightEffect, Mouse, MouseAbilities, MouseKind, MouseModel, Natural, OwnCommand, SCROLL_SPEEDS,
    SIDE_KEYS, SecondaryButton, Sideways, TRACKING_SPEEDS, Told, WHEEL_CODES, WhenDone, finished,
    mice, model_key, store_mouse, unset_mouse,
};
pub use mouse_memory::{MouseMemory, Saved, Wanted, put_back_mouse, saved_on_mouse};
pub use notifications::{
    AlertStyle, AppNotifications, Grouping, Notifications, Previews, store_app, store_previews,
};
pub use other_desktops::OtherDesktops;
pub use person::{Address, AgeRange, Person};
pub use printing::{JobRows, PrintSettings, Printing};
pub use privacy::{AgentApp, Privacy, store_agent_app};
pub use ratbag::watch_ratbag;
pub use saving::{Moment, create_named, user_folder};
pub use screen_frame::{
    EDGE_TRANSPARENCIES, EdgeBackground, EdgeColor, EdgeSurface, FrameDock, ScreenFrame,
};
pub use screen_time::{
    Day, Notice, ScreenTime, day_of, delete_usage, kept_days, record_screen_on, record_usage,
    today, week_of_screen_on, week_of_usage,
};
pub use screenshot::Screenshot;
pub use settings::{DOMAINS, Domain, value_at};
pub use shortcuts::{Action, Chord, Held, SHORTCUTS, Shortcut, ShortcutGroup, pressed_keys};
pub use software_update::SoftwareUpdate;
pub use solar_system::{
    SOLAR_FARTHEST_TILT, SOLAR_LOOK, SOLAR_SPEEDS, SOLAR_SYSTEM, SOLAR_VIEW, SOLAR_ZOOM, SolarAim,
    SolarCamera, SolarEvent, SolarEventOptions, SolarLasting, SolarNames, SolarOften, SolarOrbits,
    SolarPalette, SolarPlace, SolarScenes, SolarSystem, solar_system_thumbnail,
};
pub use sound::{
    BOOST, EFFECT_AMOUNT, EQUALIZER_BANDS, EQUALIZER_GAIN, Enhancements, EqualizerPreset, Filter,
    FilterKind, Sound,
};
pub use stage_manager::{AppWindows, StageManager, WallpaperClick};
pub use tiling::{
    AppRule, BORDER_WIDTHS, ChosenBy, LayoutRule, MAIN_WIDTHS, MAX_DESKTOPS, NewWindows,
    SpaceLayout, TabBarPlace, TabButtons, Tiling, WINDOW_GAPS, opened_by,
};
pub use time_limits::{TimeLimits, minutes_left, spend};
pub use toml::Value as StoredValue;
pub use touch_bar::{TOUCH_BAR_SHOWS, TouchBar};
pub use trackpad::{SecondaryClick, SwipeFingers, Trackpad};
pub use wallpaper::{
    COLLECTION_POOL, FOLDER_POOL, LOCK_DESKTOP, RAIN, Rain, RainWeather, SNOW, SUN, ShaderOptions,
    ShuffleEvery, Snow, SnowChanges, SnowDetail, SnowKind, SnowMelting, SnowWeather,
    WALLPAPER_COLORS, Wallpaper, WallpaperAppearance, WallpaperChoice, WallpaperCollection,
    WallpaperScale, WallpaperShader, WallpaperSpot, crop_window, default_wallpaper, frame_path,
    is_shader, is_video, pick, shaders, shaders_folder, system_wallpapers, thumbnail_path,
    thumbnails_made_path, uv_window, wallpapers_in,
};
pub use widgets::{Cities, City, DimWidgets, Source, Widget, WidgetKind, WidgetSize, Widgets};
pub use wifi::{AskToJoinNetworks, Wifi};

use std::collections::BTreeMap;
use std::io;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use ctappearance::config_dir;
use ctappearance::preferences::{self, read as table};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};

pub const SETUP_HOME: &str = "/var/lib/malaysia-setup";

pub fn sets_up_the_first_account() -> bool {
    ctappearance::xdg::home().is_some_and(|home| home == Path::new(SETUP_HOME))
}

pub fn state_home() -> std::path::PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .filter(|state| state.is_absolute())
        .or_else(|| ctappearance::xdg::home().map(|home| home.join(".local/state")))
        .unwrap_or_else(|| ".local/state".into())
}

pub fn store(domain: &str, key: &str, value: impl Into<toml::Value>) -> io::Result<()> {
    store_at(domain, &[key], value.into())
}

pub fn domain_path(domain: &str) -> PathBuf {
    config_dir().join(format!("{domain}.domain"))
}

pub fn unset(domain: &str, key: &str) -> io::Result<()> {
    edit(domain, |table| {
        table.remove(key);
    })
}

fn store_at(domain: &str, path_in_table: &[&str], value: toml::Value) -> io::Result<()> {
    edit(domain, |table| set(table, path_in_table, value))
}

fn unset_at(domain: &str, path_in_table: &[&str]) -> io::Result<()> {
    edit(domain, |table| {
        let Some((key, parents)) = path_in_table.split_last() else {
            return;
        };
        let mut table = Some(table);
        for parent in parents {
            table = table
                .and_then(|inner| inner.get_mut(*parent))
                .and_then(toml::Value::as_table_mut);
        }
        if let Some(table) = table {
            table.remove(*key);
        }
    })
}

pub fn changes() -> calloop::channel::Channel<Change> {
    let (sender, changes) = calloop::channel::channel();
    subscribe(move |change| {
        let _ = sender.send(change.clone());
    });
    changes
}

fn edit(domain: &str, change: impl FnOnce(&mut toml::Table)) -> io::Result<()> {
    let before = table(domain);
    let mut after = before.clone();
    change(&mut after);
    let mut removed = Vec::new();
    write_changes(domain, "", &before, &after, &mut removed)?;
    removed
        .iter()
        .try_for_each(|key| preferences::delete(domain, key))
}

fn write_changes(
    domain: &str,
    prefix: &str,
    before: &toml::Table,
    after: &toml::Table,
    removed: &mut Vec<String>,
) -> io::Result<()> {
    for (key, value) in after {
        let path = format!("{prefix}{}", toml_key(key));
        match (before.get(key), value) {
            (Some(toml::Value::Table(old)), toml::Value::Table(new)) => {
                write_changes(domain, &format!("{path}."), old, new, removed)?
            }
            (Some(old), _) if old == value => {}
            _ => preferences::write(domain, &path, value.clone())?,
        }
    }
    removed.extend(
        before
            .keys()
            .filter(|key| !after.contains_key(*key))
            .map(|key| format!("{prefix}{}", toml_key(key))),
    );
    Ok(())
}

fn toml_key(key: &str) -> String {
    let entry = toml::Table::from_iter([(key.to_owned(), toml::Value::Integer(0))]).to_string();
    entry.strip_suffix(" = 0\n").unwrap_or(&entry).to_owned()
}

fn set(table: &mut toml::Table, path: &[&str], value: toml::Value) {
    let Some((key, parents)) = path.split_last() else {
        return;
    };
    let mut table = table;
    for parent in parents {
        let entry = table
            .entry(*parent)
            .or_insert_with(|| toml::Table::new().into());
        if !entry.is_table() {
            *entry = toml::Table::new().into();
        }
        let Some(child) = entry.as_table_mut() else {
            return;
        };
        table = child;
    }
    table.insert((*key).to_owned(), value);
}

fn load<T: Default + DeserializeOwned>(domain: &str) -> T {
    tolerant(table(domain))
}

fn tolerant<T: Default + DeserializeOwned>(table: toml::Table) -> T {
    toml::Value::Table(table.clone())
        .try_into()
        .unwrap_or_else(|_| {
            let mut kept = toml::Table::new();
            for (key, value) in table {
                kept.insert(key.clone(), value);
                if let Err(error) = toml::Value::Table(kept.clone()).try_into::<T>() {
                    tracing::warn!(%key, %error, "invalid setting; using its default");
                    kept.remove(&key);
                }
            }
            toml::Value::Table(kept).try_into().unwrap_or_default()
        })
}

fn tolerant_table<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + DeserializeOwned,
{
    toml::Table::deserialize(deserializer).map(tolerant)
}

fn luminance([red, green, blue]: [u8; 3]) -> u32 {
    2126 * u32::from(red) + 7152 * u32::from(green) + 722 * u32::from(blue)
}

fn clamped<'de, D: Deserializer<'de>>(
    deserializer: D,
    range: RangeInclusive<f32>,
) -> Result<f32, D::Error> {
    let value = f32::deserialize(deserializer)?;
    match value.is_nan() {
        true => Err(serde::de::Error::custom("not a number")),
        false => Ok(value.clamp(*range.start(), *range.end())),
    }
}

fn valid_entries<'de, D, T>(deserializer: D) -> Result<BTreeMap<String, T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let entries = BTreeMap::<String, toml::Value>::deserialize(deserializer)?;
    Ok(entries
        .into_iter()
        .filter_map(|(key, value)| Some((key, value.try_into().ok()?)))
        .collect())
}

fn valid_items<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let items = Vec::<toml::Value>::deserialize(deserializer)?;
    Ok(items
        .into_iter()
        .filter_map(|item| item.try_into().ok())
        .collect())
}

fn tolerant_entries<'de, D, T>(deserializer: D) -> Result<BTreeMap<String, T>, D::Error>
where
    D: Deserializer<'de>,
    T: Default + DeserializeOwned,
{
    let entries: BTreeMap<String, toml::Table> = valid_entries(deserializer)?;
    let entries = entries.into_iter();
    Ok(entries.map(|(key, entry)| (key, tolerant(entry))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_written_bare_when_it_can_be_and_quoted_otherwise() {
        assert_eq!(toml_key("night-shift"), "night-shift");
        assert_eq!(toml_key("org.gnome.Nautilus"), "\"org.gnome.Nautilus\"");
        assert_eq!(toml_key("HDMI-A-1 2560x1440"), "\"HDMI-A-1 2560x1440\"");
    }

    #[test]
    fn a_key_with_both_quote_kinds_or_a_newline_reads_back_as_itself() {
        for key in ["Bob's \"Player\"", "two\nlines", "'''\"\"\"\n = 0\n"] {
            let entry: toml::Table = format!("{} = 0", toml_key(key)).parse().unwrap();
            assert_eq!(entry.keys().collect::<Vec<_>>(), [key]);
        }
    }
}
