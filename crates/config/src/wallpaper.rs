mod lock;

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ctappearance::xdg;
use serde::{Deserialize, Deserializer, Serialize};

use self::lock::own_on_lock;
use crate::black_hole::{BLACK_HOLE, BlackHole};
use crate::displays::{display_identity, offers};
use crate::fluid_ink::{FLUID_INK, FluidInk, INK_LOOK, InkPalette, fluid_ink_thumbnail};
use crate::solar_system::{
    SOLAR_LOOK, SOLAR_SYSTEM, SOLAR_VIEW, SolarAim, SolarSystem, solar_system_thumbnail,
};

const DOMAIN: &str = "wallpaper";
const DESKTOPS: &str = "desktop";
const DISPLAYS: &str = "display";
const DESKTOP_DISPLAYS: &str = "desktop-display";
const OWN: [&str; 16] = [
    "picture",
    "color",
    FLUID_INK,
    SOLAR_SYSTEM,
    "appearance",
    "scale",
    "crop",
    "paused",
    "shader",
    SNOW,
    RAIN,
    BLACK_HOLE,
    SHADER_OPTIONS,
    SHUFFLE,
    "shuffle-every",
    "shuffled-at",
];
const SHUFFLE: &str = "shuffle";
const LOCK: &str = "lock";
pub const LOCK_DESKTOP: u32 = u32::MAX;
const OWN_ON_DISPLAYS: &str = "displays";
pub const SNOW: &str = "snow";
pub const RAIN: &str = "rain";
pub const SUN: &str = "sun";
const SHADER_OPTIONS: &str = "shader-options";
pub const FOLDER_POOL: &str = "folder:";
pub const COLLECTION_POOL: &str = "collection:";
const DEFAULT_PICTURE: &str = "wallpapers/Collapse.heic";
const PICTURES: [&str; 5] = ["heic", "heif", "png", "jpg", "jpeg"];
const VIDEOS: [&str; 4] = ["mp4", "mov", "mkv", "webm"];
const SHADERS: [&str; 1] = ["frag"];
pub const WALLPAPER_COLORS: [[u8; 3]; 31] = [
    [0x00, 0x00, 0x00],
    [0x68, 0x67, 0xaf],
    [0x14, 0xaf, 0xd0],
    [0xe1, 0x6e, 0x79],
    [0x41, 0x54, 0xd6],
    [0xfd, 0xdb, 0xca],
    [0xf2, 0xde, 0xc9],
    [0xd4, 0xa6, 0x56],
    [0xcd, 0x4b, 0x93],
    [0xea, 0x3e, 0x24],
    [0xf6, 0xd3, 0xce],
    [0xe3, 0xe4, 0xe5],
    [0xfc, 0xdd, 0xe5],
    [0x41, 0x69, 0xaa],
    [0x34, 0x54, 0x88],
    [0x65, 0x71, 0x85],
    [0x5f, 0x5f, 0x5f],
    [0xd7, 0xd7, 0xd7],
    [0x91, 0x91, 0x91],
    [0x4b, 0x4b, 0x4b],
    [0x2d, 0x2d, 0x2d],
    [0x47, 0x75, 0x68],
    [0xd7, 0xcf, 0xef],
    [0xca, 0xda, 0xeb],
    [0xff, 0xff, 0xff],
    [0x7a, 0x7b, 0x80],
    [0xbe, 0xbf, 0xc4],
    [0x54, 0x55, 0x54],
    [0x00, 0x79, 0x73],
    [0x6a, 0xc4, 0xa2],
    [0xfd, 0xb8, 0x13],
];

pub type ShaderOptions = BTreeMap<String, toml::Value>;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct WallpaperSpot {
    pub desktop: Option<u32>,
    pub display: Option<String>,
    pub on_lock: bool,
}

impl WallpaperSpot {
    pub fn main_display() -> WallpaperSpot {
        let main = offers().into_iter().find(|(_, offer)| offer.main);
        WallpaperSpot {
            desktop: None,
            display: main.map(|(connector, _)| display_identity(&connector)),
            on_lock: false,
        }
    }

    pub fn chosen(&self) -> WallpaperSpot {
        self.chosen_in(&crate::table(DOMAIN))
    }

    fn chosen_in(&self, table: &toml::Table) -> WallpaperSpot {
        let displays = self.display.iter().flat_map(|display| {
            let twins = display.rsplit_once(" @").map(|(shared, _)| shared);
            [Some(display.as_str()), twins].into_iter().flatten()
        });
        let displays: Vec<Option<&str>> = displays.map(Some).chain([None]).collect();
        let locks = displays
            .iter()
            .filter(|_| self.on_lock && own_on_lock(table))
            .map(|display| WallpaperSpot {
                desktop: None,
                display: display.map(str::to_owned),
                on_lock: true,
            });
        let desktops = displays.iter().flat_map(|display| {
            [self.desktop, None].map(|desktop| WallpaperSpot {
                desktop,
                display: display.map(str::to_owned),
                on_lock: false,
            })
        });
        locks
            .chain(desktops)
            .find(|spot| spot.table_in(table).is_some())
            .unwrap_or_default()
    }

    fn path(&self) -> Vec<String> {
        if self.on_lock {
            let display = self.display.clone();
            let own = display.map(|display| [DISPLAYS.to_owned(), display]);
            let own = own.into_iter().flatten();
            return std::iter::once(LOCK.to_owned()).chain(own).collect();
        }
        let desktop = self.desktop.map(|desktop| desktop.to_string());
        match (desktop, self.display.clone()) {
            (Some(desktop), Some(display)) => vec![DESKTOP_DISPLAYS.into(), desktop, display],
            (Some(desktop), None) => vec![DESKTOPS.into(), desktop],
            (None, Some(display)) => vec![DISPLAYS.into(), display],
            (None, None) => Vec::new(),
        }
    }

    fn table_in<'a>(&self, table: &'a toml::Table) -> Option<&'a toml::Table> {
        self.path()
            .iter()
            .try_fold(table, |table, key| table.get(key)?.as_table())
    }

    fn table_in_mut<'a>(&self, table: &'a mut toml::Table) -> Option<&'a mut toml::Table> {
        self.path()
            .iter()
            .try_fold(table, |table, key| table_of(table, key))
    }

    fn forget_in(&self, table: &mut toml::Table) {
        let path = self.path();
        if let Some((key, parents)) = path.split_last()
            && let Some(parent) = parents
                .iter()
                .try_fold(table, |table, key| table_of(table, key))
        {
            parent.remove(key);
        }
    }
}

#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Wallpaper {
    pub picture: Option<PathBuf>,
    pub color: Option<[u8; 3]>,
    pub fluid_ink: FluidInk,
    pub solar_system: SolarSystem,
    pub custom_colors: Vec<[u8; 3]>,
    pub appearance: WallpaperAppearance,
    pub scale: WallpaperScale,
    #[serde(deserialize_with = "shown_part")]
    pub crop: Option<[f32; 4]>,
    pub paused: Option<bool>,
    pub shader: WallpaperShader,
    pub snow: Snow,
    pub rain: Rain,
    pub black_hole: BlackHole,
    pub shader_options: BTreeMap<String, ShaderOptions>,
    pub photos: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    pub shuffle: Option<String>,
    pub shuffle_every: ShuffleEvery,
    pub shuffled_at: Option<u64>,
    pub collections: Vec<WallpaperCollection>,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, PartialEq, Eq, Hash)]
#[serde(from = "String", into = "String")]
pub enum WallpaperShader {
    #[default]
    None,
    Snow,
    Rain,
    BlackHole,
    Sun,
    File(PathBuf),
}

impl WallpaperShader {
    fn options_table(&self) -> Option<String> {
        match self {
            WallpaperShader::Sun => Some(SUN.into()),
            WallpaperShader::File(file) => Some(file_name(file)),
            _ => None,
        }
    }
}

