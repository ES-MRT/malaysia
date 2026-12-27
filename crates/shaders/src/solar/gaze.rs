use super::events::{Happening, beside};
use super::math::{Vector, dot, eased, plus, times, toward, way};
use super::signals::with;
use super::universe::{Universe, faded};

const NEBULA: usize = 2;
const DARK_GALAXY: usize = 3;
const KINDS: usize = 5;
const MOODS: usize = 8;
const MOST_BLINKS: usize = 14;
const MOST_GLANCES: usize = 28;

const BLINKING: usize = 0;
const STARING: usize = 1;
const RESTLESS: usize = 2;
const SEARCHING: usize = 3;
const FOLLOWING: usize = 4;
const SLEEPY: usize = 5;
const SUSPICIOUS: usize = 6;

#[rustfmt::skip]
const MANY_BLINKS: [f64; MOST_BLINKS] = [
    8.2, 8.6, 9.9, 10.2, 10.5, 12.1, 13.3, 13.6, 14.9, 15.1, 15.4, 16.8, 17.9, 18.2,
];
const NEVER: f64 = -9.0;

pub struct Gaze {
    at: Vector,
    kind: usize,
    mood: usize,
    size: f64,
    lean: f64,
    seed: f64,
    side: f64,
    blinks: [f64; MOST_BLINKS],
    glances: [[f64; 3]; MOST_GLANCES],
    looks: [f64; 2],
}

impl Universe {
    pub(super) fn open_eye(&mut self) -> Gaze {
        let chance = &mut self.chance;
        let kind = chance.other_than(KINDS, self.memory.eye);
        let mood = chance.other_than(MOODS, self.memory.mood);
        (self.memory.eye, self.memory.mood) = (kind, mood);
        let (least, more) = [
            (0.16, 0.16),
            (0.11, 0.10),
            (0.26, 0.16),
            (0.15, 0.11),
            (0.24, 0.12),
        ][kind];
        let mut blinks = [NEVER; MOST_BLINKS];
        match mood {
            BLINKING => blinks = MANY_BLINKS.map(|at| at + chance.part() * 0.25),
            RESTLESS => blinks[..2].copy_from_slice(&[10.0 + 3.0 * chance.part(), 16.2]),
            FOLLOWING => blinks[..2].copy_from_slice(&[9.5 + 2.0 * chance.part(), 15.5]),
            SUSPICIOUS => blinks[0] = 13.2,
            _ => {}
        }
        let mut next = 6.6;
        let glances = std::array::from_fn(|_| {
            let glance = [next, chance.swing() * 0.42, chance.swing() * 0.24];
            next += 0.45 + 1.1 * chance.part();
            glance
        });
        let (x, y) = ((chance.part() - 0.4) * 1.3, 0.60 + 0.12 * chance.part());
        let lean = if kind == DARK_GALAXY { 0.5 } else { 0.9 };
        Gaze {
            kind,
            mood,
            size: least + more * chance.part(),
            lean: (chance.part() - 0.5) * lean,
            seed: 1.0 + (chance.part() * 40.0).floor(),
            side: chance.side(),
            blinks,
            glances,
            looks: [0.0; 2],
            at: self.viewer.way_to(x, y, None),
        }
    }

    pub(super) fn run_eye(&mut self, gaze: &mut Gaze, happening: &Happening, delta: f64) {
        let seconds = happening.seconds;
        let direction = self.carried(happening, gaze.at);
        let nears = match gaze.mood {
            STARING => 1.0 + 0.16 * eased(seconds, 8.0, 17.0),
            _ => 1.0,
        };
        self.signals.gaze_at = with(direction, gaze.size * nears);
        self.signals.gaze_kind = [gaze.kind as f64, gaze.lean, gaze.seed, 0.0];
        let (mut open, target, rate) = self.mood_of(gaze, seconds, happening);
        for blink in gaze.blinks {
            open *= 1.0 - (-((seconds - blink) / 0.12).powi(2)).exp();
        }
        let follow = toward(rate, delta);
        for (looks, target) in gaze.looks.iter_mut().zip(target) {
            *looks += (target - *looks) * follow;
        }
        let light = faded(seconds, [0.0, 3.0], [21.5, 25.0]);
        self.signals.gaze = [open.max(0.0), gaze.looks[0], gaze.looks[1], light];
        if matches!(gaze.kind, NEBULA | DARK_GALAXY) {
            let [right, upward] = beside(direction);
            let (along, across) = gaze.lean.sin_cos();
            let reach = 1.3 * gaze.size * faded(seconds, [0.0, 3.0], [21.5, 24.0]);
            let slant = plus(times(right, across), times(upward, along));
            let end = |side: f64| way(plus(direction, times(slant, side * reach)));
            self.signals.gaze[3] = faded(seconds, [2.5, 4.5], [21.0, 22.5]);
            let width = match seconds < 24.0 {
                true => 0.0025 + gaze.size * 0.56 * self.signals.gaze[0],
                false => 0.0,
            };
            let hue = if gaze.kind == NEBULA { 0.10 } else { 0.97 };
            self.signals.tear(1, end(-1.0), end(1.0), width, hue);
        }
    }

