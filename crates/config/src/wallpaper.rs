use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Write};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ctappearance::preferences::{Setting, ValueKind};
use ctappearance::xdg;
use serde::{Deserialize, Deserializer, Serialize};

const DOMAIN: &str = "wallpaper";
const DESKTOPS: &str = "desktop";
const OWN: [&str; 11] = [
    "picture",
    "color",
    "fluid-ink",
    "appearance",
    "scale",
    "crop",
    "paused",
    "shader",
    SNOW,
    BLACK_HOLE,
    SEA,
];
const FLUID_INK: &str = "fluid-ink";
pub const SNOW: &str = "snow";
pub const BLACK_HOLE: &str = "black-hole";
pub const SEA: &str = "sea";
pub const HORIZONS: RangeInclusive<f32> = 0.3..=0.85;
pub const MOST_INKS: usize = 6;
pub const CUSTOM_INK_THUMBNAILS: &str = "fluid-ink-custom-";
pub const FOLDER_POOL: &str = "folder:";
pub const COLLECTION_POOL: &str = "collection:";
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

#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Wallpaper {
    pub picture: Option<PathBuf>,
    pub color: Option<[u8; 3]>,
    pub fluid_ink: FluidInk,
    pub custom_colors: Vec<[u8; 3]>,
    pub appearance: WallpaperAppearance,
    pub scale: WallpaperScale,
    #[serde(deserialize_with = "shown_part")]
    pub crop: Option<[f32; 4]>,
    pub paused: bool,
    pub shader: WallpaperShader,
    pub snow: Snow,
    pub black_hole: BlackHole,
    pub sea: Sea,
    pub photos: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    pub shuffle: Option<String>,
    pub shuffle_every: ShuffleEvery,
    pub shuffled_at: Option<u64>,
    pub collections: Vec<WallpaperCollection>,
}