impl From<String> for WallpaperShader {
    fn from(name: String) -> WallpaperShader {
        match name.as_str() {
            "none" => WallpaperShader::None,
            SNOW => WallpaperShader::Snow,
            RAIN => WallpaperShader::Rain,
            BLACK_HOLE => WallpaperShader::BlackHole,
            SUN => WallpaperShader::Sun,
            _ => WallpaperShader::File(name.into()),
        }
    }
}

impl From<WallpaperShader> for String {
    fn from(shader: WallpaperShader) -> String {
        match shader {
            WallpaperShader::None => "none".into(),
            WallpaperShader::Snow => SNOW.into(),
            WallpaperShader::Rain => RAIN.into(),
            WallpaperShader::BlackHole => BLACK_HOLE.into(),
            WallpaperShader::Sun => SUN.into(),
            WallpaperShader::File(file) => file.to_string_lossy().into_owned(),
        }
    }
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum SnowWeather {
    #[default]
    Changing,
    Flurries,
    Snowfall,
    Storm,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq, PartialOrd, Eq, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum SnowDetail {
    Low,
    Medium,
    High,
    #[default]
    Automatic,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum SnowChanges {
    Calm,
    #[default]
    Normal,
    Quick,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum SnowKind {
    Dry,
    #[default]
    Normal,
    Wet,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum SnowMelting {
    Fast,
    #[default]
    Slow,
    Never,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Snow {
    pub detail: SnowDetail,
    pub weather: SnowWeather,
    pub changes: SnowChanges,
    #[serde(deserialize_with = "part")]
    pub least_amount: f32,
    #[serde(deserialize_with = "part")]
    pub amount: f32,
    #[serde(deserialize_with = "part")]
    pub wind: f32,
    pub kind: SnowKind,
    pub melting: SnowMelting,
    pub settles: bool,
    pub with_windows: bool,
    pub follows_pointer: bool,
}

impl Default for Snow {
    fn default() -> Snow {
        Snow {
            detail: SnowDetail::default(),
            weather: SnowWeather::default(),
            changes: SnowChanges::default(),
            least_amount: 0.0,
            amount: 0.5,
            wind: 0.5,
            kind: SnowKind::default(),
            melting: SnowMelting::default(),
            settles: true,
            with_windows: true,
            follows_pointer: true,
        }
    }
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum RainWeather {
    #[default]
    Changing,
    Drizzle,
    Steady,
    Downpour,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Rain {
    pub detail: SnowDetail,
    pub weather: RainWeather,
    #[serde(deserialize_with = "part")]
    pub amount: f32,
    #[serde(deserialize_with = "part")]
    pub size: f32,
    #[serde(deserialize_with = "part")]
    pub fog: f32,
    #[serde(deserialize_with = "part")]
    pub fall: f32,
    #[serde(deserialize_with = "part")]
    pub wind: f32,
    #[serde(deserialize_with = "part")]
    pub drying: f32,
    pub settles: bool,
    pub runs_down_sides: bool,
    pub over_windows: bool,
    pub follows_pointer: bool,
}

impl Default for Rain {
    fn default() -> Rain {
        Rain {
            detail: SnowDetail::default(),
            weather: RainWeather::default(),
            amount: 0.5,
            size: 0.5,
            fog: 0.6,
            fall: 0.5,
            wind: 0.5,
            drying: 0.5,
            settles: true,
            runs_down_sides: true,
            over_windows: false,
            follows_pointer: true,
        }
    }
}

pub(crate) fn part<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, 0.0..=1.0)
}

fn shown_part<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<[f32; 4]>, D::Error> {
    let crop = <[f32; 4]>::deserialize(deserializer)?;
    let [_, _, width, height] = crop;
    match crop.iter().all(|side| side.is_finite()) && width > 0.0 && height > 0.0 {
        true => Ok(Some(crop)),
        false => Err(serde::de::Error::custom("shows no part of the picture")),
    }
}

#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct WallpaperCollection {
    pub name: String,
    pub folders: Vec<PathBuf>,
    pub images: Vec<PathBuf>,
}

impl WallpaperCollection {
    pub fn wallpapers(&self) -> Vec<PathBuf> {
        let in_folders = self.folders.iter().flat_map(|folder| wallpapers_in(folder));
        in_folders.chain(self.images.iter().cloned()).collect()
    }

    pub fn pool(&self) -> String {
        format!("{COLLECTION_POOL}{}", self.name)
    }
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum ShuffleEvery {
    Login,
    Hourly,
    #[default]
    Daily,
}

impl ShuffleEvery {
    pub fn seconds(self) -> Option<u64> {
        match self {
            ShuffleEvery::Login => None,
            ShuffleEvery::Hourly => Some(3600),
            ShuffleEvery::Daily => Some(86400),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum WallpaperChoice {
    Picture(PathBuf),
    Color([u8; 3]),
    FluidInk,
    SolarSystem,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum WallpaperScale {
    #[default]
    Fill,
    Fit,
    Stretch,
    Center,
    Custom,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum WallpaperAppearance {
    #[default]
    Automatic,
    Light,
    Dark,
}

impl Wallpaper {
    pub fn load() -> Wallpaper {
        crate::load(DOMAIN)
    }

    pub fn load_on(spot: &WallpaperSpot) -> Wallpaper {
        Wallpaper::load_with_default(spot, default_wallpaper())
    }

    pub fn load_with_default(spot: &WallpaperSpot, default: Option<PathBuf>) -> Wallpaper {
        let chosen: Wallpaper = crate::tolerant(seen_on(crate::table(DOMAIN), spot));
        chosen.or_default_picture(default)
    }

    fn or_default_picture(mut self, default: Option<PathBuf>) -> Wallpaper {
        if self.is_unchosen() {
            self.picture = default;
        }
        self
    }

    fn is_unchosen(&self) -> bool {
        let animated = self.fluid_ink.shown || self.solar_system.shown;
        self.picture.is_none() && self.color.is_none() && !animated
    }

    pub fn own_spots() -> Vec<WallpaperSpot> {
        own_spots_in(&crate::table(DOMAIN))
    }

    pub fn make_own(spot: &WallpaperSpot) -> io::Result<()> {
        crate::edit(DOMAIN, |table| make_own_in(table, spot))
    }

    pub fn show_on_all_desktops(spot: &WallpaperSpot) -> io::Result<()> {
        crate::edit(DOMAIN, |table| {
            forget_while(table, spot, |chosen| chosen.desktop.is_some());
        })
    }

    pub fn show_on_all_displays(spot: &WallpaperSpot) -> io::Result<()> {
        crate::edit(DOMAIN, |table| {
            forget_while(table, spot, |chosen| chosen.display.is_some());
        })
    }

    pub fn store_picture(spot: &WallpaperSpot, picture: &Path) -> io::Result<()> {
        edit_on(spot, |table| {
            table.remove(SHUFFLE);
            choose(table, &WallpaperChoice::Picture(picture.to_owned()));
        })
    }

    pub fn store_color(spot: &WallpaperSpot, color: [u8; 3], custom: bool) -> io::Result<()> {
        if custom {
            let mut colors = Wallpaper::load().custom_colors;
            colors.retain(|kept| *kept != color);
            colors.insert(0, color);
            store_custom_colors(&colors)?;
        }
        edit_on(spot, |table| {
            table.remove(SHUFFLE);
            choose(table, &WallpaperChoice::Color(color));
        })
    }

    pub fn store_fluid_ink(spot: &WallpaperSpot) -> io::Result<()> {
        edit_on(spot, |table| {
            table.remove(SHUFFLE);
            choose(table, &WallpaperChoice::FluidInk);
        })
    }

    pub fn store_solar_system(spot: &WallpaperSpot) -> io::Result<()> {
        edit_on(spot, |table| {
            table.remove(SHUFFLE);
            choose(table, &WallpaperChoice::SolarSystem);
        })
    }

    pub fn store_solar_option(
        spot: &WallpaperSpot,
        display: Option<&str>,
        key: &str,
        value: impl Serialize,
    ) -> io::Result<()> {
        let value = toml::Value::try_from(value).map_err(io::Error::other)?;
        edit_on(spot, |table| set_solar_option(table, display, key, value))
    }

    pub fn store_solar_own(
        spot: &WallpaperSpot,
        display: &str,
        options: &[&str],
        own: bool,
    ) -> io::Result<()> {
        edit_on(spot, |table| make_solar_own(table, display, options, own))
    }

    pub fn store_solar_aim(
        spot: &WallpaperSpot,
        display: Option<&str>,
        aim: &SolarAim,
    ) -> io::Result<()> {
        let aim = toml::Table::try_from(aim).map_err(io::Error::other)?;
        edit_on(spot, |table| {
            for (key, value) in aim {
                set_solar_option(table, display, &key, value);
            }
        })
    }

    pub fn forget_solar_request(spot: &WallpaperSpot) -> io::Result<()> {
        edit_on(spot, |table| {
            if let Some(solar) = table_of(table, SOLAR_SYSTEM) {
                solar.remove("now");
                solar.remove("explore");
            }
        })
    }

    pub fn store_ink_option(
        spot: &WallpaperSpot,
        display: Option<&str>,
        key: &str,
        value: impl Serialize,
    ) -> io::Result<()> {
        let value = toml::Value::try_from(value).map_err(io::Error::other)?;
        edit_on(spot, |table| set_ink_option(table, display, key, value))
    }

    pub fn store_custom_inks(
        spot: &WallpaperSpot,
        display: Option<&str>,
        inks: &[[u8; 3]],
        background: [u8; 3],
    ) -> io::Result<()> {
        let inks: Vec<toml::Value> = inks.iter().copied().map(channels).collect();
        edit_on(spot, |table| {
            set_ink_option(table, display, "palette", "custom".into());
            set_ink_option(table, display, "inks", inks.into());
            set_ink_option(table, display, "background", channels(background));
        })
    }

    pub fn store_same_inks(
        spot: &WallpaperSpot,
        displays: &[String],
        same: bool,
    ) -> io::Result<()> {
        edit_on(spot, |table| {
            set_ink_option(table, None, "same-colors", same.into());
            let ink = table_of(table, FLUID_INK).cloned().unwrap_or_default();
            let owned = ink.get(OWN_ON_DISPLAYS).and_then(toml::Value::as_table);
            let without =
                |display: &&String| !owned.is_some_and(|owned| owned.contains_key(*display));
            for display in displays.iter().filter(without).filter(|_| !same) {
                for key in INK_LOOK {
                    let first = (key == "palette").then(InkPalette::default);
                    let value = ink.get(key).cloned();
                    let value = value.or_else(|| toml::Value::try_from(first?).ok());
                    if let Some(value) = value {
                        set_ink_option(table, Some(display), key, value);
                    }
                }
            }
        })
    }

    pub fn restore_animated(spot: &WallpaperSpot, wallpaper: &str) -> io::Result<()> {
        edit_on(spot, |table| {
            if let Some(options) = table_of(table, wallpaper) {
                options.retain(|key, _| ["shown", "weather"].contains(&key));
            }
        })
    }

    pub fn forget_ink_event(spot: &WallpaperSpot) -> io::Result<()> {
        edit_on(spot, |table| {
            if let Some(ink) = table_of(table, FLUID_INK) {
                ink.remove("now");
            }
        })
    }

    pub fn forget_hole_event(spot: &WallpaperSpot) -> io::Result<()> {
        edit_on(spot, |table| {
            if let Some(hole) = table_of(table, BLACK_HOLE) {
                hole.remove("now");
            }
        })
    }

    pub fn store_shader(spot: &WallpaperSpot, shader: &WallpaperShader) -> io::Result<()> {
        edit_on(spot, |table| {
            table.insert("shader".into(), String::from(shader.clone()).into());
        })
    }

    pub fn edit_black_hole(
        spot: &WallpaperSpot,
        change: impl FnOnce(&mut BlackHole),
    ) -> io::Result<()> {
        edit_on(spot, |table| {
            let stored = table_of(table, BLACK_HOLE).map(|table| table.clone());
            let mut hole = crate::tolerant(stored.unwrap_or_default());
            change(&mut hole);
            table.insert(BLACK_HOLE.into(), hole.changes().into());
        })
    }

    pub fn weather(&self) -> Option<&WallpaperShader> {
        let weather = Some(&self.black_hole.weather);
        weather.filter(|weather| {
            self.shader == WallpaperShader::BlackHole
                && matches!(weather, WallpaperShader::Snow | WallpaperShader::Rain)
        })
    }

    pub fn add_shader(file: &Path) -> io::Result<PathBuf> {
        let name = file.file_stem().ok_or(io::ErrorKind::InvalidInput)?;
        let folder = shaders_folder().ok_or(io::ErrorKind::NotFound)?;
        if file.parent() == Some(&folder) {
            return Ok(file.to_owned());
        }
        std::fs::create_dir_all(&folder)?;
        let source = std::fs::read(file)?;
        let name = name.to_string_lossy();
        let mut number = 1;
        loop {
            let copy = folder.join(match number {
                1 => format!("{name}.frag"),
                _ => format!("{name} {number}.frag"),
            });
            match std::fs::File::create_new(&copy) {
                Ok(mut created) => {
                    created.write_all(&source)?;
                    return Ok(copy);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
                Err(error) => return Err(error),
            }
        }
    }

    pub fn store_shader_option(
        spot: &WallpaperSpot,
        shader: &str,
        key: &str,
        value: impl Into<toml::Value>,
    ) -> io::Result<()> {
        edit_on(spot, |table| {
            crate::set(table, &[shader, key], value.into());
        })
    }

    pub fn store_written_options(
        spot: &WallpaperSpot,
        shader: &WallpaperShader,
        chosen: &[(&str, toml::Value)],
    ) -> io::Result<()> {
        let options = shader.options_table().ok_or(io::ErrorKind::InvalidInput)?;
        edit_on(spot, |table| {
            for (name, value) in chosen {
                crate::set(table, &[SHADER_OPTIONS, &options, name], value.clone());
            }
        })
    }

    pub fn written_options(&self, shader: &WallpaperShader) -> ShaderOptions {
        let options = shader.options_table();
        let stored = options.and_then(|options| self.shader_options.get(&options));
        stored.cloned().unwrap_or_default()
    }

    pub fn remove_custom_color(color: [u8; 3]) -> io::Result<()> {
        let mut colors = Wallpaper::load().custom_colors;
        colors.retain(|kept| *kept != color);
        store_custom_colors(&colors)
    }

    pub fn store_shuffle(spot: &WallpaperSpot, pool: &str) -> io::Result<()> {
        edit_on(spot, |table| {
            table.insert(SHUFFLE.into(), pool.into());
            table.remove("shuffled-at");
        })
    }

    pub fn store_shuffle_every(spot: &WallpaperSpot, every: &str) -> io::Result<()> {
        edit_on(spot, |table| {
            table.insert("shuffle-every".into(), every.into());
        })
    }

    pub fn store_shuffled(
        spot: &WallpaperSpot,
        pool: &str,
        previous: Option<&WallpaperChoice>,
        choice: &WallpaperChoice,
    ) -> io::Result<()> {
        edit_on(spot, |table| {
            if keep_shuffle(table, pool, previous) {
                choose(table, choice);
                let now = unix_seconds(SystemTime::now());
                table.insert("shuffled-at".into(), (now as i64).into());
            }
        })
    }

    pub fn shuffle_due(&self, now: SystemTime) -> bool {
        match (self.shuffled_at, self.shuffle_every.seconds()) {
            (Some(at), Some(every)) => unix_seconds(now).saturating_sub(at) >= every,
            _ => true,
        }
    }

    pub fn shuffle_pool(&self) -> Vec<WallpaperChoice> {
        match self.shuffle.as_deref() {
            Some("colors") => self
                .custom_colors
                .iter()
                .copied()
                .chain(WALLPAPER_COLORS)
                .map(WallpaperChoice::Color)
                .collect(),
            Some("photos") => self
                .photos
                .iter()
                .cloned()
                .map(WallpaperChoice::Picture)
                .collect(),
            Some(pool) => match pool.strip_prefix(FOLDER_POOL) {
                Some(folder) => wallpapers_in(Path::new(folder)),
                None => self
                    .collections
                    .iter()
                    .find(|collection| collection.pool() == pool)
                    .map(WallpaperCollection::wallpapers)
                    .unwrap_or_default(),
            }
            .into_iter()
            .map(WallpaperChoice::Picture)
            .collect(),
            None => Vec::new(),
        }
    }

    pub fn ink(&self) -> Option<&FluidInk> {
        (self.fluid_ink.shown || self.is_unchosen()).then_some(&self.fluid_ink)
    }

    pub fn solar(&self) -> Option<&SolarSystem> {
        self.solar_system.shown.then_some(&self.solar_system)
    }

    pub fn is_paused(&self) -> bool {
        self.paused.unwrap_or_else(|| {
            let drawn = self.solar().is_some() || self.ink().is_some();
            drawn && self.shader == WallpaperShader::None
        })
    }

    pub fn animated_still(&self, scheme_dark: bool) -> Option<PathBuf> {
        match self.solar() {
            Some(solar) => solar_system_thumbnail(solar, solar.dark(scheme_dark)),
            None => {
                let ink = self.ink()?;
                fluid_ink_thumbnail(ink, ink.dark(scheme_dark))
            }
        }
    }

    pub fn choice(&self) -> Option<WallpaperChoice> {
        let picture = self.picture.clone().map(WallpaperChoice::Picture);
        let solar = self.solar().map(|_| WallpaperChoice::SolarSystem);
        let ink = self.ink().map(|_| WallpaperChoice::FluidInk);
        solar
            .or(ink)
            .or(self.color.map(WallpaperChoice::Color))
            .or(picture)
    }

    pub fn store_appearance(spot: &WallpaperSpot, appearance: &str) -> io::Result<()> {
        edit_on(spot, |table| {
            table.insert("appearance".into(), appearance.into());
        })
    }

    pub fn store_scale(spot: &WallpaperSpot, scale: &str) -> io::Result<()> {
        edit_on(spot, |table| {
            table.insert("scale".into(), scale.into());
        })
    }

    pub fn store_paused(spot: &WallpaperSpot, paused: bool) -> io::Result<()> {
        edit_on(spot, |table| {
            table.insert("paused".into(), paused.into());
        })
    }

    pub fn store_crop(spot: &WallpaperSpot, crop: [f32; 4]) -> io::Result<()> {
        edit_on(spot, |table| {
            table.insert("crop".into(), crop.map(f64::from).to_vec().into());
        })
    }

    pub fn add_photos(photos: &[PathBuf]) -> io::Result<()> {
        let mut stored = Wallpaper::load().photos;
        stored.extend(photos.iter().filter(|photo| is_wallpaper(photo)).cloned());
        store_paths("photos", stored)
    }

    pub fn add_folders(folders: &[PathBuf]) -> io::Result<()> {
        let mut stored = Wallpaper::load().folders;
        stored.extend(folders.iter().filter(|folder| folder.is_dir()).cloned());
        store_paths("folders", stored)
    }

    pub fn remove_photo(photo: &Path) -> io::Result<()> {
        let mut stored = Wallpaper::load().photos;
        stored.retain(|kept| kept != photo);
        store_paths("photos", stored)
    }

    pub fn store_collection(
        index: Option<usize>,
        mut collection: WallpaperCollection,
    ) -> io::Result<()> {
        let mut collections = Wallpaper::load().collections;
        collection.name = unique_name(&collections, index, &collection.name);
        let renamed = index
            .and_then(|index| collections.get(index))
            .map(WallpaperCollection::pool);
        let new_pool = collection.pool();
        match index.and_then(|index| collections.get_mut(index)) {
            Some(stored) => *stored = collection,
            None => collections.push(collection),
        }
        let collections = toml::Value::try_from(&collections).map_err(io::Error::other)?;
        crate::edit(DOMAIN, |table| {
            table.insert("collections".into(), collections);
            if let Some(renamed) = renamed {
                replace_pool(table, &renamed, Some(&new_pool));
            }
        })
    }

    pub fn remove_collection(index: usize) -> io::Result<()> {
        let mut collections = Wallpaper::load().collections;
        if index >= collections.len() {
            return Ok(());
        }
        let pool = collections.remove(index).pool();
        let collections = toml::Value::try_from(&collections).map_err(io::Error::other)?;
        crate::edit(DOMAIN, |table| {
            table.insert("collections".into(), collections);
            replace_pool(table, &pool, None);
        })
    }

    pub fn remove_folder(folder: &Path) -> io::Result<()> {
        let mut stored = Wallpaper::load().folders;
        stored.retain(|kept| kept != folder);
        store_paths("folders", stored)?;
        let pool = format!("{FOLDER_POOL}{}", folder.display());
        crate::edit(DOMAIN, |table| {
            replace_pool(table, &pool, None);
        })
    }

    pub fn dark(&self, scheme_dark: bool) -> bool {
        match self.appearance {
            _ if self.solar().is_some() => self.solar_system.dark(scheme_dark),
            _ if self.ink().is_some() => self.fluid_ink.dark(scheme_dark),
            WallpaperAppearance::Automatic => scheme_dark,
            WallpaperAppearance::Light => false,
            WallpaperAppearance::Dark => true,
        }
    }

    pub fn gallery(&self) -> Vec<PathBuf> {
        let mut gallery = system_wallpapers();
        gallery.extend(self.photos.iter().cloned());
        gallery.extend(self.folders.iter().flat_map(|folder| wallpapers_in(folder)));
        gallery.extend(
            self.collections
                .iter()
                .flat_map(WallpaperCollection::wallpapers),
        );
        gallery
    }
}

pub fn uv_window(
    scale: WallpaperScale,
    crop: Option<[f32; 4]>,
    image: (u32, u32),
    surface: (u32, u32),
) -> [f32; 4] {
    let [x, y, width, height] = match (scale, crop) {
        (WallpaperScale::Custom, Some(crop)) => crop,
        _ => [0.0, 0.0, 1.0, 1.0],
    };
    let width_ratio = surface.0 as f32 / (image.0 as f32 * width);
    let height_ratio = surface.1 as f32 / (image.1 as f32 * height);
    let shown = match scale {
        WallpaperScale::Stretch => return [0.0, 0.0, 1.0, 1.0],
        WallpaperScale::Fill | WallpaperScale::Custom => width_ratio.max(height_ratio),
        WallpaperScale::Fit => width_ratio.min(height_ratio),
        WallpaperScale::Center => 1.0,
    };
    let shown_width = width * width_ratio / shown;
    let shown_height = height * height_ratio / shown;
    [
        x + (width - shown_width) / 2.0,
        y + (height - shown_height) / 2.0,
        shown_width,
        shown_height,
    ]
}

pub fn crop_window(
    image: (u32, u32),
    frame: (u32, u32),
    zoom: f32,
    centre: (f32, f32),
) -> [f32; 4] {
    let [_, _, filled_width, filled_height] = uv_window(WallpaperScale::Fill, None, image, frame);
    let (width, height) = (filled_width / zoom, filled_height / zoom);
    [
        (centre.0 - width / 2.0).clamp(0.0, 1.0 - width),
        (centre.1 - height / 2.0).clamp(0.0, 1.0 - height),
        width,
        height,
    ]
}

fn unique_name(collections: &[WallpaperCollection], index: Option<usize>, wanted: &str) -> String {
    let base = match wanted.trim() {
        "" => "Collection",
        trimmed => trimmed,
    };
    let taken = |name: &str| {
        collections
            .iter()
            .enumerate()
            .any(|(at, collection)| Some(at) != index && collection.name == name)
    };
    (1..)
        .map(|number| match number {
            1 => base.to_owned(),
            _ => format!("{base} {number}"),
        })
        .find(|name| !taken(name))
        .expect("an unused name")
}

fn store_paths(key: &str, mut paths: Vec<PathBuf>) -> io::Result<()> {
    let mut seen = Vec::new();
    paths.retain(|path| {
        !seen.contains(path) && {
            seen.push(path.clone());
            true
        }
    });
    let paths: Vec<String> = paths
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    crate::store(DOMAIN, key, paths)
}

fn seen_on(mut table: toml::Table, spot: &WallpaperSpot) -> toml::Table {
    let chosen = spot.chosen_in(&table);
    if chosen != WallpaperSpot::default()
        && let Some(own) = chosen.table_in(&table).cloned()
    {
        for key in OWN {
            table.remove(key);
        }
        table.extend(own);
    }
    table
}

fn own_spots_in(table: &toml::Table) -> Vec<WallpaperSpot> {
    fn tables<'a>(table: &'a toml::Table, key: &str) -> Vec<(&'a String, &'a toml::Table)> {
        let tables = table.get(key).and_then(toml::Value::as_table);
        tables
            .into_iter()
            .flatten()
            .filter_map(|(key, own)| Some((key, own.as_table()?)))
            .collect()
    }
    let spot = |desktop: Option<&String>, display: Option<&String>| {
        Some(WallpaperSpot {
            desktop: desktop.map(|desktop| desktop.parse()).transpose().ok()?,
            display: display.cloned(),
            on_lock: false,
        })
    };
    let lock = table.get(LOCK).and_then(toml::Value::as_table);
    let lock = lock.filter(|_| own_on_lock(table));
    let on_lock = |display: Option<&String>| WallpaperSpot {
        desktop: None,
        display: display.cloned(),
        on_lock: true,
    };
    let locks = lock.into_iter().flat_map(|own| {
        let displays = tables(own, DISPLAYS).into_iter();
        std::iter::once(on_lock(None)).chain(displays.map(|(display, _)| on_lock(Some(display))))
    });
    let desktops = tables(table, DESKTOPS).into_iter();
    let displays = tables(table, DISPLAYS).into_iter();
    let both = tables(table, DESKTOP_DISPLAYS)
        .into_iter()
        .flat_map(|(desktop, own)| own.keys().map(move |display| (desktop, display)));
    desktops
        .filter_map(|(desktop, _)| spot(Some(desktop), None))
        .chain(displays.filter_map(|(display, _)| spot(None, Some(display))))
        .chain(both.filter_map(|(desktop, display)| spot(Some(desktop), Some(display))))
        .chain(locks)
        .collect()
}

fn make_own_in(table: &mut toml::Table, spot: &WallpaperSpot) {
    let mut own = seen_on(table.clone(), spot);
    own.retain(|key, _| OWN.contains(&key));
    let same_ink = table_of(&mut own, FLUID_INK)
        .and_then(|ink| ink.get("same-colors")?.as_bool())
        .unwrap_or(true);
    for (animated, follows) in [(SOLAR_SYSTEM, true), (FLUID_INK, !same_ink)] {
        if let Some(display) = &spot.display
            && let Some(wallpaper) = table_of(&mut own, animated)
            && let Some(toml::Value::Table(mut displays)) = wallpaper.remove(OWN_ON_DISPLAYS)
            && let Some(toml::Value::Table(options)) = displays.remove(display)
            && follows
        {
            wallpaper.extend(options);
        }
    }
    if let Some(display) = &spot.display
        && let Some(hole) = table_of(&mut own, BLACK_HOLE)
        && let Some(toml::Value::Table(mut displays)) = hole.remove(OWN_ON_DISPLAYS)
        && hole.remove("spread") == Some("own".into())
        && let Some(toml::Value::Table(scene)) = displays.remove(display)
    {
        hole.retain(|key, _| ["weather", "cinematic"].contains(&key));
        hole.extend(scene);
    }
    let path = spot.path();
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    crate::set(table, &path, own.into());
}

fn forget_while(
    table: &mut toml::Table,
    spot: &WallpaperSpot,
    own: impl Fn(&WallpaperSpot) -> bool,
) {
    let mut chosen = spot.chosen_in(table);
    while own(&chosen) {
        chosen.forget_in(table);
        chosen = spot.chosen_in(table);
    }
}

fn edit_on(spot: &WallpaperSpot, change: impl FnOnce(&mut toml::Table)) -> io::Result<()> {
    crate::edit(DOMAIN, |table| {
        let chosen = spot.chosen_in(table);
        if let Some(own) = chosen.table_in_mut(table) {
            change(own);
        }
    })
}

fn replace_pool(table: &mut toml::Table, pool: &str, new: Option<&str>) {
    for spot in own_spots_in(table).into_iter().chain([Default::default()]) {
        if let Some(own) = spot.table_in_mut(table)
            && own.get(SHUFFLE).and_then(toml::Value::as_str) == Some(pool)
        {
            match new {
                Some(new) => own.insert(SHUFFLE.into(), new.into()),
                None => own.remove(SHUFFLE),
            };
        }
    }
}

fn store_custom_colors(colors: &[[u8; 3]]) -> io::Result<()> {
    let colors: Vec<toml::Value> = colors.iter().copied().map(channels).collect();
    crate::store(DOMAIN, "custom-colors", colors)
}

fn channels(color: [u8; 3]) -> toml::Value {
    color.map(i64::from).to_vec().into()
}

fn table_choice(table: &toml::Table) -> Option<WallpaperChoice> {
    crate::tolerant::<Wallpaper>(table.clone()).choice()
}

fn keep_shuffle(table: &toml::Table, pool: &str, previous: Option<&WallpaperChoice>) -> bool {
    table.get(SHUFFLE).and_then(toml::Value::as_str) == Some(pool)
        && table_choice(table).as_ref() == previous
}

fn solar_in(table: &toml::Table) -> SolarSystem {
    let solar = table.get(SOLAR_SYSTEM).and_then(toml::Value::as_table);
    crate::tolerant(solar.cloned().unwrap_or_default())
}

fn set_solar_option(table: &mut toml::Table, display: Option<&str>, key: &str, value: toml::Value) {
    let solar = solar_in(table);
    let owns = |display: &&str| {
        [&SOLAR_VIEW[..], &SOLAR_LOOK[..]]
            .iter()
            .any(|options| options.contains(&key) && solar.owns(display, options))
    };
    let own = display.filter(owns);
    let mut set = |key: &str, value| match own {
        Some(display) => {
            crate::set(table, &[SOLAR_SYSTEM, OWN_ON_DISPLAYS, display, key], value);
        }
        None => crate::set(table, &[SOLAR_SYSTEM, key], value),
    };
    set(key, value);
    if key == "place" {
        set("flown", vec![0.0; 3].into());
    }
    play_what_is_asked(table, key);
}

fn set_ink_option(table: &mut toml::Table, display: Option<&str>, key: &str, value: toml::Value) {
    match display.filter(|_| INK_LOOK.contains(&key)) {
        Some(display) => crate::set(table, &[FLUID_INK, OWN_ON_DISPLAYS, display, key], value),
        None => crate::set(table, &[FLUID_INK, key], value),
    }
    play_what_is_asked(table, key);
}

fn play_what_is_asked(table: &mut toml::Table, key: &str) {
    if key == "now" {
        table.insert("paused".into(), false.into());
    }
}

fn make_solar_own(table: &mut toml::Table, display: &str, options: &[&str], own: bool) {
    let shown = toml::Table::try_from(solar_in(table).on(display)).unwrap_or_default();
    for key in options {
        let path = [SOLAR_SYSTEM, OWN_ON_DISPLAYS, display, key];
        match shown.get(*key).filter(|_| own) {
            Some(value) => crate::set(table, &path, value.clone()),
            None => {
                let stored = path[..3]
                    .iter()
                    .try_fold(&mut *table, |table, key| table_of(table, key));
                if let Some(stored) = stored {
                    stored.remove(*key);
                }
            }
        }
    }
}

fn table_of<'a>(table: &'a mut toml::Table, key: &str) -> Option<&'a mut toml::Table> {
    table.get_mut(key).and_then(toml::Value::as_table_mut)
}

fn choose(table: &mut toml::Table, choice: &WallpaperChoice) {
    for animated in [FLUID_INK, SOLAR_SYSTEM] {
        if let Some(options) = table_of(table, animated) {
            options.remove("shown");
        }
    }
    match choice {
        WallpaperChoice::Picture(picture) => {
            table.remove("color");
            table.insert("picture".into(), picture.to_string_lossy().as_ref().into());
        }
        WallpaperChoice::Color(color) => {
            table.remove("picture");
            table.insert("color".into(), channels(*color));
        }
        WallpaperChoice::FluidInk => crate::set(table, &[FLUID_INK, "shown"], true.into()),
        WallpaperChoice::SolarSystem => {
            crate::set(table, &[SOLAR_SYSTEM, "shown"], true.into());
        }
    }
}

pub fn pick(
    pool: &[WallpaperChoice],
    previous: Option<&WallpaperChoice>,
    seed: u64,
) -> Option<WallpaperChoice> {
    let fresh: Vec<&WallpaperChoice> = pool
        .iter()
        .filter(|choice| Some(*choice) != previous)
        .collect();
    let shown = if fresh.is_empty() {
        pool.iter().collect()
    } else {
        fresh
    };
    shown
        .get((seed % shown.len().max(1) as u64) as usize)
        .map(|&choice| choice.clone())
}

pub fn wallpapers_in(folder: &Path) -> Vec<PathBuf> {
    let mut wallpapers: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_wallpaper(path))
        .collect();
    wallpapers.sort();
    wallpapers
}

fn file_name(file: &Path) -> String {
    let name = file.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

pub fn shaders_folder() -> Option<PathBuf> {
    Some(xdg::data_home()?.join("malaysia/shaders"))
}

pub fn shaders() -> Vec<PathBuf> {
    let mut shaders = shaders_folder().map_or_else(Vec::new, |folder| wallpapers_in(&folder));
    shaders.retain(|file| is_shader(file));
    shaders
}

pub fn default_wallpaper() -> Option<PathBuf> {
    let installed = || {
        let mut files = xdg::data_dirs()
            .into_iter()
            .map(|dir| dir.join(DEFAULT_PICTURE));
        files.find(|file| file.is_file())
    };
    std::env::var_os("MALAYSIA_WALLPAPER")
        .map(PathBuf::from)
        .or_else(installed)
}

pub fn system_wallpapers() -> Vec<PathBuf> {
    xdg::data_dirs()
        .iter()
        .flat_map(|dir| wallpapers_in(&dir.join("wallpapers")))
        .collect()
}

fn is_wallpaper(path: &Path) -> bool {
    has_extension(path, &PICTURES) || is_video(path) || is_shader(path)
}

pub fn is_shader(path: &Path) -> bool {
    has_extension(path, &SHADERS)
}

pub fn is_video(path: &Path) -> bool {
    has_extension(path, &VIDEOS)
}

fn has_extension(path: &Path, known: &[&str]) -> bool {
    path.extension().is_some_and(|extension| {
        known
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

fn unix_seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

pub fn thumbnail_path(file: &Path, dark: bool) -> Option<PathBuf> {
    let modified = std::fs::metadata(file)
        .and_then(|metadata| metadata.modified())
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?;
    let mut hasher = DefaultHasher::new();
    (file, modified).hash(&mut hasher);
    let look = if dark { "-dark" } else { "" };
    Some(thumbnails_dir()?.join(format!("{:016x}{look}.png", hasher.finish())))
}

pub fn frame_path(file: &Path, dark: bool) -> Option<PathBuf> {
    Some(thumbnail_path(file, dark)?.with_extension("frame.png"))
}

pub fn thumbnails_made_path() -> Option<PathBuf> {
    Some(thumbnails_dir()?.join("made.domain"))
}

pub(crate) fn thumbnails_dir() -> Option<PathBuf> {
    Some(xdg::cache_home()?.join("malaysia/wallpaper-thumbnails"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fluid_ink::MOST_INKS;

    #[test]
    fn a_shuffle_pick_is_kept_only_while_the_users_choice_is_the_one_loaded() {
        let table = |picture: &str| {
            let mut table = toml::Table::new();
            table.insert("shuffle".into(), "photos".into());
            table.insert("picture".into(), picture.into());
            table
        };
        let wave = WallpaperChoice::Picture("/home/user/wave.jpg".into());
        let dune = WallpaperChoice::Picture("/home/user/dune.jpg".into());
        let kept = table("/home/user/wave.jpg");
        assert!(keep_shuffle(&kept, "photos", Some(&wave)));
        assert!(!keep_shuffle(&kept, "photos", Some(&dune)));
        let manual = table("/home/user/dune.jpg");
        assert!(!keep_shuffle(&manual, "photos", Some(&wave)));
        let switched = {
            let mut switched = kept.clone();
            switched.remove("shuffle");
            switched
        };
        assert!(!keep_shuffle(&switched, "photos", Some(&wave)));
        let plain = {
            let mut plain = kept.clone();
            plain.remove("picture");
            plain
        };
        assert!(keep_shuffle(
            &plain,
            "photos",
            Some(&WallpaperChoice::FluidInk)
        ));
    }

    #[test]
    fn fluid_ink_shows_over_the_picture_until_another_wallpaper_is_chosen_and_keeps_its_options() {
        let mut table: toml::Table = r#"
            picture = "/home/user/wave.jpg"
            appearance = "dark"
            [fluid-ink]
            palette = "ember"
            swirl = 3.0
        "#
        .parse()
        .unwrap();
        choose(&mut table, &WallpaperChoice::FluidInk);
        let inked: Wallpaper = crate::tolerant(table.clone());
        assert_eq!(inked.choice(), Some(WallpaperChoice::FluidInk));
        assert!(inked.dark(true) && !inked.dark(false));
        choose(&mut table, &WallpaperChoice::Color([1, 2, 3]));
        let plain: Wallpaper = crate::tolerant(table);
        assert_eq!(plain.choice(), Some(WallpaperChoice::Color([1, 2, 3])));
        assert_eq!(
            Wallpaper::default().choice(),
            Some(WallpaperChoice::FluidInk)
        );
        assert!(plain.dark(false));
        assert_eq!(
            plain.fluid_ink,
            FluidInk {
                shown: false,
                palette: InkPalette::Ember,
                swirl: 1.0,
                ..FluidInk::default()
            }
        );
    }

    #[test]
    fn the_animated_wallpapers_are_still_until_they_are_played_or_an_effect_is_over_them() {
        let paused = |table: &toml::Table| crate::tolerant::<Wallpaper>(table.clone()).is_paused();
        for (choice, still) in [
            (WallpaperChoice::FluidInk, true),
            (WallpaperChoice::SolarSystem, true),
            (WallpaperChoice::Picture("/home/user/sea.mp4".into()), false),
        ] {
            let mut table = toml::Table::new();
            choose(&mut table, &choice);
            assert_eq!(paused(&table), still, "{choice:?}");
            table.insert("shader".into(), "snow".into());
            assert!(!paused(&table));
            table.insert("paused".into(), true.into());
            assert!(paused(&table));
        }
        for set in [set_solar_option, set_ink_option] {
            let mut table = toml::Table::new();
            set(&mut table, None, "speed", 2.0.into());
            assert!(paused(&table));
            set(&mut table, None, "now", "drop".into());
            assert!(!paused(&table));
        }
    }

    #[test]
    fn the_default_picture_shows_only_while_nothing_else_is_chosen() {
        let default = PathBuf::from("/usr/share/wallpapers/Collapse.heic");
        let shown = |choice: Option<&WallpaperChoice>| {
            let mut table = toml::Table::new();
            if let Some(choice) = choice {
                choose(&mut table, choice);
            }
            let chosen: Wallpaper = crate::tolerant(table);
            chosen.or_default_picture(Some(default.clone()))
        };
        let unchosen = shown(None);
        assert_eq!(
            unchosen.choice(),
            Some(WallpaperChoice::Picture(default.clone()))
        );
        assert!(unchosen.ink().is_none() && unchosen.dark(true) && !unchosen.dark(false));
        for choice in [
            WallpaperChoice::Picture("/home/user/wave.jpg".into()),
            WallpaperChoice::Color([1, 2, 3]),
            WallpaperChoice::FluidInk,
            WallpaperChoice::SolarSystem,
        ] {
            assert_eq!(shown(Some(&choice)).choice(), Some(choice));
        }
        let without_file = Wallpaper::default().or_default_picture(None);
        assert_eq!(without_file.choice(), Some(WallpaperChoice::FluidInk));
    }

    #[test]
    fn the_solar_system_shows_over_fluid_ink_and_keeps_its_view_when_another_wallpaper_is_chosen() {
        let mut table: toml::Table = "[solar-system]\nplace = \"saturn\"\nzoom = 9.0"
            .parse()
            .unwrap();
        choose(&mut table, &WallpaperChoice::SolarSystem);
        let shown: Wallpaper = crate::tolerant(table.clone());
        assert_eq!(shown.choice(), Some(WallpaperChoice::SolarSystem));
        assert!(shown.ink().is_none() && shown.dark(false));
        choose(&mut table, &WallpaperChoice::FluidInk);
        let inked: Wallpaper = crate::tolerant(table);
        assert_eq!(inked.choice(), Some(WallpaperChoice::FluidInk));
        assert_eq!(inked.solar_system.place, crate::SolarPlace::Saturn);
        assert_eq!(inked.solar_system.zoom, crate::SOLAR_ZOOM[1]);
    }

    #[test]
    fn a_custom_palette_keeps_six_inks_at_most_and_its_background_decides_paper_or_glow() {
        let custom = |background: &str| {
            let table: toml::Table = format!(
                "[fluid-ink]\npalette = \"custom\"\nbackground = {background}\n\
                 inks = [[1, 1, 1], [2, 2, 2], [3, 3, 3], [4, 4, 4], [5, 5, 5], [6, 6, 6], [7, 7, 7]]"
            )
            .parse()
            .unwrap();
            crate::tolerant::<Wallpaper>(table).fluid_ink
        };
        let on_paper = custom("[250, 240, 220]");
        assert_eq!(on_paper.inks.len(), MOST_INKS);
        assert_eq!(on_paper.inks[5], [6, 6, 6]);
        assert!(!on_paper.dark(true));
        assert!(custom("[255, 0, 0]").dark(false));
        let lagoon = FluidInk {
            background: Some([0, 0, 0]),
            ..FluidInk::default()
        };
        assert!(!lagoon.dark(false) && lagoon.dark(true));
    }

    #[test]
    fn a_thumbnail_changes_name_when_its_file_changes_and_dark_has_its_own() {
        let dir = std::env::temp_dir().join(format!("malaysia-thumbnail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tide.png");
        std::fs::write(&file, b"one").unwrap();
        let light = thumbnail_path(&file, false).unwrap();
        assert_ne!(thumbnail_path(&file, true).unwrap(), light);
        let later = std::fs::File::options().write(true).open(&file).unwrap();
        later
            .set_modified(UNIX_EPOCH + std::time::Duration::from_secs(7))
            .unwrap();
        assert_ne!(thumbnail_path(&file, false).unwrap(), light);
        assert_eq!(thumbnail_path(&dir.join("missing.png"), false), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_spot_with_its_own_wallpaper_sees_only_its_own_choice_and_the_others_the_shared() {
        let table: toml::Table = r#"
            picture = "/shared.heic"
            scale = "fit"
            shuffle = "photos"
            photos = ["/a.png"]
            [desktop.2]
            color = [1, 2, 3]
        "#
        .parse()
        .unwrap();
        let own = seen_on(table.clone(), &spot(2, None));
        assert_eq!(own.get("color"), Some(&channels([1, 2, 3])));
        assert!(
            ["picture", "scale", "shuffle"]
                .iter()
                .all(|key| !own.contains_key(*key))
        );
        assert!(own.contains_key("photos"));
        assert_eq!(seen_on(table.clone(), &spot(3, None)), table);
        assert_eq!(seen_on(table.clone(), &spot(None, None)), table);
    }

    fn spot(desktop: impl Into<Option<u32>>, display: Option<&str>) -> WallpaperSpot {
        WallpaperSpot {
            desktop: desktop.into(),
            display: display.map(str::to_owned),
            on_lock: false,
        }
    }

    #[test]
    fn the_wallpaper_of_a_display_wins_over_that_of_a_desktop_and_both_together_over_all() {
        let table: toml::Table = r#"
            color = [0, 0, 0]
            [desktop.2]
            [display."Dell 7"]
            [desktop-display.2."Dell 7"]
            [desktop-display.3."LG"]
        "#
        .parse()
        .unwrap();
        let chosen = |desktop, display| spot(desktop, Some(display)).chosen_in(&table);
        assert_eq!(chosen(2, "Dell 7"), spot(2, Some("Dell 7")));
        assert_eq!(chosen(1, "Dell 7"), spot(None, Some("Dell 7")));
        assert_eq!(chosen(1, "Dell 7 @DP-2"), spot(None, Some("Dell 7")));
        assert_eq!(chosen(2, "LG"), spot(2, None));
        assert_eq!(chosen(3, "LG"), spot(3, Some("LG")));
        assert_eq!(chosen(1, "LG"), spot(None, None));
        assert_eq!(own_spots_in(&table).len(), 4);
    }

    #[test]
    fn a_spot_made_its_own_keeps_what_it_showed_and_a_switch_turned_on_shares_it_again() {
        let mut table: toml::Table = r#"
            photos = ["/a.png"]
            shuffle = "photos"
            [solar-system]
            shown = true
            zoom = 1.0
            displays = { LG = { place = "saturn" } }
        "#
        .parse()
        .unwrap();
        let shared = table.clone();
        let here = spot(2, Some("LG"));
        make_own_in(&mut table, &spot(None, Some("LG")));
        let own = seen_on(table.clone(), &here);
        assert_eq!(own["solar-system"]["place"].as_str(), Some("saturn"));
        assert_eq!(own["solar-system"]["zoom"].as_float(), Some(1.0));
        assert_eq!(own["solar-system"].get("displays"), None);
        assert_eq!(
            seen_on(table.clone(), &spot(2, Some("Dell")))["solar-system"],
            shared["solar-system"]
        );

        make_own_in(&mut table, &here);
        assert_eq!(here.chosen_in(&table), here);
        let mut every_desktop = table.clone();
        forget_while(&mut every_desktop, &here, |spot| spot.desktop.is_some());
        assert_eq!(here.chosen_in(&every_desktop), spot(None, Some("LG")));
        forget_while(&mut table, &here, |spot| spot.display.is_some());
        assert_eq!(here.chosen_in(&table), WallpaperSpot::default());
    }

    #[test]
    fn a_display_follows_the_solar_system_until_its_view_or_its_look_are_its_own() {
        let mut table: toml::Table = r#"
            [solar-system]
            zoom = 1.0
            palette = "ember"
        "#
        .parse()
        .unwrap();
        let dell = Some("Dell 2.7");
        let on = |table: &toml::Table| solar_in(table).on("Dell 2.7");
        set_solar_option(&mut table, dell, "zoom", 2.0.into());
        assert_eq!((solar_in(&table).zoom, on(&table).zoom), (2.0, 2.0));

        make_solar_own(&mut table, "Dell 2.7", &SOLAR_VIEW, true);
        set_solar_option(&mut table, dell, "zoom", 3.0.into());
        set_solar_option(&mut table, dell, "palette", "bone".into());
        set_solar_option(&mut table, dell, "speed", 5.0.into());
        assert_eq!((solar_in(&table).zoom, on(&table).zoom), (2.0, 3.0));
        assert_eq!(solar_in(&table).palette, crate::SolarPalette::Bone);
        assert_eq!(solar_in(&table).speed, 5.0);
        assert!(!solar_in(&table).owns("Dell 2.7", &SOLAR_LOOK));

        make_solar_own(&mut table, "Dell 2.7", &SOLAR_VIEW, false);
        assert!(!solar_in(&table).owns("Dell 2.7", &SOLAR_VIEW));
        assert_eq!(on(&table).zoom, 2.0);
    }

    #[test]
    fn a_display_with_its_own_wallpaper_keeps_the_ink_colors_it_had() {
        let mut table: toml::Table = r#"
            [fluid-ink]
            shown = true
            palette = "dusk"
            same-colors = false
        "#
        .parse()
        .unwrap();
        set_ink_option(&mut table, Some("LG"), "palette", "ember".into());
        set_ink_option(&mut table, Some("LG"), "swirl", 1.0.into());
        assert_eq!(table[FLUID_INK]["swirl"].as_float(), Some(1.0));
        assert_eq!(table[FLUID_INK]["palette"].as_str(), Some("dusk"));
        let here = spot(None, Some("LG"));
        make_own_in(&mut table, &here);
        let own = seen_on(table.clone(), &here);
        assert_eq!(own[FLUID_INK]["palette"].as_str(), Some("ember"));
        assert_eq!(own[FLUID_INK].get("displays"), None);
    }

    #[test]
    fn a_pool_that_goes_is_forgotten_wherever_it_was_shuffled() {
        let mut table: toml::Table = r#"
            shuffle = "colors"
            [display.LG]
            shuffle = "collection:Trips"
            [desktop.2]
            shuffle = "collection:Trips"
        "#
        .parse()
        .unwrap();
        replace_pool(&mut table, "collection:Trips", Some("collection:Travel"));
        assert_eq!(
            table["display"]["LG"]["shuffle"].as_str(),
            Some("collection:Travel")
        );
        replace_pool(&mut table, "collection:Travel", None);
        assert_eq!(table["desktop"]["2"].get("shuffle"), None);
        assert_eq!(table["shuffle"].as_str(), Some("colors"));
    }

    #[test]
    fn a_shuffle_is_due_once_its_interval_has_passed_and_at_once_with_no_pick_kept() {
        let at = |seconds| UNIX_EPOCH + std::time::Duration::from_secs(seconds);
        let daily = Wallpaper {
            shuffled_at: Some(1000),
            ..Wallpaper::default()
        };
        assert!(!daily.shuffle_due(at(1000 + 86399)));
        assert!(daily.shuffle_due(at(1000 + 86400)));
        assert!(Wallpaper::default().shuffle_due(at(1000)));
        let at_login = Wallpaper {
            shuffle_every: ShuffleEvery::Login,
            ..daily
        };
        assert!(at_login.shuffle_due(at(1001)));
    }

    #[test]
    fn a_shuffle_never_repeats_the_previous_wallpaper_unless_it_is_the_only_one() {
        let pool = [
            WallpaperChoice::Color([1, 1, 1]),
            WallpaperChoice::Color([2, 2, 2]),
        ];
        for seed in 0..8 {
            assert_eq!(pick(&pool, Some(&pool[0]), seed), Some(pool[1].clone()));
        }
        assert_eq!(pick(&pool[..1], Some(&pool[0]), 3), Some(pool[0].clone()));
        assert_eq!(pick(&[], None, 3), None);
    }

    #[test]
    fn a_picture_loses_the_centred_margins_the_screen_shape_leaves_out() {
        let fill = WallpaperScale::Fill;
        assert_eq!(
            uv_window(fill, None, (100, 100), (200, 100)),
            [0.0, 0.25, 1.0, 0.5]
        );
        assert_eq!(
            uv_window(fill, None, (100, 100), (100, 200)),
            [0.25, 0.0, 0.5, 1.0]
        );
        assert_eq!(
            uv_window(fill, None, (3840, 2160), (1920, 1080)),
            [0.0, 0.0, 1.0, 1.0]
        );
    }

    #[test]
    fn fit_leaves_bands_beside_a_square_picture_on_a_wide_screen() {
        let window = uv_window(WallpaperScale::Fit, None, (100, 100), (200, 100));
        assert_eq!(window, [-0.5, 0.0, 2.0, 1.0]);
    }

    #[test]
    fn center_shows_one_picture_pixel_per_screen_pixel() {
        let window = uv_window(WallpaperScale::Center, None, (400, 200), (200, 100));
        assert_eq!(window, [0.25, 0.25, 0.5, 0.5]);
    }

    #[test]
    fn stretch_shows_the_whole_picture_whatever_the_screen() {
        let window = uv_window(WallpaperScale::Stretch, None, (100, 100), (300, 100));
        assert_eq!(window, [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn custom_fills_the_screen_with_the_crop_and_without_one_is_fill() {
        let custom = WallpaperScale::Custom;
        let crop = Some([0.5, 0.25, 0.5, 0.25]);
        assert_eq!(
            uv_window(custom, crop, (100, 100), (200, 100)),
            [0.5, 0.25, 0.5, 0.25]
        );
        assert_eq!(
            uv_window(custom, None, (100, 100), (200, 100)),
            [0.0, 0.25, 1.0, 0.5]
        );
    }

    #[test]
    fn a_crop_that_is_not_finite_or_has_no_size_is_neither_read_nor_accepted_by_the_tool() {
        let wallpaper = crate::Domain::named(DOMAIN).unwrap();
        let read = |crop: &str| {
            let table: toml::Table = format!("scale = 'custom'\ncrop = {crop}").parse().unwrap();
            let accepted = wallpaper.check("crop", table.get("crop")).is_ok();
            let read = crate::tolerant::<Wallpaper>(table);
            assert_eq!(read.scale, WallpaperScale::Custom);
            assert_eq!(read.crop.is_some(), accepted, "{crop}");
            read.crop
        };
        assert_eq!(read("[0, 0.25, 1, 0.5]"), Some([0.0, 0.25, 1.0, 0.5]));
        for refused in [
            "[0, 0, nan, 1]",
            "[inf, 0, 1, 1]",
            "[0, 0, 0, 0]",
            "[0, 0, 1, -1]",
        ] {
            assert_eq!(read(refused), None);
        }
    }

    #[test]
    fn a_zoomed_crop_stays_inside_the_picture() {
        let crop = crop_window((100, 100), (200, 100), 2.0, (0.9, 0.5));
        assert_eq!(crop, [0.5, 0.375, 0.5, 0.25]);
        assert_eq!(
            crop_window((100, 100), (200, 100), 1.0, (0.5, 0.5)),
            [0.0, 0.25, 1.0, 0.5]
        );
    }

    #[test]
    fn a_collection_name_is_trimmed_and_numbered_past_the_names_of_the_others() {
        let named = |name: &str| WallpaperCollection {
            name: name.into(),
            ..WallpaperCollection::default()
        };
        let collections = [named("Trips"), named("Trips 2"), named("Cats")];
        assert_eq!(unique_name(&collections, None, " Trips "), "Trips 3");
        assert_eq!(unique_name(&collections, Some(0), "Trips"), "Trips");
        assert_eq!(unique_name(&collections, None, "Dogs"), "Dogs");
        assert_eq!(unique_name(&[], None, "  "), "Collection");
    }
}
