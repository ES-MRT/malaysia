use super::camera::Shot;
use super::events::Happening;
use super::math::{Vector, axes, eased, length, mixed, plus, times, way};
use super::signals::with;
use super::system::SUN;
use super::universe::{Universe, faded};

const KINDS: usize = 5;
const DEVOURER: usize = 4;
const TEAR_HUES: [f64; DEVOURER] = [0.42, 0.72, 0.95, 0.12];
const LASTS: f64 = 36.0;

pub struct Horror {
    kind: usize,
    side: f64,
    from: Vector,
    to: Vector,
    size: f64,
}

impl Universe {
    pub(super) fn wake_horror(&mut self) -> Horror {
        let chance = &mut self.chance;
        let kind = chance.other_than(KINDS, self.memory.horror);
        self.memory.horror = kind;
        let side = chance.side();
        let height = 0.28 + 0.34 * chance.part();
        let rise = 0.25 * chance.part() - 0.1;
        let size = 0.32 + 0.10 * chance.part();
        Horror {
            kind,
            side,
            from: self.viewer.way_to(-1.05 * side, height, None),
            to: self.viewer.way_to(0.95 * side, height + rise, None),
            size,
        }
    }

    pub(super) fn run_horror(&mut self, horror: &Horror, happening: &Happening) {
        let seconds = happening.seconds;
        if horror.kind == DEVOURER {
            self.devour_the_sun(seconds);
            return;
        }
        let up = |from: f64, to: f64| eased(seconds, from, to);
        let along = |part: f64| self.carried(happening, way(mixed(horror.from, horror.to, part)));
        let reach = 0.17 * up(0.0, 3.0);
        let from = along(0.05 - reach + 0.35 * up(16.0, 25.0));
        let to = along(0.05 + reach + 0.34 * up(4.0, 16.0));
        self.signals.horror = with(along(seconds / LASTS), horror.size);
        self.signals.horror_mist = [
            faded(seconds, [2.5, 7.0], [25.0, 36.0]),
            horror.side,
            horror.kind as f64,
            up(8.0, 14.0) - 1.0 + up(17.0, 25.0),
        ];
        let width = (0.0025 + 0.092 * up(2.5, 7.0)) * (1.0 - up(17.0, 25.0));
        self.signals
            .tear(0, from, to, width, TEAR_HUES[horror.kind]);
    }

    fn devour_the_sun(&mut self, seconds: f64) {
        let up = |from: f64, to: f64| eased(seconds, from, to);
        let Shot { at, above, .. } = self.viewer.shot;
        let sunward = way(times(at, -1.0));
        let [right, upward] = axes(sunward, above);
        let sun = (self.system.radii[SUN] / length(at)).min(1.0).asin();
        let scale = (2.5 * sun).max((5.5 * sun).min(0.24));
        let end = |x: f64, y: f64| {
            let offset = plus(times(right, x), times(upward, y));
            way(plus(sunward, times(offset, scale)))
        };
        let reach = 1.45 * up(0.0, 3.0);
        let width = match seconds < 18.0 {
            true => scale * (0.02 + 0.92 * up(2.5, 7.0)) * (1.0 - up(12.0, 18.0)),
            false => 0.0,
        };
        let (from, to) = (end(2.75, -reach), end(2.25, reach));
        let chews = match seconds > 12.0 && seconds < 25.0 {
            true => 0.03 * (seconds * 7.0).sin(),
            false => 0.0,
        };
        self.signals.horror[3] = 0.0;
        self.signals.tear(0, from, to, width, 0.78);
        self.signals.devourer = [
            4.7 * (1.0 - up(2.5, 12.0)) + chews,
            0.10 + 0.72 * faded(seconds, [4.0, 9.0], [11.0, 12.2]),
            faded(seconds, [2.0, 4.0], [25.5, 31.0]),
            up(12.0, 18.0),
        ];
        let swallowed = faded(seconds, [11.5, 13.0], [17.0, 20.0]);
        let swells = faded(seconds, [22.0, 25.0], [25.6, 26.4]);
        self.signals.devoured = [
            1.1 * faded(seconds, [13.0, 19.0], [21.0, 23.0]),
            swallowed + 1.6 * swells,
            faded(seconds, [25.0, 25.7], [26.0, 30.0]),
            1.0 - up(11.3, 13.0) + up(25.0, 26.5),
        ];
    }
}