impl Wallpaper {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "picture",
            ValueKind::Text,
            "Path of the wallpaper (a picture, video or shader: .heic, .png, .jpg, .mp4, .mov, .frag…) on every Desktop without its own.",
        ),
        Setting::new(
            "color",
            ValueKind::List,
            "A plain color wallpaper as [red, green, blue] from 0 to 255, shown instead of picture when both are set.",
        ),
        Setting::new(
            "fluid-ink.shown",
            ValueKind::Switch,
            "The Fluid Ink wallpaper, ink that flows in water, shows instead of picture and color.",
        ),
        Setting::new(
            "fluid-ink.palette",
            ValueKind::Choice(&["lagoon", "ember", "orchard", "dusk", "custom"]),
            "The inks of Fluid Ink: a palette of three, or custom for inks and background.",
        ),
        Setting::new(
            "fluid-ink.inks",
            ValueKind::List,
            "The inks of the custom palette, one to six, each as [red, green, blue].",
        ),
        Setting::new(
            "fluid-ink.background",
            ValueKind::List,
            "The background of the custom palette as [red, green, blue]: ink on paper over a light one, glowing ink over a dark one.",
        ),
        Setting::new(
            "fluid-ink.swirl",
            ValueKind::Number(0.0, 1.0),
            "How much Fluid Ink spins its small whirls up, from 0 (calm) to 1.",
        ),
        Setting::new(
            "custom-colors",
            ValueKind::List,
            "Plain colors added in Settings, each [red, green, blue] from 0 to 255.",
        ),
        Setting::new(
            "appearance",
            ValueKind::Choice(&["automatic", "light", "dark"]),
            "Which variant of a light and dark wallpaper shows.",
        ),
        Setting::new(
            "scale",
            ValueKind::Choice(&["fill", "fit", "stretch", "center", "custom"]),
            "How the picture fits the screen; custom shows crop.",
        ),
        Setting::new(
            "crop",
            ValueKind::List,
            "With scale custom, the part of the picture shown, as [x, y, width, height] from 0 to 1.",
        ),
        Setting::new(
            "paused",
            ValueKind::Switch,
            "A video or animated wallpaper is paused, and so is the shader over it.",
        ),
        Setting::new(
            "shader",
            ValueKind::Text,
            "The effect drawn over the wallpaper, whichever it is: none, snow, black-hole, sea or the path of a .frag file of ~/.local/share/malaysia/shaders.",
        ),
        Setting::new(
            "snow.weather",
            ValueKind::Choice(&["changing", "flurries", "snowfall", "storm"]),
            "How it snows: changing goes at random from clear spells to storms; the others stay.",
        ),
        Setting::new(
            "snow.amount",
            ValueKind::Number(0.0, 1.0),
            "How many flakes fall, from 0 (none) to 1.",
        ),
        Setting::new(
            "snow.wind",
            ValueKind::Number(0.0, 1.0),
            "How strongly the wind and its gusts carry the snow, from 0 (still air) to 1.",
        ),
        Setting::new(
            "snow.settles",
            ValueKind::Switch,
            "Snow piles up on the windows and the Dock, not only at the bottom of the screen.",
        ),
        Setting::new(
            "snow.with-windows",
            ValueKind::Switch,
            "The snow on a window or the Dock is drawn with it, in front of the widgets, the desktop's icons and the windows behind; off, it is part of the wallpaper.",
        ),
        Setting::new(
            "snow.follows-pointer",
            ValueKind::Switch,
            "The pointer pushes the flakes away and sweeps the snow it touches.",
        ),
        Setting::new(
            "black-hole.behind",
            ValueKind::Choice(&["wallpaper", "stars", "vortex", "black"]),
            "What shows behind the black hole; all but wallpaper hide the chosen one.",
        ),
        Setting::new(
            "black-hole.light",
            ValueKind::List,
            "The color of the light of the disc and the ring as [red, green, blue] from 0 to 255.",
        ),
        Setting::new(
            "black-hole.size",
            ValueKind::Number(0.0, 1.0),
            "How large the black hole is on the screen.",
        ),
        Setting::new(
            "black-hole.bend",
            ValueKind::Number(0.0, 1.0),
            "How much the wallpaper or the stars behind bend around it, from 0 (not at all) to 1 (as gravity does).",
        ),
        Setting::new(
            "black-hole.tilt",
            ValueKind::Number(0.0, 1.0),
            "From where the disc is seen: 0 from below, 0.5 edge-on, 1 from above.",
        ),
        Setting::new(
            "black-hole.disc",
            ValueKind::Number(0.0, 1.0),
            "How far out the disc reaches.",
        ),
        Setting::new(
            "black-hole.brightness",
            ValueKind::Number(0.0, 1.0),
            "How bright its light is.",
        ),
        Setting::new(
            "black-hole.beamed",
            ValueKind::Switch,
            "The side of the disc that turns towards you shines more, as in reality.",
        ),
        Setting::new(
            "black-hole.place",
            ValueKind::List,
            "Where its middle is as [across, down], each from 0 to 1 of the screen.",
        ),
        Setting::new(
            "sea.water",
            ValueKind::List,
            "The color of the water as [red, green, blue] from 0 to 255.",
        ),
        Setting::new(
            "sea.clarity",
            ValueKind::Number(0.0, 1.0),
            "How clear and smooth the water is: more shows the sand deeper and mirrors the wallpaper sharper.",
        ),
        Setting::new(
            "sea.horizon",
            ValueKind::Number(0.3, 0.85),
            "How far down the screen the water begins; what is above it is the sky.",
        ),
        Setting::new(
            "sea.sky",
            ValueKind::Choice(&["wallpaper", "natural", "stars", "black", "vortex"]),
            "What is over the sea: the chosen wallpaper, a sky with the sun, the moon and weather, stars, black, or with the black hole a vortex; all but wallpaper hide the chosen one.",
        ),
        Setting::new(
            "sea.hour-fixed",
            ValueKind::Switch,
            "The natural sky stays at hour; off, it follows the clock.",
        ),
        Setting::new(
            "sea.hour",
            ValueKind::Number(0.0, 24.0),
            "The hour of the natural sky while hour-fixed is on; the sun rises at 6 and sets at 18.",
        ),
        Setting::new(
            "sea.weather",
            ValueKind::Choice(&["clear", "clouds", "rain", "storm"]),
            "The weather of the natural sky, whose wind roughens the water.",
        ),
        Setting::new(
            "sea.waves",
            ValueKind::Choice(&["calm", "giant", "tsunami"]),
            "How the sea moves: calm, giant waves from afar, or a tsunami that passes every minute.",
        ),
        Setting::new(
            "sea.height",
            ValueKind::Number(0.0, 1.0),
            "How high the giant waves and the tsunami are, from 8 to 48 metres.",
        ),
        Setting::new(
            "sea.black-hole",
            ValueKind::Switch,
            "The black hole is in the sky of the sea, with every option of black-hole but behind and place.",
        ),
        Setting::new(
            "sea.hole-stands",
            ValueKind::Choice(&["placed", "sun", "moon"]),
            "Where the black hole of the sea is: at hole-place or, in the natural sky, in the place of the sun or the moon.",
        ),
        Setting::new(
            "sea.hole-place",
            ValueKind::List,
            "Where the middle of the black hole of the sea is as [across, down], each from 0 to 1 of the screen.",
        ),
        Setting::new(
            "sea.gravity",
            ValueKind::Switch,
            "The gravity of the black hole of the sea raises its waves, higher the larger it looks.",
        ),
        Setting::new(
            "photos",
            ValueKind::List,
            "Pictures added in Settings › Wallpaper, as paths.",
        ),
        Setting::new(
            "folders",
            ValueKind::List,
            "Folders whose pictures Settings › Wallpaper offers, as paths.",
        ),
        Setting::new(
            "shuffle",
            ValueKind::Text,
            "Shuffles the wallpaper among a pool: colors, photos, folder:<path> or collection:<name>; unset keeps one wallpaper.",
        ),
        Setting::new(
            "shuffle-every",
            ValueKind::Choice(&["login", "hourly", "daily"]),
            "How often a shuffled wallpaper changes.",
        ),
        Setting::new(
            "shuffled-at",
            ValueKind::Integer(0, i64::MAX),
            "Unix time of the last shuffle; the wallpaper keeps it.",
        )
        .read_only(),
        Setting::new(
            "collections",
            ValueKind::List,
            "Named collections for shuffle, each {name, folders, images}.",
        ),
    ];
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct FluidInk {
    pub shown: bool,
    pub palette: InkPalette,
    #[serde(deserialize_with = "part")]
    pub swirl: f32,
    #[serde(deserialize_with = "inks")]
    pub inks: Vec<[u8; 3]>,
    pub background: Option<[u8; 3]>,
}

