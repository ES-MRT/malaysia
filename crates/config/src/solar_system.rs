use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize};

pub const SOLAR_SYSTEM: &str = "solar-system";

pub const SOLAR_SPEEDS: [f32; 8] = [0.0, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0];
pub const SOLAR_ZOOM: [f32; 2] = [-2.0, 3.0];
pub const SOLAR_VIEW: [&str; 6] = ["place", "camera", "turn", "tilt", "zoom", "flown"];
pub const SOLAR_LOOK: [&str; 8] = [
    "palette",
    "sky",
    "dots",
    "orbits",
    "orbit-color",
    "orbit-colors",
    "names",
    "craft",
];
const FARTHEST_TURN: f32 = 3.2;
pub const SOLAR_FARTHEST_TILT: f32 = 1.5;
const FARTHEST_FLOWN: f32 = 10_000.0;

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
    Custom,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SolarCamera {
    Still,
    #[default]
    Drift,
    Orbit,
    Free,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SolarOrbits {
    Multicolor,
    White,
    Single,
    Custom,
    #[default]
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

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SolarOften {
    Few,
    #[default]
    Normal,
    Many,
}

impl SolarOften {
    fn wait(self) -> f64 {
        match self {
            SolarOften::Few => 2.0,
            SolarOften::Normal => 1.0,
            SolarOften::Many => 0.5,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SolarLasting {
    Half,
    #[default]
    Normal,
    Double,
    Quadruple,
}

impl SolarLasting {
    fn times(self) -> f64 {
        match self {
            SolarLasting::Half => 0.5,
            SolarLasting::Normal => 1.0,
            SolarLasting::Double => 2.0,
            SolarLasting::Quadruple => 4.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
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
    SolarEclipse,
    LunarEclipse,
}

impl SolarEvent {
    pub const ALL: [SolarEvent; 20] = [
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
        SolarEvent::SolarEclipse,
        SolarEvent::LunarEclipse,
    ];

    pub fn is_natural(self) -> bool {
        matches!(
            self,
            SolarEvent::Comet
                | SolarEvent::Nova
                | SolarEvent::Lightning
                | SolarEvent::Flare
                | SolarEvent::Probe
                | SolarEvent::Constellation
                | SolarEvent::SolarEclipse
                | SolarEvent::LunarEclipse
        )
    }

    fn mean_minutes(self) -> f64 {
        match self {
            SolarEvent::Eye => 20.0,
            SolarEvent::Lightning => 25.0,
            SolarEvent::Flare => 30.0,
            SolarEvent::Comet => 40.0,
            SolarEvent::Constellation => 50.0,
            SolarEvent::Probe | SolarEvent::Nova => 60.0,
            SolarEvent::CosmicHorror => 75.0,
            SolarEvent::StarOfBethlehem => 80.0,
            SolarEvent::LadyOfTheSun => 100.0,
            SolarEvent::Magi => 120.0,
            SolarEvent::Wormhole => 160.0,
            SolarEvent::SolarEclipse | SolarEvent::LunarEclipse => 180.0,
            SolarEvent::ManholeCover => 240.0,
            SolarEvent::KryptonianShip | SolarEvent::SaiyanPod => 280.0,
            SolarEvent::Mug => 360.0,
            SolarEvent::Incursion => 720.0,
            SolarEvent::MadeInHeaven => 1440.0,
        }
    }

    pub fn seconds(self) -> f64 {
        match self {
            SolarEvent::Lightning => 14.0,
            SolarEvent::Nova => 18.0,
            SolarEvent::Flare => 22.0,
            SolarEvent::Constellation => 24.0,
            SolarEvent::Eye => 25.0,
            SolarEvent::Comet => 26.0,
            SolarEvent::ManholeCover | SolarEvent::Mug | SolarEvent::Probe => 28.0,
            SolarEvent::Wormhole => 30.0,
            SolarEvent::KryptonianShip | SolarEvent::SaiyanPod => 31.0,
            SolarEvent::SolarEclipse | SolarEvent::LunarEclipse => 34.0,
            SolarEvent::CosmicHorror | SolarEvent::Magi => 36.0,
            SolarEvent::StarOfBethlehem => 38.0,
            SolarEvent::Incursion => 40.0,
            SolarEvent::LadyOfTheSun => 42.0,
            SolarEvent::MadeInHeaven => 134.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct SolarEventOptions {
    pub on: bool,
    pub often: Option<SolarOften>,
    pub lasting: Option<SolarLasting>,
}

impl Default for SolarEventOptions {
    fn default() -> SolarEventOptions {
        SolarEventOptions {
            on: true,
            often: None,
            lasting: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct SolarSystem {
    pub shown: bool,
    pub place: SolarPlace,
    pub displays: BTreeMap<String, toml::Table>,
    pub palette: SolarPalette,
    pub sky: Option<[u8; 3]>,
    pub dots: Option<[u8; 3]>,
    pub camera: SolarCamera,
    #[serde(deserialize_with = "turn")]
    pub turn: f32,
    #[serde(deserialize_with = "tilt")]
    pub tilt: f32,
    #[serde(deserialize_with = "zoom")]
    pub zoom: f32,
    #[serde(deserialize_with = "flown")]
    pub flown: [f32; 3],
    pub orbits: SolarOrbits,
    pub orbit_color: Option<[u8; 3]>,
    pub orbit_colors: Vec<[u8; 3]>,
    pub names: SolarNames,
    pub craft: bool,
    #[serde(deserialize_with = "speed")]
    pub speed: f32,
    pub events: bool,
    pub natural: bool,
    pub often: SolarOften,
    pub lasting: SolarLasting,
    pub event_options: BTreeMap<SolarEvent, SolarEventOptions>,
    pub notices: bool,
    pub scenes: SolarScenes,
    pub now: Option<SolarEvent>,
    pub explore: bool,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct SolarAim {
    pub camera: SolarCamera,
    pub turn: f32,
    pub tilt: f32,
    pub zoom: f32,
    pub flown: [f32; 3],
}

impl Default for SolarSystem {
    fn default() -> SolarSystem {
        SolarSystem {
            shown: false,
            place: SolarPlace::default(),
            displays: BTreeMap::new(),
            palette: SolarPalette::default(),
            sky: None,
            dots: None,
            camera: SolarCamera::default(),
            turn: 0.0,
            tilt: 0.0,
            zoom: 0.0,
            flown: [0.0; 3],
            orbits: SolarOrbits::default(),
            orbit_color: None,
            orbit_colors: Vec::new(),
            names: SolarNames::default(),
            craft: true,
            speed: 1.0,
            events: true,
            natural: true,
            often: SolarOften::default(),
            lasting: SolarLasting::default(),
            event_options: BTreeMap::new(),
            notices: true,
            scenes: SolarScenes::default(),
            now: None,
            explore: false,
        }
    }
}

impl SolarSystem {
    pub fn dark(&self, scheme_dark: bool) -> bool {
        match (self.palette, self.sky.zip(self.dots)) {
            (SolarPalette::Space, _) => true,
            (SolarPalette::Custom, Some((sky, dots))) => {
                crate::luminance(sky) < crate::luminance(dots)
            }
            _ => scheme_dark,
        }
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

    pub fn world_orbit_color(&self, world: usize) -> Option<[u8; 3]> {
        match self.orbits {
            SolarOrbits::Single => Some(self.orbit_color.unwrap_or([u8::MAX; 3])),
            _ => self.orbit_colors.get(world.checked_sub(1)?).copied(),
        }
    }

    pub fn own_options(&self, event: SolarEvent) -> SolarEventOptions {
        self.event_options.get(&event).copied().unwrap_or_default()
    }

    pub fn offers(&self, event: SolarEvent) -> bool {
        !self.natural || event.is_natural()
    }

    pub fn happens_at_random(&self, event: SolarEvent) -> bool {
        self.events && self.offers(event) && self.own_options(event).on
    }

    pub fn minutes_between(&self, event: SolarEvent) -> f64 {
        let often = self.own_options(event).often.unwrap_or(self.often);
        event.mean_minutes() * often.wait()
    }

    pub fn times_longer(&self, event: SolarEvent) -> f64 {
        let lasting = self.own_options(event).lasting.unwrap_or(self.lasting);
        lasting.times()
    }
}

fn turn<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, -FARTHEST_TURN..=FARTHEST_TURN)
}

fn tilt<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, -SOLAR_FARTHEST_TILT..=SOLAR_FARTHEST_TILT)
}

fn zoom<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, SOLAR_ZOOM[0]..=SOLAR_ZOOM[1])
}

fn flown<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[f32; 3], D::Error> {
    let flown = <[f32; 3]>::deserialize(deserializer)?;
    match flown.iter().any(|part| part.is_nan()) {
        true => Err(serde::de::Error::custom("not a number")),
        false => Ok(flown.map(|part| part.clamp(-FARTHEST_FLOWN, FARTHEST_FLOWN))),
    }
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
        (options.sky, options.dots, options.orbit_color),
        &options.orbit_colors,
        [options.turn, options.tilt, options.zoom].map(f32::to_bits),
        (options.camera == SolarCamera::Free).then(|| options.flown.map(f32::to_bits)),
        options.craft,
        dark,
    )
        .hash(&mut hasher);
    let name = format!("{SOLAR_SYSTEM}-{:016x}.png", hasher.finish());
    Some(crate::wallpaper::thumbnails_dir()?.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(options: &str) -> SolarSystem {
        crate::tolerant(options.parse().unwrap())
    }

    #[test]
    fn a_new_account_sees_only_what_really_happens_in_space() {
        let options = SolarSystem::default();
        assert!(options.happens_at_random(SolarEvent::SolarEclipse));
        assert!(!options.happens_at_random(SolarEvent::Incursion));
        assert!(read("natural = false").happens_at_random(SolarEvent::Incursion));
    }

    #[test]
    fn an_event_keeps_its_own_options_over_the_shared_ones_and_after_being_saved() {
        let options = read(
            "often = \"few\"\nlasting = \"double\"\n[event-options.comet]\non = false\noften = \"many\"",
        );
        assert!(!options.happens_at_random(SolarEvent::Comet));
        assert_eq!(options.minutes_between(SolarEvent::Comet), 20.0);
        assert_eq!(options.minutes_between(SolarEvent::Nova), 120.0);
        assert_eq!(options.times_longer(SolarEvent::Comet), 2.0);
        let saved = toml::Table::try_from(&options).unwrap();
        assert_eq!(read(&saved.to_string()), options);
    }
}
