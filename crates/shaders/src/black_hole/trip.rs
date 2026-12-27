use config::{HOLE_LIGHT, HoleLook, HolePath};

use super::layout::{Layout, distance};
use crate::ink::linear;
use crate::snow::random;

const BOUNCE_LIGHTS: [[u8; 3]; 7] = [
    [0xff, 0x4d, 0x42],
    [0xff, 0x9f, 0x0a],
    [0xff, 0xe1, 0x4d],
    [0x4d, 0xff, 0xa8],
    [0x5c, 0xad, 0xff],
    [0xad, 0x66, 0xff],
    [0xff, 0x5c, 0xc8],
];
const UNIT: f32 = 5.8;
const OUT_OF_SIGHT: [f32; 2] = [15.0, 9.0];
const FADE_SECONDS: f32 = 1.2;
const GOALS_TRIED: usize = 60;
const ON_THE_WAY: usize = 12;
const LONGEST_WALK: f32 = 30.0;
const SIDES: usize = 4;

#[derive(Clone, Debug)]
pub struct Trip {
    path: HolePath,
    pace: [f32; 2],
    pub mass: f32,
    pub mapped: f32,
    pub beyond: f32,
    pub light: [f32; 3],
    bounced: Option<[u8; 3]>,
    since_bounce: f32,
    slope: f32,
    goal: Option<[f32; 2]>,
    walked: f32,
    walks: u32,
    side: Option<usize>,
    vanishing: bool,
    returning: bool,
}

fn toward(from: f32, to: f32, part: f32) -> f32 {
    from + (to - from) * part.min(1.0)
}

fn in_sight(layout: &Layout, at: [f32; 2], scale: f32) -> bool {
    let margin = OUT_OF_SIGHT.map(|side| side * scale);
    layout.areas.iter().any(|area| area.holds(at, margin))
}

fn goal(layout: &Layout, from: [f32; 2], ring: f32, near: f32, chance: &mut u64) -> [f32; 2] {
    for tried in 0..GOALS_TRIED {
        let area = layout.any_area(chance);
        let goal = area.point([random(chance), random(chance)]);
        let too_near = tried < 40 && distance(goal, from) < near;
        let clear = (1..=ON_THE_WAY).all(|step| {
            let part = step as f32 / ON_THE_WAY as f32;
            let on_the_way = [0, 1].map(|axis| from[axis] + (goal[axis] - from[axis]) * part);
            layout.fits(on_the_way, ring)
        });
        if !too_near && clear {
            return goal;
        }
    }
    layout.nearest_center(from)
}

fn outside(
    layout: &Layout,
    scale: f32,
    left_by: Option<usize>,
    chance: &mut u64,
) -> ([f32; 2], usize) {
    let mut last = ([0.0; 2], 0);
    for _ in 0..GOALS_TRIED {
        let area = layout.any_area(chance);
        let side = (random(chance) * SIDES as f32) as usize;
        let axis = side / 2;
        let mut spot = area.point([0.2 + 0.6 * random(chance); 2]);
        let away = (OUT_OF_SIGHT[axis] + 0.5) * scale;
        spot[axis] = match side % 2 {
            0 => area.at[axis] - away,
            _ => area.at[axis] + area.size[axis] + away,
        };
        last = (spot, side);
        if left_by != Some(side) && !in_sight(layout, spot, scale) {
            break;
        }
    }
    last
}

impl Trip {
    pub fn new(look: &HoleLook, chance: &mut u64) -> Trip {
        Trip {
            path: HolePath::Still,
            pace: [random(chance) - 0.5, random(chance) - 0.5],
            mass: 1.0,
            mapped: 0.0,
            beyond: 0.0,
            light: look.light.unwrap_or(HOLE_LIGHT).map(linear),
            bounced: None,
            since_bounce: 9.0,
            slope: 0.68,
            goal: None,
            walked: 0.0,
            walks: 0,
            side: None,
            vanishing: false,
            returning: false,
        }
    }

