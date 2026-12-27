use std::f64::consts::TAU;

use super::math::{Vector, cross, dot, from_globe, minus, plus, tilted, times, way, wrapped};

pub const SUN: usize = 0;
pub const EARTH: usize = 3;
pub const SATURN: usize = 6;
pub const WORLDS: usize = 9;
pub const CERES_YEAR: f64 = 0.235;
pub const CERES_RADIUS: f64 = 0.2;
pub const MOON_RADIUS: f64 = 0.1155;
pub const MOON_MONTH: f64 = 34.0;
pub const LANDING_PHASE: f64 = 0.9;
const BELT_DISTANCE: f64 = 52.0;

pub struct World {
    pub distance: f64,
    pub start: f64,
    pub radius: f64,
    pub tilt: f64,
    pub spin: f64,
    pub aside: f64,
    pub height: f64,
    pub share: f64,
    pub phase: f64,
    pub year: f64,
    pub grown: f64,
}

pub struct Moon {
    pub orbit: f64,
    pub size: f64,
    pub month: f64,
    pub tone: [f32; 3],
}

#[rustfmt::skip]
pub const WORLD: [World; WORLDS] = [
    World { distance: 0.0, start: 0.0, radius: 5.0, tilt: 0.12, spin: 0.05, aside: 0.42, height: -0.30, share: 0.62, phase: 0.0, year: 0.0, grown: 8.0 },
    World { distance: 16.0, start: 0.3, radius: 0.6, tilt: 0.03, spin: 0.05, aside: -0.55, height: -0.12, share: 0.50, phase: 1.15, year: 0.241, grown: 3.2 },
    World { distance: 24.0, start: 1.0, radius: 1.0, tilt: 0.05, spin: -0.03, aside: 0.55, height: 0.05, share: 0.60, phase: -0.9, year: 0.615, grown: 4.0 },
    World { distance: 33.0, start: 1.7, radius: 1.05, tilt: 0.41, spin: 0.09, aside: -0.50, height: -0.20, share: 0.72, phase: 0.85, year: 1.0, grown: 4.3 },
    World { distance: 42.0, start: 2.3, radius: 0.75, tilt: 0.44, spin: 0.09, aside: 0.60, height: -0.10, share: 0.62, phase: -0.8, year: 1.881, grown: 3.6 },
    World { distance: 62.0, start: 2.9, radius: 3.2, tilt: 0.05, spin: 0.16, aside: -0.50, height: -0.22, share: 0.95, phase: 1.2, year: 11.86, grown: 7.5 },
    World { distance: 84.0, start: 3.5, radius: 2.6, tilt: 0.40, spin: 0.14, aside: 0.12, height: -0.02, share: 0.46, phase: -0.75, year: 29.46, grown: 6.0 },
    World { distance: 104.0, start: 4.1, radius: 1.7, tilt: 1.71, spin: 0.08, aside: -0.55, height: 0.10, share: 0.55, phase: 0.8, year: 84.0, grown: 5.5 },
    World { distance: 124.0, start: 4.7, radius: 1.65, tilt: 0.49, spin: 0.08, aside: 0.58, height: -0.22, share: 0.70, phase: -0.85, year: 164.8, grown: 5.5 },
];

#[rustfmt::skip]
const MOONS: [Moon; 6] = [
    Moon { orbit: 1.7, size: 0.11, month: MOON_MONTH, tone: [0.86, 0.85, 0.82] },
    Moon { orbit: 1.65, size: 0.035, month: 22.0, tone: [0.70, 0.62, 0.55] },
    Moon { orbit: 1.27, size: 0.05, month: 30.0, tone: [1.0, 0.86, 0.42] },
    Moon { orbit: 2.62, size: 0.05, month: 52.0, tone: [0.92, 0.93, 0.95] },
    Moon { orbit: 1.6, size: 0.05, month: 34.0, tone: [0.78, 0.80, 0.82] },
    Moon { orbit: 1.6, size: 0.07, month: 36.0, tone: [0.95, 0.86, 0.82] },
];

pub fn moon_of(world: usize) -> Option<&'static Moon> {
    MOONS.get(world.checked_sub(EARTH)?)
}

pub fn moon_lean(world: usize) -> f64 {
    if world == EARTH {
        0.09
    } else {
        WORLD[world].tilt
    }
}

#[derive(Clone, Copy)]
pub struct System {
    pub seconds: f64,
    pub world_seconds: f64,
    pub month: f64,
    pub turned: f64,
    pub belt_turned: f64,
    pub swirl: f64,
    pub starts: [f64; WORLDS],
    pub offsets: [f64; WORLDS],
    pub moon_away: f64,
    pub moon_side: f64,
    pub closeness: f64,
    pub blur: f64,
    pub grown: f64,
    pub angles: [f64; WORLDS],
    pub places: [Vector; WORLDS],
    pub radii: [f64; WORLDS],
    pub moon: Vector,
    pub ceres: Vector,
    pub ceres_angle: f64,
}

