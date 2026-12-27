use std::collections::BTreeMap;

use ctdesign::Rgba;
use serde::{Deserialize, Deserializer, Serialize};

use crate::wallpaper::{WallpaperShader, part};

pub const BLACK_HOLE: &str = "black-hole";
pub const MOST_HOLES: usize = 99;
pub const HOLE_LIGHT: [u8; 3] = [255, 204, 153];
const LIGHTNESS: f32 = 0.7;

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Behind {
    #[default]
    Wallpaper,
    Stars,
    FullSky,
    Vortex,
    Black,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum HolePath {
    #[default]
    Still,
    Wander,
    StayOnScreen,
    Bounce,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum HoleSpread {
    #[default]
    Same,
    Together,
    Own,
}

#[derive(Debug, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum HoleEvent {
    Birth,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct HoleLook {
    pub light: Option<[u8; 3]>,
    #[serde(deserialize_with = "part")]
    pub size: f32,
    #[serde(deserialize_with = "part")]
    pub density: f32,
    #[serde(deserialize_with = "part")]
    pub bend: f32,
    #[serde(deserialize_with = "part")]
    pub tilt: f32,
    pub disc_shown: bool,
    #[serde(deserialize_with = "part")]
    pub disc: f32,
    #[serde(deserialize_with = "part")]
    pub brightness: f32,
    pub beamed: bool,
    #[serde(deserialize_with = "part")]
    pub living: f32,
    #[serde(deserialize_with = "part")]
    pub unstable: f32,
    #[serde(deserialize_with = "part")]
    pub grain: f32,
    pub path: HolePath,
    #[serde(deserialize_with = "part")]
    pub speed: f32,
}

impl Default for HoleLook {
    fn default() -> HoleLook {
        HoleLook {
            light: None,
            size: 0.5,
            density: 0.5,
            bend: 0.6,
            tilt: 0.525,
            disc_shown: true,
            disc: 0.64,
            brightness: 0.5,
            beamed: false,
            living: 0.7,
            unstable: 0.0,
            grain: 0.0,
            path: HolePath::default(),
            speed: 0.4,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct OneHole {
    pub id: u32,
    #[serde(deserialize_with = "place")]
    pub place: [f32; 2],
    pub own: Option<HoleLook>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct HoleScene {
    pub behind: Behind,
    #[serde(flatten)]
    pub look: HoleLook,
    #[serde(deserialize_with = "place")]
    pub place: [f32; 2],
    #[serde(deserialize_with = "holes")]
    pub holes: Vec<OneHole>,
}

impl Default for HoleScene {
    fn default() -> HoleScene {
        HoleScene {
            behind: Behind::default(),
            look: HoleLook::default(),
            place: [0.5, 0.47],
            holes: Vec::new(),
        }
    }
}

pub fn hole_light(wallpaper: &[u8]) -> [u8; 3] {
    let dominant = ctappearance::backdrop::dominant_from_pixels(wallpaper);
    dominant.map_or(HOLE_LIGHT, |dominant| {
        let (hue, saturation, _) = dominant.to_hsl();
        let light = Rgba::from_hsl(hue, saturation, LIGHTNESS, 1.0).to_rgba8();
        [light[0], light[1], light[2]]
    })
}

impl HoleScene {
    pub fn usual_light(&self, wallpaper: [u8; 3]) -> [u8; 3] {
        match self.behind {
            Behind::Wallpaper => wallpaper,
            _ => HOLE_LIGHT,
        }
    }

    pub fn lit(&self, wallpaper: [u8; 3]) -> HoleScene {
        let light = self.usual_light(wallpaper);
        let mut scene = self.clone();
        let own = scene.holes.iter_mut().filter_map(|hole| hole.own.as_mut());
        for look in own.chain([&mut scene.look]) {
            look.light.get_or_insert(light);
        }
        scene
    }

    pub fn shown(&self) -> Vec<OneHole> {
        match self.holes.is_empty() {
            true => vec![OneHole {
                id: 0,
                place: self.place,
                own: None,
            }],
            false => self.holes.clone(),
        }
    }

    pub fn show(&mut self, holes: Vec<OneHole>) {
        match &holes[..] {
            [
                OneHole {
                    id: 0,
                    place,
                    own: None,
                },
            ] => (self.place, self.holes) = (*place, Vec::new()),
            _ => self.holes = holes,
        }
    }
}

#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct BlackHole {
    #[serde(flatten)]
    pub scene: HoleScene,
    pub spread: HoleSpread,
    pub hidden_on: Vec<String>,
    pub displays: BTreeMap<String, HoleScene>,
    pub weather: WallpaperShader,
    pub cinematic: bool,
    pub now: Option<HoleEvent>,
}

impl BlackHole {
    pub fn on(&self, display: &str) -> &HoleScene {
        let own = self.displays.get(display);
        own.filter(|_| self.spread == HoleSpread::Own)
            .unwrap_or(&self.scene)
    }

    pub fn scene_mut(&mut self, display: Option<&str>) -> &mut HoleScene {
        match display.filter(|_| self.spread == HoleSpread::Own) {
            Some(display) => {
                let shared = self.scene.clone();
                self.displays.entry(display.into()).or_insert(shared)
            }
            None => &mut self.scene,
        }
    }

    pub(crate) fn changes(&self) -> toml::Table {
        let table = |hole: &BlackHole| toml::Table::try_from(hole).unwrap_or_default();
        let (mut table, usual) = (table(self), table(&BlackHole::default()));
        table.retain(|key, value| usual.get(key) != Some(value));
        table
    }
}

fn holes<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<OneHole>, D::Error> {
    let mut holes = Vec::<OneHole>::deserialize(deserializer)?;
    let mut known = Vec::new();
    holes.retain(|hole| {
        let first = !known.contains(&hole.id);
        known.push(hole.id);
        first
    });
    holes.truncate(MOST_HOLES);
    Ok(holes)
}

fn place<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[f32; 2], D::Error> {
    let place = <[f32; 2]>::deserialize(deserializer)?;
    match place.iter().any(|side| side.is_nan()) {
        true => Err(serde::de::Error::custom("not a place")),
        false => Ok(place.map(|side| side.clamp(0.0, 1.0))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(table: &str) -> BlackHole {
        toml::from_str(table).unwrap()
    }

    #[test]
    fn a_black_hole_stays_on_the_screen_and_one_nowhere_is_not_read() {
        assert_eq!(read("place = [0.25, 1]").scene.place, [0.25, 1.0]);
        assert_eq!(read("place = [-2, 7.5]").scene.place, [0.0, 1.0]);
        assert!(toml::from_str::<BlackHole>("place = [nan, 0.5]").is_err());
    }

    #[test]
    fn what_is_stored_is_only_what_changed_and_reads_back_the_same() {
        let mut hole = BlackHole::default();
        assert!(hole.changes().is_empty());
        hole.scene.look.density = 0.25;
        hole.scene.behind = Behind::FullSky;
        let own = HoleLook {
            size: 0.75,
            path: HolePath::Bounce,
            ..HoleLook::default()
        };
        let one = |id, own| OneHole {
            id,
            place: [0.25, 0.5],
            own,
        };
        hole.scene.show(vec![one(0, None), one(4, Some(own))]);
        hole.spread = HoleSpread::Own;
        hole.scene_mut(Some("LG")).look.size = 0.125;
        assert_eq!(hole.changes().len(), 5);
        assert_eq!(read(&hole.changes().to_string()), hole);
        assert_eq!(hole.on("LG").look.size, 0.125);
        assert_eq!(hole.on("Dell"), &hole.scene);
    }

    #[test]
    fn a_hole_takes_the_color_of_the_wallpaper_while_it_is_seen_and_no_color_was_chosen() {
        let blue = hole_light(&[20, 40, 160, 255].repeat(64));
        assert!(blue[2] > 200 && blue[2] > blue[0] + 40);
        assert_eq!(hole_light(&[90, 90, 90, 255].repeat(64)), HOLE_LIGHT);
        let light = |scene: &HoleScene| scene.lit(blue).look.light;
        let mut scene = HoleScene::default();
        assert_eq!(light(&scene), Some(blue));
        scene.behind = Behind::Stars;
        assert_eq!(light(&scene), Some(HOLE_LIGHT));
        scene.look.light = Some([1, 2, 3]);
        assert_eq!(light(&scene), Some([1, 2, 3]));
    }

    #[test]
    fn at_most_ninety_nine_holes_are_read_and_a_repeated_one_only_once() {
        let line = |id| format!("[[holes]]\nid = {id}\nplace = [0.5, 0.5]\n");
        let many: String = (0..150).map(line).collect();
        assert_eq!(read(&many).scene.shown().len(), MOST_HOLES);
        assert_eq!(read(&[line(3), line(3)].concat()).scene.shown().len(), 1);
        assert_eq!(read("").scene.shown().len(), 1);
    }
}
