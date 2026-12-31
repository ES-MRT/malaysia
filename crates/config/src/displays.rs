use std::collections::BTreeMap;
use std::io;
use std::ops::RangeInclusive;
use std::path::PathBuf;

use ctappearance::preferences::{Setting, ValueKind};
use ctappearance::replace_file;
use serde::{Deserialize, Serialize};

const VARIABLE: &str = "variable";
const VARIABLE_FULL_SCREEN: &str = "variable-full-screen";
const AUTOMATIC: &str = "automatic";

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Displays {
    #[serde(deserialize_with = "crate::valid_entries")]
    pub refresh: BTreeMap<String, RefreshRate>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub scale: BTreeMap<String, f64>,
    #[serde(deserialize_with = "crate::tolerant_entries")]
    pub layout: BTreeMap<String, Layout>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub mode: BTreeMap<String, (i32, i32)>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub rotation: BTreeMap<String, u16>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub color_profile: BTreeMap<String, String>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub color_range: BTreeMap<String, ColorRange>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub color_depth: BTreeMap<String, u8>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub saturation: BTreeMap<String, f32>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub temperature: BTreeMap<String, f32>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub hdr: BTreeMap<String, Hdr>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub sdr_brightness: BTreeMap<String, u16>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub image_fit: BTreeMap<String, ImageFit>,
    pub night_shift: NightShift,
    pub resolutions_as_list: bool,
}

impl Displays {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "refresh",
            ValueKind::Table,
            "Refresh rate per display, by display id: millihertz, \"variable\", or \"variable-full-screen\" to vary only while a window fills the screen; changed in Settings, where a wrong one can be undone.",
        ).read_only(),
        Setting::new(
            "scale",
            ValueKind::Table,
            "Scale per display, by display id (logical to physical pixels).",
        ).read_only(),
        Setting::new(
            "layout",
            ValueKind::Table,
            "Arrangement of each set of connected displays: main display, positions and mirrors.",
        ).read_only(),
        Setting::new(
            "mode",
            ValueKind::Table,
            "Resolution per display, by display id, as [width, height] in pixels.",
        ).read_only(),
        Setting::new(
            "rotation",
            ValueKind::Table,
            "Rotation per display in degrees (0, 90, 180 or 270), by display id.",
        ).read_only(),
        Setting::new(
            "color-profile",
            ValueKind::Table,
            "Color profile per display, by display id: \"srgb\", \"display\" (its own), \"display-p3\", \"adobe-rgb\" or the path of an ICC file.",
        ).read_only(),
        Setting::new(
            "color-range",
            ValueKind::Table,
            "RGB range sent to each display, by display id: \"automatic\", \"full\" or \"limited\"; changed in Settings, where a wrong one can be undone.",
        ).read_only(),
        Setting::new(
            "color-depth",
            ValueKind::Table,
            "Bits per color sent to each display, by display id: 8 or 10, or 0 to let the driver choose; changed in Settings, where a wrong one can be undone.",
        ).read_only(),
        Setting::new(
            "saturation",
            ValueKind::Table,
            "Color saturation per display, by display id, from 0 (gray) to 2 (vivid); 1 leaves colors as they are.",
        ).read_only(),
        Setting::new(
            "temperature",
            ValueKind::Table,
            "Color temperature per display, by display id, from -1 (cooler) to 1 (warmer); 0 leaves white as it is. Night Shift adds to it.",
        ).read_only(),
        Setting::new(
            "hdr",
            ValueKind::Table,
            "HDR per display, by display id: true sends BT.2020 colors with the PQ curve, and \"automatic\" only while what fills the screen has it; changed in Settings, where a wrong one can be undone.",
        ).read_only(),
        Setting::new(
            "sdr-brightness",
            ValueKind::Table,
            "Brightness of white in what is not HDR while a display is in HDR, by display id, in nits from 80 to 500; 203 by default.",
        ).read_only(),
        Setting::new(
            "image-fit",
            ValueKind::Table,
            "How a display shows a resolution that is not its own, by display id: \"automatic\", \"fill\", \"aspect\" or \"center\"; changed in Settings, where a wrong one can be undone.",
        ).read_only(),
        Setting::new(
            "night-shift.scheduled",
            ValueKind::Switch,
            "Night Shift turns on by itself at the hours of night-shift.sunset-to-sunrise or night-shift.from and night-shift.to.",
        ),
        Setting::new(
            "night-shift.sunset-to-sunrise",
            ValueKind::Switch,
            "Scheduled Night Shift follows the sun in the city of the time zone instead of night-shift.from and night-shift.to.",
        ),
        Setting::new(
            "night-shift.from",
            ValueKind::Integer(0, MINUTES_A_DAY - 1),
            "Minute of the day (0-1439, local time) at which scheduled Night Shift starts.",
        ),
        Setting::new(
            "night-shift.to",
            ValueKind::Integer(0, MINUTES_A_DAY - 1),
            "Minute of the day (0-1439, local time) at which scheduled Night Shift ends.",
        ),
        Setting::new(
            "night-shift.warmth",
            ValueKind::Number(0.0, 1.0),
            "How warm Night Shift makes the screen, from 0 (less) to 1 (more).",
        ),
        Setting::new(
            "night-shift.manual-on",
            ValueKind::Switch,
            "Night Shift turned on (true) or off (false) by hand; it wins over the schedule until night-shift.manual-until.",
        ),
        Setting::new(
            "night-shift.manual-until",
            ValueKind::Integer(0, i64::MAX),
            "Unix time in seconds until which night-shift.manual-on wins over the schedule; a past time lets the schedule decide.",
        ),
        Setting::new(
            "resolutions-as-list",
            ValueKind::Switch,
            "Settings › Displays shows every resolution in a list instead of a few sizes.",
        ),
    ];
}