    pub fn advance(
        &mut self,
        look: &HoleLook,
        layout: &Layout,
        fitted: f32,
        at: &mut [f32; 2],
        delta: f32,
        chance: &mut u64,
    ) {
        let unit = layout.reference.scale() / UNIT;
        let scale = layout.scale(look, fitted);
        let ring = layout.ring(look, fitted);
        if self.path != look.path {
            self.path = look.path;
            self.returning = look.path == HolePath::Still && !layout.fits(*at, ring);
            (self.goal, self.side, self.bounced) = (None, None, None);
            (self.vanishing, self.walks) = (false, 0);
        }
        let on = |on: bool| f32::from(u8::from(on));
        self.mapped = toward(self.mapped, on(look.path != HolePath::Still), 1.5 * delta);
        self.beyond = toward(self.beyond, on(look.path == HolePath::Wander), 1.5 * delta);
        self.since_bounce += delta;
        let wanted = self.bounced.or(look.light).unwrap_or(HOLE_LIGHT);
        for (part, wanted) in self.light.iter_mut().zip(wanted.map(linear)) {
            *part = toward(*part, wanted, 7.0 * delta);
        }
        let hurry = if layout.holds(*at) { 1.0 } else { 1.8 };
        let speed = (4.0 + 30.0 * look.speed) * unit * hurry;
        if self.vanishing {
            self.mass = (self.mass - delta / FADE_SECONDS).max(0.0);
            if self.mass == 0.0 {
                let (spot, _) = outside(layout, scale, self.side, chance);
                *at = spot;
                (self.pace, self.vanishing) = ([0.0; 2], false);
                (self.side, self.walks, self.walked) = (None, 0, 0.0);
                let inside = layout.nearest_center(spot);
                self.goal = Some(goal(layout, inside, ring, 0.0, chance));
            }
            return;
        }
        self.mass = (self.mass + delta / FADE_SECONDS).min(1.0);
        let inside = layout.fits(*at, ring);
        match look.path {
            HolePath::Still if self.returning && !inside => {
                self.steer(*at, layout.nearest_center(*at), speed, 1.5 * delta);
                self.step(at, delta);
            }
            HolePath::Still => {
                self.returning = false;
                self.pace = self.pace.map(|pace| toward(pace, 0.0, 3.0 * delta));
                self.step(at, delta);
            }
            HolePath::StayOnScreen | HolePath::Bounce if !inside => {
                self.steer(*at, layout.nearest_center(*at), speed, 3.0 * delta);
                self.step(at, delta);
            }
            HolePath::Bounce => self.bounce(layout, ring, 1.8 * speed, at, delta, chance),
            HolePath::Wander | HolePath::StayOnScreen => {
                self.choose_goal(look.path, layout, (scale, ring), speed, *at, chance);
                self.walked += delta;
                self.steer(*at, self.goal.unwrap_or(*at), speed, 0.7 * delta);
                if look.path == HolePath::Wander {
                    self.step(at, delta);
                    self.vanishing = self.side.is_some() && !in_sight(layout, *at, scale);
                    return;
                }
                for axis in 0..2 {
                    if !self.slides(layout, ring, axis, at, delta) {
                        self.pace[axis] = 0.0;
                    }
                }
            }
        }
    }

    fn step(&self, at: &mut [f32; 2], delta: f32) {
        *at = [0, 1].map(|axis| at[axis] + self.pace[axis] * delta);
    }

    fn slides(
        &self,
        layout: &Layout,
        ring: f32,
        axis: usize,
        at: &mut [f32; 2],
        delta: f32,
    ) -> bool {
        let mut next = *at;
        next[axis] += self.pace[axis] * delta;
        let free = layout.fits(next, ring);
        if free {
            *at = next;
        }
        free
    }

    fn steer(&mut self, at: [f32; 2], goal: [f32; 2], speed: f32, part: f32) {
        let far = distance(at, goal).max(1.0);
        self.pace = [0, 1].map(|axis| {
            let wanted = (goal[axis] - at[axis]) / far * speed;
            toward(self.pace[axis], wanted, part)
        });
    }

    fn choose_goal(
        &mut self,
        path: HolePath,
        layout: &Layout,
        (scale, ring): (f32, f32),
        speed: f32,
        at: [f32; 2],
        chance: &mut u64,
    ) {
        let arrived = self
            .goal
            .is_some_and(|goal| self.side.is_none() && distance(goal, at) < speed * 1.2);
        if self.goal.is_some() && !arrived && self.walked <= LONGEST_WALK {
            return;
        }
        self.walked = 0.0;
        let leaves = path == HolePath::Wander && self.walks >= 2 && random(chance) < 0.6;
        self.walks += 1;
        if leaves {
            let (spot, side) = outside(layout, scale, None, chance);
            (self.goal, self.side) = (Some(spot), Some(side));
        } else {
            let near = 30.0 * layout.reference.scale() / UNIT;
            (self.goal, self.side) = (Some(goal(layout, at, ring, near, chance)), None);
        }
    }

