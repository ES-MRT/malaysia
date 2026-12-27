use config::{BlackHole, HoleLook, HoleScene, HoleSpread, MOST_HOLES};

use crate::snow::random;
use crate::solar::SolarDisplay;

pub const SPAN: [f32; 2] = [29.0, 20.0];
const RING: f32 = 5.3;
const WIDEST_RING: f32 = 0.3;
const SCREENS_COVERED: f32 = 3.0;
const HALO: f32 = 32.0;
const TOUCHING: f32 = 1.0;
const PLACES_TRIED: usize = 40;
const ELBOW_ROOM: f32 = 1.3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub at: [f32; 2],
    pub size: [f32; 2],
}

impl Area {
    pub fn of(display: &SolarDisplay) -> Area {
        Area {
            at: display.at.map(|side| side as f32),
            size: display.size.map(|side| side as f32),
        }
    }

    fn around(areas: &[Area]) -> Area {
        let side = |axis: usize| {
            let first = areas.iter().map(|area| area.at[axis]);
            let last = areas.iter().map(|area| area.at[axis] + area.size[axis]);
            let first = first.fold(f32::INFINITY, f32::min);
            (first, last.fold(f32::NEG_INFINITY, f32::max) - first)
        };
        let ((left, width), (top, height)) = (side(0), side(1));
        Area {
            at: [left, top],
            size: [width, height],
        }
    }

    pub fn center(&self) -> [f32; 2] {
        self.point([0.5; 2])
    }

    pub fn point(&self, part: [f32; 2]) -> [f32; 2] {
        [0, 1].map(|axis| self.at[axis] + part[axis] * self.size[axis])
    }

    pub fn part(&self, point: [f32; 2]) -> [f32; 2] {
        [0, 1].map(|axis| (point[axis] - self.at[axis]) / self.size[axis])
    }

    pub fn holds(&self, point: [f32; 2], margin: [f32; 2]) -> bool {
        [0, 1].iter().all(|&axis| {
            let from = point[axis] - self.at[axis];
            from >= -margin[axis] && from <= self.size[axis] + margin[axis]
        })
    }

    pub fn scale(&self) -> f32 {
        (self.size[0] / SPAN[0]).min(self.size[1] / SPAN[1])
    }
}

pub fn place_on(
    options: &BlackHole,
    displays: &[SolarDisplay],
    display: usize,
    part: [f32; 2],
) -> [f32; 2] {
    let place = match (options.spread, displays.get(display)) {
        (HoleSpread::Together, Some(shown)) => {
            let space = Layout::new(options, displays, display).space;
            space.part(Area::of(shown).point(part))
        }
        _ => part,
    };
    place.map(|side| side.clamp(0.0, 1.0))
}

pub fn respread(
    options: &mut BlackHole,
    displays: &[SolarDisplay],
    shown: &str,
    spread: HoleSpread,
) {
    if options.spread == spread {
        return;
    }
    options.scene = options.on(shown).clone();
    let areas: Vec<Area> = displays.iter().map(Area::of).collect();
    let main = displays.iter().position(|display| display.main);
    let main = areas.get(main.unwrap_or(0)).copied().unwrap_or_default();
    let space = Area::around(&areas);
    let from_together = options.spread == HoleSpread::Together;
    let to_together = spread == HoleSpread::Together;
    let moved = |place: [f32; 2]| match (from_together, to_together) {
        (true, false) => {
            let point = space.point(place);
            let near = |area: &&Area| match area.holds(point, [0.0; 2]) {
                true => 0.0,
                false => distance(area.center(), point),
            };
            let area = areas.iter().min_by(|a, b| near(a).total_cmp(&near(b)));
            let part = area.map_or(place, |area| area.part(point));
            part.map(|side| side.clamp(0.0, 1.0))
        }
        (false, true) => space.part(main.point(place)),
        _ => place,
    };
    options.scene.place = moved(options.scene.place);
    for hole in &mut options.scene.holes {
        hole.place = moved(hole.place);
    }
    options.spread = spread;
    options.displays.clear();
    if spread == HoleSpread::Own {
        let mut scene = options.scene.clone();
        scene.holes.truncate(MOST_HOLES / displays.len().max(1));
        let own = displays
            .iter()
            .map(|display| (display.identity.clone(), scene.clone()));
        options.displays = own.collect();
    }
}

pub fn largeness(look: &HoleLook) -> f32 {
    0.3 + look.size + 8.0 * (look.size - 0.7).max(0.0).powi(2)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub space: Area,
    pub reference: Area,
    pub areas: Vec<Area>,
}

impl Layout {
    pub fn new(options: &BlackHole, displays: &[SolarDisplay], display: usize) -> Layout {
        let all: Vec<Area> = displays.iter().map(Area::of).collect();
        let main = displays
            .iter()
            .position(|display| display.main)
            .unwrap_or(0);
        let one = |index: usize| {
            let area = all.get(index).copied().unwrap_or_default();
            Layout {
                space: area,
                reference: area,
                areas: vec![area],
            }
        };
        match options.spread {
            HoleSpread::Same => one(main),
            HoleSpread::Own => one(display),
            HoleSpread::Together => {
                let shown = displays
                    .iter()
                    .filter(|display| !options.hidden_on.contains(&display.identity));
                let shown: Vec<Area> = shown.map(Area::of).collect();
                let whole = one(main);
                Layout {
                    space: Area::around(&all),
                    areas: if shown.is_empty() { all } else { shown },
                    ..whole
                }
            }
        }
    }