pub const SATURATION: RangeInclusive<f32> = 0.0..=2.0;
pub const TEMPERATURE: RangeInclusive<f32> = -1.0..=1.0;
const WARMEST_WHITE_KELVIN: f32 = 5000.0;
const COOLEST_WHITE: [f32; 3] = [0.811, 0.868, 1.0];
pub const SDR_BRIGHTNESS: RangeInclusive<u16> = 80..=500;
const REFERENCE_WHITE: u16 = 203;
const NIGHT_SHIFT_KELVIN: RangeInclusive<f32> = 2700.0..=6000.0;
const MINUTES_A_DAY: i64 = 24 * 60;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct NightShift {
    pub scheduled: bool,
    pub sunset_to_sunrise: bool,
    pub from: u16,
    pub to: u16,
    pub warmth: f32,
    pub manual_on: bool,
    pub manual_until: i64,
}

impl Default for NightShift {
    fn default() -> NightShift {
        NightShift {
            scheduled: false,
            sunset_to_sunrise: false,
            from: 22 * 60,
            to: 7 * 60,
            warmth: 0.5,
            manual_on: false,
            manual_until: 0,
        }
    }
}

pub fn local_time(seconds: libc::time_t) -> libc::tm {
    let mut local: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&seconds, &mut local) };
    local
}

pub fn local_date() -> [f32; 4] {
    let local = local_time(unsafe { libc::time(std::ptr::null_mut()) });
    let second = (local.tm_hour * 60 + local.tm_min) * 60 + local.tm_sec;
    [local.tm_year + 1900, local.tm_mon, local.tm_mday, second].map(|part| part as f32)
}

pub fn local_minute() -> (u16, i64) {
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    let local = local_time(now);
    let minute = u16::try_from(local.tm_hour * 60 + local.tm_min).unwrap_or_default();
    (minute, now)
}

pub(crate) fn next_time(wanted: u16, minute: u16, now: i64) -> i64 {
    let left = (i64::from(wanted) - i64::from(minute)).rem_euclid(MINUTES_A_DAY);
    now - now.rem_euclid(60) + if left == 0 { MINUTES_A_DAY } else { left } * 60
}