    fn mood_of(
        &mut self,
        gaze: &Gaze,
        seconds: f64,
        happening: &Happening,
    ) -> (f64, [f64; 2], f64) {
        let within = |from: f64, to: f64| seconds >= from && seconds < to;
        let up = |from: f64, to: f64| eased(seconds, from, to);
        let open = faded(seconds, [3.0, 7.0], [19.0, 21.5]);
        let ahead = [0.0, 0.02];
        match gaze.mood {
            BLINKING => (open, ahead, 16.0),
            STARING => (open * (1.0 + 0.14 * up(11.0, 11.3)), ahead, 16.0),
            RESTLESS => {
                let glance = gaze
                    .glances
                    .iter()
                    .rev()
                    .find(|glance| glance[0] <= seconds);
                (open, glance.map_or(ahead, |[_, x, y]| [*x, *y]), 16.0)
            }
            SEARCHING => {
                let x = if within(7.5, 9.3) {
                    -gaze.side * 0.42
                } else if within(9.3, 11.0) {
                    gaze.side * 0.42
                } else if within(11.0, 12.4) {
                    -gaze.side * 0.20
                } else {
                    0.0
                };
                let y = if within(7.5, 12.4) { -0.10 } else { 0.02 };
                let squint = 1.0 - 0.45 * up(12.6, 13.0) * (1.0 - up(14.6, 14.8));
                (open * (squint + 0.14 * up(14.7, 14.9)), [x, y], 16.0)
            }
            FOLLOWING => match self.pointed_way(happening.monitor) {
                Some(pointed) => {
                    let [right, upward] = beside(self.carried(happening, gaze.at));
                    let x = 1.7 * dot(pointed, right);
                    let y = 1.7 * dot(pointed, upward);
                    let far = (x.hypot(y) / 0.45).max(1.0);
                    let (along, across) = gaze.lean.sin_cos();
                    let looks = [
                        (across * x + along * y) / far * 0.95,
                        (across * y - along * x) / far * 0.55,
                    ];
                    (open, looks, 9.0)
                }
                None => (open, [0.30 * (seconds * 0.9).sin(), 0.02], 9.0),
            },
            SLEEPY => {
                let nods = up(7.5, 10.5) * (1.0 - up(11.6, 11.8));
                let falls = up(12.6, 16.0) * (1.0 - up(16.6, 16.75));
                let sleeps = up(17.2, 19.0);
                let low = 0.22 * up(8.0, 10.5) * (1.0 - up(11.6, 11.8))
                    + 0.26 * up(13.0, 16.0) * (1.0 - up(16.6, 16.75))
                    + 0.2 * sleeps;
                let lids = 1.0 - 0.62 * nods - 0.80 * falls - 0.9 * sleeps;
                (open * lids, [0.0, 0.02 - low], 5.0)
            }
            SUSPICIOUS => {
                let lids = 1.0 - 0.55 * up(7.5, 8.2) * (1.0 - up(17.6, 18.2));
                let sweep = up(8.0, 9.0) * (1.0 - up(17.0, 18.0));
                let x = gaze.side * 0.40 * ((seconds - 8.0) * 0.75).sin() * sweep;
                (open * lids, [x, 0.02], 6.0)
            }
            _ => {
                let open = up(3.4, 3.7) * (1.16 - 0.16 * up(7.0, 8.0)) * (1.0 - up(13.6, 13.8));
                let mut x = if within(5.2, 6.4) {
                    -gaze.side * 0.34
                } else if within(9.5, 10.2) {
                    gaze.side * 0.38
                } else if within(10.8, 11.4) {
                    -gaze.side * 0.38
                } else {
                    0.0
                };
                let mut y = 0.02;
                if seconds > 7.2 {
                    x += (self.chance.part() - 0.5) * 0.05;
                    y += (self.chance.part() - 0.5) * 0.04;
                }
                (open, [x, y], 16.0)
            }
        }
    }
}