    fn bounce(
        &mut self,
        layout: &Layout,
        ring: f32,
        speed: f32,
        at: &mut [f32; 2],
        delta: f32,
        chance: &mut u64,
    ) {
        let (down, across) = self.slope.sin_cos();
        self.pace = [
            across * speed.copysign(self.pace[0]),
            down * speed.copysign(self.pace[1]),
        ];
        let mut hit = false;
        for axis in 0..2 {
            if !self.slides(layout, ring, axis, at, delta) {
                self.pace[axis] = -self.pace[axis];
                hit = true;
            }
        }
        if !hit {
            return;
        }
        self.slope = 0.35 + 0.6 * random(chance);
        if self.since_bounce > 0.5 {
            self.since_bounce = 0.0;
            let last = BOUNCE_LIGHTS
                .iter()
                .position(|light| Some(*light) == self.bounced);
            let others = BOUNCE_LIGHTS.len() - usize::from(last.is_some());
            let next = (random(chance) * others as f32) as usize;
            let skipped = usize::from(last.is_some_and(|last| next >= last));
            self.bounced = Some(BOUNCE_LIGHTS[next + skipped]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::layout::Area;
    use super::*;

    const STEP: f32 = 1.0 / 30.0;

    fn three_displays() -> Layout {
        let area = |x, y, width, height| Area {
            at: [x, y],
            size: [width, height],
        };
        let areas = vec![
            area(0.0, 400.0, 1280.0, 800.0),
            area(1280.0, 0.0, 2560.0, 1440.0),
            area(3840.0, -300.0, 1080.0, 1920.0),
        ];
        Layout {
            space: area(0.0, -300.0, 4920.0, 1920.0),
            reference: areas[1],
            areas,
        }
    }

    #[test]
    fn a_hole_that_moves_never_jumps_in_sight_nor_leaves_when_it_may_not_and_visits_every_display()
    {
        let layout = three_displays();
        for path in [HolePath::Wander, HolePath::StayOnScreen, HolePath::Bounce] {
            for size in [0.2, 0.5, 1.0] {
                let look = HoleLook {
                    path,
                    size,
                    speed: 1.0,
                    ..HoleLook::default()
                };
                let mut chance = 7;
                let mut trip = Trip::new(&look, &mut chance);
                let mut at = layout.reference.center();
                let (ring, scale) = (layout.ring(&look, 1.0), layout.scale(&look, 1.0));
                let mut visited = [false; 3];
                for _ in 0..(40 * 60 * 30) {
                    let before = at;
                    trip.advance(&look, &layout, 1.0, &mut at, STEP, &mut chance);
                    let far = distance(before, at);
                    let seen = in_sight(&layout, before, scale) && in_sight(&layout, at, scale);
                    assert!(!seen || far < 60.0, "{path:?} {size}: {far}");
                    if path != HolePath::Wander {
                        assert!(layout.fits(at, ring), "{path:?} {size}: {at:?}");
                    }
                    for (visited, area) in visited.iter_mut().zip(&layout.areas) {
                        *visited |= area.holds(at, [0.0; 2]);
                    }
                }
                assert_eq!(visited, [true; 3], "{path:?} {size}");
            }
        }
    }

    #[test]
    fn a_bounce_changes_to_another_color_and_not_more_than_twice_a_second() {
        let layout = three_displays();
        let look = HoleLook {
            path: HolePath::Bounce,
            speed: 1.0,
            ..HoleLook::default()
        };
        let mut chance = 3;
        let mut trip = Trip::new(&look, &mut chance);
        let mut at = layout.reference.center();
        let mut changed = Vec::new();
        for frame in 0..(10 * 60 * 30) {
            let before = trip.bounced;
            trip.advance(&look, &layout, 1.0, &mut at, STEP, &mut chance);
            if trip.bounced != before {
                changed.push(frame);
            }
        }
        assert!(changed.len() > 20);
        assert!(changed.windows(2).all(|pair| pair[1] - pair[0] >= 15));
    }
}