impl Default for FluidInk {
    fn default() -> FluidInk {
        FluidInk {
            shown: false,
            palette: InkPalette::default(),
            swirl: 0.5,
            inks: Vec::new(),
            background: None,
        }
    }
}

impl FluidInk {
    pub fn dark(&self, scheme_dark: bool) -> bool {
        match (self.palette, self.background) {
            (InkPalette::Custom, Some([red, green, blue])) => {
                2126 * u32::from(red) + 7152 * u32::from(green) + 722 * u32::from(blue) < 5000 * 255
            }
            _ => scheme_dark,
        }
    }
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, PartialEq)]
#[serde(from = "String", into = "String")]
pub enum WallpaperShader {
    #[default]
    None,
    Snow,
    BlackHole,
    Sea,
    File(PathBuf),
}

impl From<String> for WallpaperShader {
    fn from(name: String) -> WallpaperShader {
        match name.as_str() {
            "none" => WallpaperShader::None,
            SNOW => WallpaperShader::Snow,
            BLACK_HOLE => WallpaperShader::BlackHole,
            SEA => WallpaperShader::Sea,
            _ => WallpaperShader::File(name.into()),
        }
    }
}

impl From<WallpaperShader> for String {
    fn from(shader: WallpaperShader) -> String {
        match shader {
            WallpaperShader::None => "none".into(),
            WallpaperShader::Snow => SNOW.into(),
            WallpaperShader::BlackHole => BLACK_HOLE.into(),
            WallpaperShader::Sea => SEA.into(),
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

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Snow {
    pub weather: SnowWeather,
    #[serde(deserialize_with = "part")]
    pub amount: f32,
    #[serde(deserialize_with = "part")]
    pub wind: f32,
    pub settles: bool,
    pub with_windows: bool,
    pub follows_pointer: bool,
}

impl Default for Snow {
    fn default() -> Snow {
        Snow {
            weather: SnowWeather::default(),
            amount: 0.5,
            wind: 0.5,
            settles: true,
            with_windows: true,
            follows_pointer: true,
        }
    }
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Behind {
    #[default]
    Wallpaper,
    Stars,
    Vortex,
    Black,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct BlackHole {
    pub behind: Behind,
    pub light: [u8; 3],
    #[serde(deserialize_with = "part")]
    pub size: f32,
    #[serde(deserialize_with = "part")]
    pub bend: f32,
    #[serde(deserialize_with = "part")]
    pub tilt: f32,
    #[serde(deserialize_with = "part")]
    pub disc: f32,
    #[serde(deserialize_with = "part")]
    pub brightness: f32,
    pub beamed: bool,
    #[serde(deserialize_with = "place")]
    pub place: [f32; 2],
}

impl Default for BlackHole {
    fn default() -> BlackHole {
        BlackHole {
            behind: Behind::default(),
            light: [255, 204, 153],
            size: 0.5,
            bend: 0.6,
            tilt: 0.525,
            disc: 0.64,
            brightness: 0.5,
            beamed: false,
            place: [0.5, 0.47],
        }
    }
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum SeaSky {
    #[default]
    Wallpaper,
    Natural,
    Stars,
    Black,
    Vortex,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum SeaWeather {
    #[default]
    Clear,
    Clouds,
    Rain,
    Storm,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum SeaWaves {
    #[default]
    Calm,
    Giant,
    Tsunami,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum HoleStands {
    #[default]
    Placed,
    Sun,
    Moon,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Sea {
    pub water: [u8; 3],
    #[serde(deserialize_with = "part")]
    pub clarity: f32,
    #[serde(deserialize_with = "horizon")]
    pub horizon: f32,
    pub sky: SeaSky,
    pub hour_fixed: bool,
    #[serde(deserialize_with = "hour")]
    pub hour: f32,
    pub weather: SeaWeather,
    pub waves: SeaWaves,
    #[serde(deserialize_with = "part")]
    pub height: f32,
    pub black_hole: bool,
    pub hole_stands: HoleStands,
    #[serde(deserialize_with = "place")]
    pub hole_place: [f32; 2],
    pub gravity: bool,
}

impl Default for Sea {
    fn default() -> Sea {
        Sea {
            water: [79, 211, 214],
            clarity: 0.6,
            horizon: 0.6,
            sky: SeaSky::default(),
            hour_fixed: false,
            hour: 17.5,
            weather: SeaWeather::default(),
            waves: SeaWaves::default(),
            height: 0.5,
            black_hole: false,
            hole_stands: HoleStands::default(),
            hole_place: [0.5, 0.3],
            gravity: false,
        }
    }
}

impl Sea {
    pub fn hole_moves(&self) -> bool {
        self.black_hole && (self.sky != SeaSky::Natural || self.hole_stands == HoleStands::Placed)
    }
}

fn hour<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, 0.0..=24.0)
}

fn horizon<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, HORIZONS)
}

fn place<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[f32; 2], D::Error> {
    let place = <[f32; 2]>::deserialize(deserializer)?;
    match place.iter().any(|side| side.is_nan()) {
        true => Err(serde::de::Error::custom("not a place")),
        false => Ok(place.map(|side| side.clamp(0.0, 1.0))),
    }
}

fn part<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, 0.0..=1.0)
}

fn inks<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<[u8; 3]>, D::Error> {
    let mut inks = Vec::<[u8; 3]>::deserialize(deserializer)?;
    inks.truncate(MOST_INKS);
    Ok(inks)
}

fn shown_part<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<[f32; 4]>, D::Error> {
    let crop = <[f32; 4]>::deserialize(deserializer)?;
    let [_, _, width, height] = crop;
    match crop.iter().all(|side| side.is_finite()) && width > 0.0 && height > 0.0 {
        true => Ok(Some(crop)),
        false => Err(serde::de::Error::custom("shows no part of the picture")),
    }
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum InkPalette {
    #[default]
    Lagoon,
    Ember,
    Orchard,
    Dusk,
    Custom,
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

    pub fn load_on(desktop: Option<u32>) -> Wallpaper {
        crate::tolerant(seen_on(crate::table(DOMAIN), desktop))
    }

    pub fn own_desktops() -> Vec<u32> {
        crate::table(DOMAIN)
            .get(DESKTOPS)
            .and_then(toml::Value::as_table)
            .map(|desktops| desktops.keys().filter_map(|key| key.parse().ok()).collect())
            .unwrap_or_default()
    }

    pub fn make_own(desktop: u32) -> io::Result<()> {
        crate::edit(DOMAIN, |table| {
            let own: toml::Table = OWN
                .iter()
                .filter_map(|key| Some((key.to_string(), table.get(*key)?.clone())))
                .collect();
            crate::set(table, &[DESKTOPS, &desktop.to_string()], own.into());
        })
    }

    pub fn show_on_all_desktops(desktop: u32) -> io::Result<()> {
        crate::edit(DOMAIN, |table| {
            let desktops = table.get_mut(DESKTOPS).and_then(toml::Value::as_table_mut);
            if let Some(desktops) = desktops {
                desktops.remove(&desktop.to_string());
            }
        })
    }

    pub fn store_picture(desktop: Option<u32>, picture: &Path) -> io::Result<()> {
        edit_on(desktop, |table| {
            table.remove("shuffle");
            uncover(table);
            choose(table, &WallpaperChoice::Picture(picture.to_owned()));
        })
    }

    pub fn store_color(desktop: Option<u32>, color: [u8; 3], custom: bool) -> io::Result<()> {
        if custom {
            let mut colors = Wallpaper::load().custom_colors;
            colors.retain(|kept| *kept != color);
            colors.insert(0, color);
            store_custom_colors(&colors)?;
        }
        edit_on(desktop, |table| {
            table.remove("shuffle");
            uncover(table);
            choose(table, &WallpaperChoice::Color(color));
        })
    }

    pub fn store_fluid_ink(desktop: Option<u32>) -> io::Result<()> {
        edit_on(desktop, |table| {
            table.remove("shuffle");
            uncover(table);
            choose(table, &WallpaperChoice::FluidInk);
        })
    }

    pub fn store_ink_palette(desktop: Option<u32>, palette: &str) -> io::Result<()> {
        edit_on(desktop, |table| {
            crate::set(table, &[FLUID_INK, "palette"], palette.into());
        })
    }

    pub fn store_custom_inks(
        desktop: Option<u32>,
        inks: &[[u8; 3]],
        background: [u8; 3],
    ) -> io::Result<()> {
        let inks: Vec<toml::Value> = inks.iter().copied().map(channels).collect();
        edit_on(desktop, |table| {
            crate::set(table, &[FLUID_INK, "palette"], "custom".into());
            crate::set(table, &[FLUID_INK, "inks"], inks.into());
            crate::set(table, &[FLUID_INK, "background"], channels(background));
        })
    }

    pub fn store_ink_swirl(desktop: Option<u32>, swirl: f32) -> io::Result<()> {
        edit_on(desktop, |table| {
            crate::set(table, &[FLUID_INK, "swirl"], f64::from(swirl).into());
        })
    }

    pub fn store_shader(desktop: Option<u32>, shader: &WallpaperShader) -> io::Result<()> {
        edit_on(desktop, |table| {
            table.insert("shader".into(), String::from(shader.clone()).into());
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
        desktop: Option<u32>,
        shader: &str,
        key: &str,
        value: impl Into<toml::Value>,
    ) -> io::Result<()> {
        edit_on(desktop, |table| {
            crate::set(table, &[shader, key], value.into());
        })
    }

    pub fn remove_custom_color(color: [u8; 3]) -> io::Result<()> {
        let mut colors = Wallpaper::load().custom_colors;
        colors.retain(|kept| *kept != color);
        store_custom_colors(&colors)
    }

    pub fn store_shuffle(pool: &str) -> io::Result<()> {
        crate::edit(DOMAIN, |table| {
            uncover(table);
            table.insert("shuffle".into(), pool.into());
            table.remove("shuffled-at");
        })
    }

    pub fn store_shuffle_every(every: &str) -> io::Result<()> {
        crate::store(DOMAIN, "shuffle-every", every)
    }

    pub fn store_shuffled(
        pool: &str,
        previous: Option<&WallpaperChoice>,
        choice: &WallpaperChoice,
    ) -> io::Result<()> {
        crate::edit(DOMAIN, |table| {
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

    pub fn covered(&self) -> bool {
        match self.shader {
            WallpaperShader::BlackHole => self.black_hole.behind != Behind::Wallpaper,
            WallpaperShader::Sea => self.sea.sky != SeaSky::Wallpaper,
            _ => false,
        }
    }

    pub fn ink(&self) -> Option<&FluidInk> {
        let unchosen = self.picture.is_none() && self.color.is_none();
        (self.fluid_ink.shown || unchosen).then_some(&self.fluid_ink)
    }

    pub fn choice(&self) -> Option<WallpaperChoice> {
        let picture = self.picture.clone().map(WallpaperChoice::Picture);
        let ink = self.ink().map(|_| WallpaperChoice::FluidInk);
        ink.or(self.color.map(WallpaperChoice::Color)).or(picture)
    }

    pub fn store_appearance(desktop: Option<u32>, appearance: &str) -> io::Result<()> {
        edit_on(desktop, |table| {
            table.insert("appearance".into(), appearance.into());
        })
    }

    pub fn store_scale(desktop: Option<u32>, scale: &str) -> io::Result<()> {
        edit_on(desktop, |table| {
            table.insert("scale".into(), scale.into());
        })
    }

    pub fn store_paused(desktop: Option<u32>, paused: bool) -> io::Result<()> {
        edit_on(desktop, |table| {
            table.insert("paused".into(), paused.into());
        })
    }

    pub fn store_crop(desktop: Option<u32>, crop: [f32; 4]) -> io::Result<()> {
        edit_on(desktop, |table| {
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
            if renamed.is_some()
                && table.get("shuffle").and_then(toml::Value::as_str) == renamed.as_deref()
            {
                table.insert("shuffle".into(), new_pool.into());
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
            if table.get("shuffle").and_then(toml::Value::as_str) == Some(&pool) {
                table.remove("shuffle");
            }
        })
    }

    pub fn remove_folder(folder: &Path) -> io::Result<()> {
        let mut stored = Wallpaper::load().folders;
        stored.retain(|kept| kept != folder);
        store_paths("folders", stored)?;
        let pool = format!("{FOLDER_POOL}{}", folder.display());
        crate::edit(DOMAIN, |table| {
            if table.get("shuffle").and_then(toml::Value::as_str) == Some(&pool) {
                table.remove("shuffle");
            }
        })
    }

    pub fn dark(&self, scheme_dark: bool) -> bool {
        match self.appearance {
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

fn seen_on(mut table: toml::Table, desktop: Option<u32>) -> toml::Table {
    if let Some(own) = desktop
        .and_then(|desktop| own_table(&table, desktop))
        .cloned()
    {
        for key in OWN.iter().chain(&["shuffle"]) {
            table.remove(*key);
        }
        table.extend(own);
    }
    table
}

fn own_table(table: &toml::Table, desktop: u32) -> Option<&toml::Table> {
    table.get(DESKTOPS)?.get(desktop.to_string())?.as_table()
}

fn edit_on(desktop: Option<u32>, change: impl FnOnce(&mut toml::Table)) -> io::Result<()> {
    crate::edit(DOMAIN, |table| {
        let own = desktop.filter(|&desktop| own_table(table, desktop).is_some());
        match own {
            Some(desktop) => {
                if let Some(own) = table
                    .get_mut(DESKTOPS)
                    .and_then(|desktops| desktops.get_mut(desktop.to_string()))
                    .and_then(toml::Value::as_table_mut)
                {
                    change(own);
                }
            }
            None => change(table),
        }
    })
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
    table.get("shuffle").and_then(toml::Value::as_str) == Some(pool)
        && table_choice(table).as_ref() == previous
}

fn uncover(table: &mut toml::Table) {
    let covering = match table.get("shader").and_then(toml::Value::as_str) {
        Some(BLACK_HOLE) => [BLACK_HOLE, "behind"],
        Some(SEA) => [SEA, "sky"],
        _ => return,
    };
    crate::set(table, &covering, "wallpaper".into());
}

fn choose(table: &mut toml::Table, choice: &WallpaperChoice) {
    if let Some(ink) = table.get_mut(FLUID_INK).and_then(toml::Value::as_table_mut) {
        ink.remove("shown");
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

pub fn shaders_folder() -> Option<PathBuf> {
    Some(xdg::data_home()?.join("malaysia/shaders"))
}

pub fn shaders() -> Vec<PathBuf> {
    let mut shaders = shaders_folder().map_or_else(Vec::new, |folder| wallpapers_in(&folder));
    shaders.retain(|file| is_shader(file));
    shaders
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

pub fn fluid_ink_thumbnail(ink: &FluidInk, dark: bool) -> Option<PathBuf> {
    let look = if dark { "-dark" } else { "" };
    let colors = |colors: &[[u8; 3]]| -> String {
        colors
            .as_flattened()
            .iter()
            .map(|part| format!("{part:02x}"))
            .collect()
    };
    let name = match ink.palette {
        InkPalette::Custom => format!(
            "{CUSTOM_INK_THUMBNAILS}{}-{}",
            colors(ink.background.as_slice()),
            colors(&ink.inks)
        ),
        palette => format!("fluid-ink-{}", palette as u8),
    };
    Some(thumbnails_dir()?.join(format!("{name}{look}.png")))
}

fn thumbnails_dir() -> Option<PathBuf> {
    Some(xdg::cache_home()?.join("malaysia/wallpaper-thumbnails"))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_desktop_with_its_own_wallpaper_sees_only_its_own_choice_and_the_others_the_shared() {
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
        let own = seen_on(table.clone(), Some(2));
        assert_eq!(own.get("color"), Some(&channels([1, 2, 3])));
        assert!(
            ["picture", "scale", "shuffle"]
                .iter()
                .all(|key| !own.contains_key(*key))
        );
        assert!(own.contains_key("photos"));
        assert_eq!(seen_on(table.clone(), Some(3)), table);
        assert_eq!(seen_on(table.clone(), None), table);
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
    fn a_black_hole_stays_on_the_screen_and_one_nowhere_keeps_the_default_place() {
        let place = |place: &str| {
            let table = format!("shader = 'black-hole'\nblack-hole.place = {place}");
            let read = crate::tolerant::<Wallpaper>(table.parse().unwrap());
            assert_eq!(read.shader, WallpaperShader::BlackHole);
            read.black_hole.place
        };
        assert_eq!(place("[0.25, 1]"), [0.25, 1.0]);
        assert_eq!(place("[-2, 7.5]"), [0.0, 1.0]);
        assert_eq!(place("[nan, 0.5]"), BlackHole::default().place);
    }

    #[test]
    fn the_sea_always_leaves_some_sky_and_some_water() {
        let horizon = |horizon: &str| {
            let table = format!("shader = 'sea'\nsea.horizon = {horizon}");
            let read = crate::tolerant::<Wallpaper>(table.parse().unwrap());
            assert_eq!(read.shader, WallpaperShader::Sea);
            read.sea.horizon
        };
        assert_eq!(horizon("0.5"), 0.5);
        assert_eq!(horizon("0"), *HORIZONS.start());
        assert_eq!(horizon("1"), *HORIZONS.end());
        assert_eq!(horizon("nan"), Sea::default().horizon);
    }

    #[test]
    fn choosing_a_wallpaper_uncovers_the_one_the_shader_hides_and_leaves_the_other_shader_alone() {
        let mut table: toml::Table =
            "shader = 'sea'\nsea.sky = 'natural'\nsea.hour = 30\nblack-hole.behind = 'stars'"
                .parse()
                .unwrap();
        let covered = crate::tolerant::<Wallpaper>(table.clone());
        assert!(covered.covered());
        assert_eq!(covered.sea.hour, 24.0);
        uncover(&mut table);
        let seen = crate::tolerant::<Wallpaper>(table);
        assert!(!seen.covered());
        assert_eq!(seen.black_hole.behind, Behind::Stars);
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
