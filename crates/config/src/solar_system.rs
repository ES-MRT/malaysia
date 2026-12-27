use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize};

pub const SOLAR_SYSTEM: &str = "solar-system";

pub const SOLAR_SPEEDS: [f32; 8] = [0.0, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0];
pub const SOLAR_ZOOM: [f32; 2] = [-2.0, 3.0];
pub const SOLAR_VIEW: [&str; 5] = ["place", "camera", "turn", "tilt", "zoom"];
pub const SOLAR_LOOK: [&str; 5] = ["palette", "orbits", "orbit-colors", "names", "craft"];
const FARTHEST_TURN: f32 = 3.2;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SolarPlace {
    #[default]
    WholeSystem,
    Sun,
    Mercury,
    Venus,
    Earth,
    Mars,
    Jupiter,
    Saturn,
    Uranus,
    Neptune,
    Moon,
    FromTheMoon,
    AsteroidBelt,
}

impl SolarPlace {
    pub const ALL: [SolarPlace; 13] = [
        SolarPlace::WholeSystem,
        SolarPlace::Sun,
        SolarPlace::Mercury,
        SolarPlace::Venus,
        SolarPlace::Earth,
        SolarPlace::Mars,
        SolarPlace::Jupiter,
        SolarPlace::Saturn,
        SolarPlace::Uranus,
        SolarPlace::Neptune,
        SolarPlace::Moon,
        SolarPlace::FromTheMoon,
        SolarPlace::AsteroidBelt,
    ];
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SolarPalette {
    #[default]
    Space,
    Bone,
    Ember,
    Harbor,
    Phosphor,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SolarCamera {
    Still,
    #[default]
    Drift,
    Orbit,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SolarOrbits {
    #[default]
    Multicolor,
    White,
    Custom,
    Hidden,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SolarNames {
    Always,
    #[default]
    Hover,
    Hidden,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SolarScenes {
    #[default]
    Everywhere,
    FromEachPlace,
    MainDisplay,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SolarEvent {
    Comet,
    Wormhole,
    Eye,
    CosmicHorror,
    StarOfBethlehem,
    Magi,
    LadyOfTheSun,
    Nova,
    Lightning,
    Flare,
    ManholeCover,
    Mug,
    Probe,
    KryptonianShip,
    SaiyanPod,
    Incursion,
    Constellation,
    MadeInHeaven,
}

impl SolarEvent {
    pub const ALL: [SolarEvent; 18] = [
        SolarEvent::Comet,
        SolarEvent::Wormhole,
        SolarEvent::Eye,
        SolarEvent::CosmicHorror,
        SolarEvent::StarOfBethlehem,
        SolarEvent::Magi,
        SolarEvent::LadyOfTheSun,
        SolarEvent::Nova,
        SolarEvent::Lightning,
        SolarEvent::Flare,
        SolarEvent::ManholeCover,
        SolarEvent::Mug,
        SolarEvent::Probe,
        SolarEvent::KryptonianShip,
        SolarEvent::SaiyanPod,
        SolarEvent::Incursion,
        SolarEvent::Constellation,
        SolarEvent::MadeInHeaven,
    ];
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct SolarSystem {
    pub shown: bool,
    pub place: SolarPlace,
    pub displays: BTreeMap<String, toml::Table>,
    pub palette: SolarPalette,
    pub camera: SolarCamera,
    #[serde(deserialize_with = "turn")]
    pub turn: f32,
    #[serde(deserialize_with = "tilt")]
    pub tilt: f32,
    #[serde(deserialize_with = "zoom")]
    pub zoom: f32,
    pub orbits: SolarOrbits,
    pub orbit_colors: Vec<[u8; 3]>,
    pub names: SolarNames,
    pub craft: bool,
    #[serde(deserialize_with = "speed")]
    pub speed: f32,
    pub events: bool,
    pub notices: bool,
    pub scenes: SolarScenes,
    pub now: Option<SolarEvent>,
}

impl Default for SolarSystem {
    fn default() -> SolarSystem {
        SolarSystem {
            shown: false,
            place: SolarPlace::default(),
            displays: BTreeMap::new(),
            palette: SolarPalette::default(),
            camera: SolarCamera::default(),
            turn: 0.0,
            tilt: 0.0,
            zoom: 0.0,
            orbits: SolarOrbits::default(),
            orbit_colors: Vec::new(),
            names: SolarNames::default(),
            craft: true,
            speed: 1.0,
            events: true,
            notices: true,
            scenes: SolarScenes::default(),
            now: None,
        }
    }
}

impl SolarSystem {
    pub fn dark(&self, scheme_dark: bool) -> bool {
        self.palette == SolarPalette::Space || scheme_dark
    }

    pub fn owns(&self, display: &str, options: &[&str]) -> bool {
        let own = self.displays.get(display);
        own.is_some_and(|own| options.iter().any(|option| own.contains_key(*option)))
    }

    pub fn on(&self, display: &str) -> SolarSystem {
        let shared = toml::Table::try_from(self).ok();
        let Some((own, mut shown)) = self.displays.get(display).zip(shared) else {
            return self.clone();
        };
        let own = own.iter().filter(|(key, _)| {
            let key = key.as_str();
            SOLAR_VIEW.contains(&key) || SOLAR_LOOK.contains(&key)
        });
        shown.extend(own.map(|(key, value)| (key.clone(), value.clone())));
        crate::tolerant(shown)
    }

    pub fn orbit_color(&self, world: usize) -> Option<[u8; 3]> {
        self.orbit_colors.get(world.checked_sub(1)?).copied()
    }
}

fn turn<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, -FARTHEST_TURN..=FARTHEST_TURN)
}

fn tilt<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, -1.0..=1.0)
}

fn zoom<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, SOLAR_ZOOM[0]..=SOLAR_ZOOM[1])
}

fn speed<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, 0.0..=SOLAR_SPEEDS[SOLAR_SPEEDS.len() - 1])
}

pub fn solar_system_thumbnail(options: &SolarSystem, dark: bool) -> Option<PathBuf> {
    let mut hasher = DefaultHasher::new();
    (
        options.place as u8,
        options.palette as u8,
        options.orbits as u8,
        &options.orbit_colors,
        [options.turn, options.tilt, options.zoom].map(f32::to_bits),
        options.craft,
        dark,
    )
        .hash(&mut hasher);
    let name = format!("{SOLAR_SYSTEM}-{:016x}.png", hasher.finish());
    Some(crate::wallpaper::thumbnails_dir()?.join(name))
}