pub(crate) fn within(from: u16, to: u16, minute: u16) -> bool {
    match from <= to {
        true => (from..to).contains(&minute),
        false => minute >= from || minute < to,
    }
}

impl NightShift {
    pub fn on(&self, minute: u16, now: i64) -> bool {
        if now < self.manual_until {
            return self.manual_on;
        }
        let (from, to) = self.hours(now);
        self.scheduled && within(from, to, minute)
    }

    pub fn hours(&self, now: i64) -> (u16, u16) {
        self.sunset_to_sunrise
            .then(|| crate::sun::night_here(now))
            .flatten()
            .unwrap_or((self.from, self.to))
    }

    pub fn schedule_end(&self, minute: u16, now: i64) -> i64 {
        next_time(self.hours(now).1, minute, now)
    }

    pub fn tint(&self) -> [f32; 3] {
        let (warmest, coolest) = NIGHT_SHIFT_KELVIN.into_inner();
        warm_white(coolest - (coolest - warmest) * self.warmth.clamp(0.0, 1.0))
    }
}

fn warm_white(kelvin: f32) -> [f32; 3] {
    let hundreds = kelvin / 100.0;
    let green = (99.470_8 * hundreds.ln() - 161.119_57) / 255.0;
    let blue = (138.517_73 * (hundreds - 10.0).ln() - 305.044_8) / 255.0;
    [1.0, green.clamp(0.0, 1.0), blue.clamp(0.0, 1.0)]
}