    pub fn scale(&self, look: &HoleLook, fitted: f32) -> f32 {
        self.reference.scale() * largeness(look) * fitted
    }

    pub fn ring(&self, look: &HoleLook, fitted: f32) -> f32 {
        let sides = self.areas.iter().flat_map(|area| area.size);
        let smallest = sides.fold(f32::INFINITY, f32::min);
        (RING * self.scale(look, fitted)).min(WIDEST_RING * smallest)
    }

    pub fn holds(&self, point: [f32; 2]) -> bool {
        let mut areas = self.areas.iter();
        areas.any(|area| area.holds(point, [TOUCHING; 2]))
    }

    pub fn fits(&self, [x, y]: [f32; 2], radius: f32) -> bool {
        (0..8).all(|corner| {
            let (down, across) = (corner as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            self.holds([x + radius * across, y + radius * down])
        })
    }

    pub fn nearest_center(&self, point: [f32; 2]) -> [f32; 2] {
        let centers = self.areas.iter().map(Area::center);
        centers
            .min_by(|a, b| distance(*a, point).total_cmp(&distance(*b, point)))
            .unwrap_or(point)
    }

    pub fn any_area(&self, chance: &mut u64) -> Area {
        let index = random(chance) * self.areas.len() as f32;
        self.areas.get(index as usize).copied().unwrap_or_default()
    }

    pub fn free_place(&self, scene: &HoleScene, look: &HoleLook, chance: &mut u64) -> [f32; 2] {
        let taken = scene.shown();
        let room = ELBOW_ROOM * self.ring(look, self.fitted(scene));
        let spots = (0..PLACES_TRIED).map(|_| {
            let area = self.any_area(chance);
            let spot = [0, 1].map(|axis| {
                let free = (area.size[axis] - 2.0 * room).max(0.0);
                area.at[axis] + area.size[axis] / 2.0 + (random(chance) - 0.5) * free
            });
            let others = taken
                .iter()
                .map(|hole| distance(self.space.point(hole.place), spot));
            (others.fold(f32::INFINITY, f32::min), spot)
        });
        let freest = spots.max_by(|a, b| a.0.total_cmp(&b.0));
        self.space
            .part(freest.map(|(_, spot)| spot).unwrap_or_default())
    }

    pub fn fitted(&self, scene: &HoleScene) -> f32 {
        let count = scene.holes.len();
        if count < 2 {
            return 1.0;
        }
        let [width, height] = self.reference.size;
        let covered = |look: &HoleLook| (HALO * self.scale(look, 1.0)).powi(2);
        let looks = scene.holes.iter().map(|hole| hole.own.as_ref());
        let covered: f32 = looks.map(|own| covered(own.unwrap_or(&scene.look))).sum();
        let shared = 1.0 / (1.0 + 0.42 * (count as f32 - 1.0).powf(0.62));
        shared.min((SCREENS_COVERED * width * height / covered).sqrt())
    }
}

pub fn distance([x, y]: [f32; 2], [to_x, to_y]: [f32; 2]) -> f32 {
    (to_x - x).hypot(to_y - y)
}

#[cfg(test)]
mod tests {
    use config::OneHole;

    use super::*;

    fn displays() -> Vec<SolarDisplay> {
        let display = |id: u32, x: f64, width: f64| SolarDisplay {
            id,
            identity: format!("display {id}"),
            main: id == 1,
            at: [x, 0.0],
            size: [width, 1000.0],
        };
        vec![display(0, 0.0, 1000.0), display(1, 1000.0, 2000.0)]
    }

    #[test]
    fn a_hole_keeps_its_place_when_the_displays_share_it_and_when_they_stop() {
        let displays = displays();
        let mut options = BlackHole::default();
        options.scene.place = [0.25, 0.5];
        respread(&mut options, &displays, "display 0", HoleSpread::Together);
        assert_eq!(options.scene.place, [0.5, 0.5]);
        assert_eq!(place_on(&options, &displays, 1, [0.25, 0.5]), [0.5, 0.5]);
        respread(&mut options, &displays, "display 0", HoleSpread::Same);
        assert_eq!(options.scene.place, [0.25, 0.5]);
    }

    #[test]
    fn holes_of_their_own_on_each_display_are_never_more_than_the_limit_in_all() {
        let displays = displays();
        let mut options = BlackHole::default();
        let hole = |id| OneHole {
            id,
            place: [0.5; 2],
            own: None,
        };
        options.scene.show((0..99).map(hole).collect());
        respread(&mut options, &displays, "display 0", HoleSpread::Own);
        let total: usize = options.displays.values().map(|it| it.shown().len()).sum();
        assert_eq!((options.displays.len(), total), (2, 98));
    }

    #[test]
    fn a_new_hole_is_put_on_a_display_and_away_from_the_others() {
        let displays = displays();
        let options = BlackHole {
            spread: HoleSpread::Together,
            ..BlackHole::default()
        };
        let layout = Layout::new(&options, &displays, 0);
        let look = options.scene.look;
        for chance in 1..50 {
            let place = layout.free_place(&options.scene, &look, &mut chance.clone());
            let point = layout.space.point(place);
            assert!(layout.holds(point));
            assert!(distance(point, layout.space.point(options.scene.place)) > 300.0);
        }
    }
}