impl System {
    pub fn new() -> System {
        let mut system = System {
            seconds: 40.0,
            world_seconds: 40.0,
            month: 1.0,
            turned: 0.0,
            belt_turned: 0.0,
            swirl: 0.0,
            starts: std::array::from_fn(|world| WORLD[world].start),
            offsets: [0.0; WORLDS],
            moon_away: 0.0,
            moon_side: 1.0,
            closeness: 1.0,
            blur: 0.0,
            grown: 1.0,
            angles: [0.0; WORLDS],
            places: [[0.0; 3]; WORLDS],
            radii: [0.0; WORLDS],
            moon: [0.0; 3],
            ceres: [0.0; 3],
            ceres_angle: 0.0,
        };
        system.settle();
        system
    }

    pub fn settle(&mut self) {
        for (index, world) in WORLD.iter().enumerate() {
            let own = world.radius + (world.grown - world.radius) * self.grown;
            self.radii[index] = own * self.closeness.sqrt();
            if index == SUN {
                continue;
            }
            self.radii[index] *= 1.0 - 0.7 * self.blur;
            let angle = self.starts[index] - self.turned / world.year;
            let distance = world.distance * self.closeness;
            self.angles[index] = angle;
            self.places[index] = [distance * angle.cos(), 0.0, distance * angle.sin()];
        }
        self.moon = self.moon_place(EARTH, self.month);
        self.ceres_angle = 5.2 - self.belt_turned * CERES_YEAR;
        self.ceres = [
            BELT_DISTANCE * self.ceres_angle.cos(),
            0.0,
            BELT_DISTANCE * self.ceres_angle.sin(),
        ];
    }

    pub fn moon_radius(&self) -> f64 {
        MOONS[0].size * self.radii[EARTH]
    }

    pub fn moon_phase(&self, world: usize) -> f64 {
        match moon_of(world) {
            Some(moon) if world != EARTH => self.world_seconds * TAU / moon.month,
            _ => self.month,
        }
    }

    pub fn moon_distance(&self) -> f64 {
        (MOONS[0].orbit + 3.3 * self.moon_away) * self.radii[EARTH]
    }

    pub fn moon_place(&self, world: usize, phase: f64) -> Vector {
        let distance = match moon_of(world) {
            Some(moon) if world != EARTH => moon.orbit * self.radii[world],
            _ => self.moon_distance(),
        };
        plus(
            self.places[world],
            times(
                tilted([phase.cos(), 0.0, -phase.sin()], moon_lean(world)),
                distance,
            ),
        )
    }

    pub fn spun(&self, world: usize) -> f64 {
        self.world_seconds * WORLD[world].spin + self.offsets[world]
    }

    pub fn on_world(&self, world: usize, latitude: f64, longitude: f64) -> Vector {
        from_globe(latitude, longitude, self.spun(world), WORLD[world].tilt)
    }

    pub fn moon_stand(&self) -> Vector {
        from_globe(
            25.0,
            180.0 + 64.0 * self.moon_side,
            self.month,
            moon_lean(EARTH),
        )
    }

    pub fn lunar_axes(&self) -> [Vector; 3] {
        let upward = self.moon_stand();
        let earthward = way(minus(self.places[EARTH], self.moon));
        let ahead = way(minus(earthward, times(upward, dot(earthward, upward))));
        [ahead, cross(ahead, upward), upward]
    }

    pub fn steer_moon(&mut self, phase: f64, part: f64) {
        let earth = self.places[EARTH];
        let goal = earth[2].atan2(-earth[0]) + phase;
        self.month += wrapped(goal - self.month) * part;
    }

    pub fn light_the_moon(&mut self) {
        let sunlit = |system: &System| dot(system.moon_stand(), way(times(system.moon, -1.0)));
        let mut best = (f64::MIN, self.month);
        for step in 0..24 {
            self.month = f64::from(step) * TAU / 24.0;
            self.settle();
            best = match sunlit(self) {
                lit if lit > best.0 => (lit, self.month),
                _ => best,
            };
        }
        self.month = best.1;
        self.settle();
    }

    pub fn land(&mut self, stays: bool) {
        let month = self.month;
        self.steer_moon(LANDING_PHASE, 1.0);
        self.settle();
        self.face_the_sun();
        if !stays {
            self.month = month;
            self.settle();
        }
    }

    fn face_the_sun(&mut self) {
        let sunward = way(times(self.moon, -1.0));
        self.moon_side = 1.0;
        let lit = dot(self.moon_stand(), sunward);
        self.moon_side = -1.0;
        if dot(self.moon_stand(), sunward) < lit {
            self.moon_side = 1.0;
        }
    }
}