pub fn white_at(temperature: f32) -> [f32; 3] {
    let farthest = match temperature < 0.0 {
        true => COOLEST_WHITE,
        false => warm_white(WARMEST_WHITE_KELVIN),
    };
    farthest.map(|channel| 1.0 - (1.0 - channel) * temperature.abs())
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Layout {
    pub main: Option<String>,
    pub at: BTreeMap<String, (i32, i32)>,
    pub mirror: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum ColorRange {
    #[default]
    Automatic,
    Full,
    Limited,
}

impl ColorRange {
    pub const ALL: [ColorRange; 3] = [ColorRange::Automatic, ColorRange::Full, ColorRange::Limited];

    fn key(self) -> &'static str {
        match self {
            ColorRange::Automatic => AUTOMATIC,
            ColorRange::Full => "full",
            ColorRange::Limited => "limited",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum ImageFit {
    #[default]
    Automatic,
    Fill,
    Aspect,
    Center,
}

impl ImageFit {
    pub const ALL: [(ImageFit, &str); 4] = [
        (ImageFit::Automatic, AUTOMATIC),
        (ImageFit::Fill, "fill"),
        (ImageFit::Aspect, "aspect"),
        (ImageFit::Center, "center"),
    ];
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(try_from = "toml::Value", into = "toml::Value")]
pub enum Hdr {
    #[default]
    Off,
    On,
    Automatic,
}

impl Hdr {
    pub const ALL: [Hdr; 3] = [Hdr::Off, Hdr::On, Hdr::Automatic];

    pub fn for_game(self, game: Hdr) -> Hdr {
        match game {
            Hdr::Automatic => self,
            own => own,
        }
    }

    pub fn shows(self, high_range: bool) -> bool {
        match self {
            Hdr::Off => false,
            Hdr::On => true,
            Hdr::Automatic => high_range,
        }
    }
}

impl TryFrom<toml::Value> for Hdr {
    type Error = String;

    fn try_from(value: toml::Value) -> Result<Hdr, String> {
        match value {
            toml::Value::Boolean(false) => Ok(Hdr::Off),
            toml::Value::Boolean(true) => Ok(Hdr::On),
            toml::Value::String(text) if text == AUTOMATIC => Ok(Hdr::Automatic),
            other => Err(format!("not a choice of HDR: {other}")),
        }
    }
}

impl From<Hdr> for toml::Value {
    fn from(hdr: Hdr) -> toml::Value {
        match hdr {
            Hdr::Off => false.into(),
            Hdr::On => true.into(),
            Hdr::Automatic => AUTOMATIC.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(try_from = "toml::Value", into = "toml::Value")]
pub enum RefreshRate {
    Variable,
    VariableFullScreen,
    Millihertz(u32),
}

impl TryFrom<toml::Value> for RefreshRate {
    type Error = String;

    fn try_from(value: toml::Value) -> Result<RefreshRate, String> {
        match value {
            toml::Value::String(text) if text == VARIABLE => Ok(RefreshRate::Variable),
            toml::Value::String(text) if text == VARIABLE_FULL_SCREEN => {
                Ok(RefreshRate::VariableFullScreen)
            }
            toml::Value::Integer(rate) => u32::try_from(rate)
                .map(RefreshRate::Millihertz)
                .map_err(|error| error.to_string()),
            other => Err(format!("not a refresh rate: {other}")),
        }
    }
}

impl From<RefreshRate> for toml::Value {
    fn from(rate: RefreshRate) -> toml::Value {
        match rate {
            RefreshRate::Variable => VARIABLE.into(),
            RefreshRate::VariableFullScreen => VARIABLE_FULL_SCREEN.into(),
            RefreshRate::Millihertz(rate) => i64::from(rate).into(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Offer {
    pub name: String,
    pub television: bool,
    pub rates: Vec<u32>,
    pub variable: bool,
    pub variable_minimum: Option<u32>,
    pub width: i32,
    pub height: i32,
    pub scales: Vec<f64>,
    pub automatic_scale: f64,
    pub sizes: Vec<(i32, i32)>,
    pub identity: String,
    pub at: (i32, i32),
    pub rotation: u16,
    pub main: bool,
    pub own_color_profile: String,
    pub color_range: bool,
    pub color_depths: Vec<u8>,
    pub hdr: bool,
    pub image_fits: Vec<ImageFit>,
    pub game_content: bool,
    pub fast_response: bool,
    pub refresh: u32,
    pub bits: Option<u8>,
    pub range: ColorRange,
}

impl Displays {
    pub fn load() -> Displays {
        crate::load("displays")
    }

    pub fn layout_for(mut self, identities: &[String]) -> Layout {
        if let Some(exact) = self.layout.remove(&setup(identities)) {
            return exact;
        }
        let known = |layout: &Layout| {
            identities
                .iter()
                .filter(|identity| layout.at.contains_key(*identity))
                .count()
        };
        let Some(mut layout) = self
            .layout
            .into_values()
            .filter(|layout| known(layout) >= 2)
            .max_by_key(known)
        else {
            return Layout::default();
        };
        layout
            .at
            .retain(|identity, _| identities.contains(identity));
        layout
            .mirror
            .retain(|mirror, source| identities.contains(mirror) && identities.contains(source));
        layout.main = layout.main.filter(|main| layout.at.contains_key(main));
        layout
    }

    pub fn refresh_of(&self, identity: &str, connector: &str) -> Option<RefreshRate> {
        chosen_for(&self.refresh, identity, connector)
    }

    pub fn scale_of(&self, identity: &str, connector: &str) -> Option<f64> {
        chosen_for(&self.scale, identity, connector)
    }

    pub fn mode_of(&self, identity: &str, connector: &str) -> Option<(i32, i32)> {
        chosen_for(&self.mode, identity, connector)
    }

    pub fn rotation_of(&self, identity: &str, connector: &str) -> Option<u16> {
        chosen_for(&self.rotation, identity, connector)
    }

    pub fn color_profile_of(&self, identity: &str, connector: &str) -> Option<String> {
        chosen_for(&self.color_profile, identity, connector)
    }

    pub fn color_range_of(&self, identity: &str, connector: &str) -> ColorRange {
        chosen_for(&self.color_range, identity, connector).unwrap_or_default()
    }

    pub fn color_depth_of(&self, identity: &str, connector: &str) -> Option<u8> {
        chosen_for(&self.color_depth, identity, connector).filter(|depth| *depth != 0)
    }

    pub fn saturation_of(&self, identity: &str, connector: &str) -> f32 {
        chosen_for(&self.saturation, identity, connector)
            .filter(|saturation| SATURATION.contains(saturation))
            .unwrap_or(1.0)
    }

    pub fn temperature_of(&self, identity: &str, connector: &str) -> f32 {
        chosen_for(&self.temperature, identity, connector)
            .filter(|temperature| TEMPERATURE.contains(temperature))
            .unwrap_or_default()
    }

    pub fn hdr_of(&self, identity: &str, connector: &str) -> Hdr {
        chosen_for(&self.hdr, identity, connector).unwrap_or_default()
    }

    pub fn sdr_brightness_of(&self, identity: &str, connector: &str) -> u16 {
        chosen_for(&self.sdr_brightness, identity, connector)
            .filter(|nits| SDR_BRIGHTNESS.contains(nits))
            .unwrap_or(REFERENCE_WHITE)
    }

    pub fn image_fit_of(&self, identity: &str, connector: &str) -> ImageFit {
        chosen_for(&self.image_fit, identity, connector).unwrap_or_default()
    }

    pub fn store_hdr(display: &str, hdr: Hdr) -> io::Result<()> {
        crate::store_at("displays", &["hdr", display], hdr.into())
    }

    pub fn store_image_fit(display: &str, fit: &str) -> io::Result<()> {
        crate::store_at("displays", &["image-fit", display], fit.into())
    }

    pub fn store_sdr_brightness(display: &str, nits: u16) -> io::Result<()> {
        let nits = i64::from(nits);
        crate::store_at("displays", &["sdr-brightness", display], nits.into())
    }

    pub fn store_color_range(display: &str, range: ColorRange) -> io::Result<()> {
        crate::store_at("displays", &["color-range", display], range.key().into())
    }

    pub fn store_color_depth(display: &str, depth: Option<u8>) -> io::Result<()> {
        let depth = i64::from(depth.unwrap_or_default());
        crate::store_at("displays", &["color-depth", display], depth.into())
    }

    pub fn store_saturation(display: &str, saturation: f32) -> io::Result<()> {
        crate::store_at("displays", &["saturation", display], saturation.into())
    }

    pub fn store_temperature(display: &str, temperature: f32) -> io::Result<()> {
        crate::store_at("displays", &["temperature", display], temperature.into())
    }

    pub fn store_color_profile(display: &str, choice: &str) -> io::Result<()> {
        crate::store_at("displays", &["color-profile", display], choice.into())
    }

    pub fn store_rotation(display: &str, degrees: u16) -> io::Result<()> {
        crate::store_at(
            "displays",
            &["rotation", display],
            i64::from(degrees).into(),
        )
    }

    pub fn store_resolutions_as_list(listed: bool) -> io::Result<()> {
        crate::store_at("displays", &["resolutions-as-list"], listed.into())
    }

    pub fn store_night_shift(key: &str, value: impl Into<toml::Value>) -> io::Result<()> {
        crate::store_at("displays", &["night-shift", key], value.into())
    }

    pub fn store_mode(display: &str, (width, height): (i32, i32)) -> io::Result<()> {
        let size = vec![i64::from(width), i64::from(height)];
        crate::store_at("displays", &["mode", display], size.into())
    }

    pub fn store_refresh(display: &str, rate: RefreshRate) -> io::Result<()> {
        crate::store_at("displays", &["refresh", display], rate.into())
    }

    pub fn store_scale(display: &str, scale: f64) -> io::Result<()> {
        crate::store_at("displays", &["scale", display], scale.into())
    }

    pub fn store_layout(setup: &str, layout: &Layout) -> io::Result<()> {
        let places = layout
            .at
            .iter()
            .map(|(display, (x, y))| (display.clone(), vec![i64::from(*x), i64::from(*y)].into()))
            .collect::<toml::Table>();
        let mirrors = layout
            .mirror
            .iter()
            .map(|(mirror, source)| (mirror.clone(), source.as_str().into()))
            .collect::<toml::Table>();
        let main = layout
            .main
            .as_deref()
            .map(|main| ("main".to_owned(), main.into()));
        let layout = toml::Table::from_iter(main.into_iter().chain([
            ("at".to_owned(), places.into()),
            ("mirror".to_owned(), mirrors.into()),
        ]));
        crate::store_at("displays", &["layout", setup], layout.into())
    }
}

fn chosen_for<T: Clone>(
    choices: &BTreeMap<String, T>,
    identity: &str,
    connector: &str,
) -> Option<T> {
    let shared = identity.strip_suffix(&format!(" @{connector}"));
    choices
        .get(identity)
        .or_else(|| choices.get(shared?))
        .or_else(|| choices.get(connector))
        .cloned()
}

pub fn setup(identities: &[String]) -> String {
    let mut sorted = identities.to_vec();
    sorted.sort();
    sorted.join("+")
}

pub fn runtime_path(name: &str) -> Option<PathBuf> {
    std::env::var_os("MALAYSIA_RUNTIME_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join("malaysia"))
        })
        .map(|dir| dir.join(name))
}

fn offers_path() -> Option<PathBuf> {
    runtime_path("displays.toml")
}

pub fn wallpaper_miniature_path() -> Option<PathBuf> {
    runtime_path("wallpaper.png")
}

pub fn current_desktop_path() -> Option<PathBuf> {
    runtime_path("desktop")
}

pub fn current_desktop() -> Option<u32> {
    std::fs::read_to_string(current_desktop_path()?)
        .ok()?
        .trim()
        .parse()
        .ok()
}

pub fn publish_session_display(wayland: &str, x11: &str) -> io::Result<()> {
    let path = runtime_path("session-display")
        .ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is not set"))?;
    replace_file(&path, format!("{wayland}\n{x11}\n").as_bytes(), 0o644)
}

pub fn publish_current_desktop(desktop: Option<u32>) -> io::Result<()> {
    let path =
        current_desktop_path().ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is not set"))?;
    let text = desktop
        .map(|desktop| desktop.to_string())
        .unwrap_or_default();
    replace_file(&path, text.as_bytes(), 0o644)
}

pub fn offers() -> BTreeMap<String, Offer> {
    offers_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| toml::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn display_identity(connector: &str) -> String {
    offers()
        .remove(connector)
        .map(|offer| offer.identity)
        .filter(|identity| !identity.is_empty())
        .unwrap_or_else(|| connector.to_owned())
}

pub fn publish_offers(offers: &BTreeMap<String, Offer>) -> io::Result<()> {
    let path = offers_path().ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is not set"))?;
    let text = toml::to_string(offers).map_err(io::Error::other)?;
    replace_file(&path, text.as_bytes(), 0o644)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refresh_rate_is_stored_as_millihertz_or_variable_and_a_scale_as_a_number() {
        let text = "[refresh]\nDP-1 = \"variable\"\neDP-1 = 143973\n[scale]\neDP-1 = 1.25\n";
        let displays: Displays = toml::from_str(text).unwrap();
        assert_eq!(displays.refresh["DP-1"], RefreshRate::Variable);
        assert_eq!(displays.refresh["eDP-1"], RefreshRate::Millihertz(143973));
        assert_eq!(displays.scale["eDP-1"], 1.25);
        assert_eq!(
            toml::Value::from(RefreshRate::Millihertz(60000)),
            toml::Value::Integer(60000)
        );
    }

    #[test]
    fn hdr_stored_as_a_switch_stays_the_same_and_automatic_is_on_only_with_its_content() {
        let text = "[hdr]\nA = true\nB = false\nC = \"automatic\"\n";
        let displays: Displays = toml::from_str(text).unwrap();
        let [a, b, c, unset] = ["A", "B", "C", "D"].map(|id| displays.hdr_of(id, id));
        assert_eq!(
            [a, b, c, unset],
            [Hdr::On, Hdr::Off, Hdr::Automatic, Hdr::Off]
        );
        assert!(a.shows(false) && !b.shows(true) && c.shows(true) && !c.shows(false));
        assert_eq!(toml::Value::from(a), toml::Value::Boolean(true));
        assert!(!a.for_game(Hdr::Off).shows(true));
        assert!(b.for_game(Hdr::On).shows(false));
        assert_eq!(c.for_game(Hdr::Automatic), Hdr::Automatic);
    }

    #[test]
    fn a_twin_display_has_its_own_choice_or_else_the_one_made_before_its_twin_came() {
        let text = "[scale]\n\"HIK 1\" = 1.25\n\"HIK 1 @DP-1\" = 2.0\nDP-3 = 1.5\n";
        let displays: Displays = toml::from_str(text).unwrap();
        assert_eq!(displays.scale_of("HIK 1 @DP-1", "DP-1"), Some(2.0));
        assert_eq!(displays.scale_of("HIK 1 @HDMI-A-1", "HDMI-A-1"), Some(1.25));
        assert_eq!(displays.scale_of("XMI 2", "DP-3"), Some(1.5));
    }

    #[test]
    fn night_shift_follows_its_schedule_across_midnight_and_a_manual_choice_wins_until_it_ends() {
        let night = NightShift {
            scheduled: true,
            ..NightShift::default()
        };
        assert!(night.on(23 * 60, 0));
        assert!(night.on(6 * 60, 0));
        assert!(!night.on(12 * 60, 0));
        for second in [0, 45] {
            assert_eq!(night.schedule_end(23 * 60, second), 8 * 3600);
        }
        let paused = NightShift {
            manual_on: false,
            manual_until: 100,
            ..night
        };
        assert!(!paused.on(23 * 60, 99));
        assert!(paused.on(23 * 60, 100));
    }

    #[test]
    fn a_warmer_night_shift_takes_more_blue_than_green_and_keeps_all_the_red() {
        let tint = |warmth| {
            NightShift {
                warmth,
                ..NightShift::default()
            }
            .tint()
        };
        let (cool, warm) = (tint(0.0), tint(1.0));
        assert_eq!((cool[0], warm[0]), (1.0, 1.0));
        assert!(warm[1] < cool[1] && warm[2] < cool[2]);
        assert!(cool[1] - warm[1] < cool[2] - warm[2]);
    }

    #[test]
    fn a_warmer_display_loses_blue_a_cooler_one_red_and_the_middle_changes_nothing() {
        assert_eq!(white_at(0.0), [1.0; 3]);
        let ([warm_red, _, warm_blue], [cool_red, _, cool_blue]) = (white_at(1.0), white_at(-1.0));
        assert!(warm_red == 1.0 && warm_blue < 0.9);
        assert!(cool_blue == 1.0 && cool_red < 0.9);
        assert!(white_at(0.5)[2] > warm_blue && white_at(-0.5)[0] > cool_red);
    }

    #[test]
    fn a_new_set_of_displays_keeps_the_places_of_the_most_displays_it_already_knows() {
        let text = "[layout.\"A+B\"]\nmain = \"A\"\nat = { A = [0, 0], B = [1536, 0] }\n\
                    [layout.\"B+C+D\"]\nmain = \"D\"\nat = { B = [0, 0], C = [0, 900], D = [9, 9] }\n";
        let displays: Displays = toml::from_str(text).unwrap();
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        let reused = displays.clone().layout_for(&names(&["A", "B", "E"]));
        assert_eq!(reused.main.as_deref(), Some("A"));
        assert_eq!(reused.at.len(), 2);
        let partial = displays.clone().layout_for(&names(&["B", "C", "E"]));
        assert_eq!(partial.main, None);
        assert_eq!(partial.at["C"], (0, 900));
        assert!(!partial.at.contains_key("D"));
        assert_eq!(displays.layout_for(&names(&["A", "E"])), Layout::default());
    }
}
