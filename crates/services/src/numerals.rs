use config::{CLOCK_WEIGHTS, ClockTypeface};

pub const OVERSHOOT: f32 = 1.7;
pub const HEIGHT: f32 = CAP + 2.0 * OVERSHOOT;

const CAP: f32 = 100.0;
const TOP: f32 = -OVERSHOOT;
const BOTTOM: f32 = CAP + OVERSHOOT;
const MASTER_WEIGHTS: Masters = [1.0, 400.0, 1000.0];
const LIGHTEST: f32 = 120.0;
const LIGHTEST_WITH_SERIFS: f32 = 300.0;
const HEAVIEST: f32 = 850.0;
const RAIL: f32 = 3.75;
const CURVE_STEPS: usize = 24;
const CORNER_STEPS: usize = 6;
const CIRCLE: f32 = 0.5523;
const FULL: f32 = 0.6;
const BALL_LEAST: f32 = 6.5;
const WAIST: f32 = 0.52;

pub type Point = [f32; 2];
type Masters = [f32; 3];

pub struct Numeral {
    pub width: f32,
    pub sides: [f32; 2],
    pub ink: Vec<Vec<Point>>,
}

#[derive(Clone, Copy)]
struct Pen {
    upright: f32,
    level: f32,
    bar: f32,
    corner: f32,
    gap: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum End {
    Joined,
    Cut,
    Free,
    Ball,
}

struct Path(Vec<Point>);

impl Path {
    fn from(x: f32, y: f32) -> Path {
        Path(vec![[x, y]])
    }

    fn last(&self) -> Point {
        self.0[self.0.len() - 1]
    }

    fn curve(mut self, near: Point, far: Point, to: Point) -> Path {
        self.0.extend([near, far, to]);
        self
    }

    fn line(self, x: f32, y: f32) -> Path {
        let from = self.last();
        let at = |share: f32| mix(from, [x, y], share);
        self.curve(at(1.0 / 3.0), at(2.0 / 3.0), [x, y])
    }

    fn flat(self) -> Vec<Point> {
        let curves = (self.0.len() - 1) / 3;
        (0..=curves * CURVE_STEPS)
            .map(|step| {
                let curve = (step / CURVE_STEPS).min(curves - 1);
                bezier(
                    &self.0[curve * 3..],
                    step as f32 / CURVE_STEPS as f32 - curve as f32,
                )
            })
            .collect()
    }

    fn over(self, x: f32, y: f32, roundness: f32) -> Path {
        let [from_x, from_y] = self.last();
        self.curve(
            [from_x + (x - from_x) * roundness, from_y],
            [x, y - (y - from_y) * roundness],
            [x, y],
        )
    }

    fn down(self, x: f32, y: f32, roundness: f32) -> Path {
        let [from_x, from_y] = self.last();
        self.curve(
            [from_x, from_y + (y - from_y) * roundness],
            [x - (x - from_x) * roundness, y],
            [x, y],
        )
    }
}

fn bezier(points: &[Point], share: f32) -> Point {
    let between = |index: usize| mix(points[index], points[index + 1], share);
    let near = mix(between(0), between(1), share);
    let far = mix(between(1), between(2), share);
    mix(near, far, share)
}

fn offset(curve: &[Point], [first, last]: [f32; 2]) -> impl Iterator<Item = Point> {
    let [from, near, far, to] = [curve[0], curve[1], curve[2], curve[3]];
    let ((leaving, start), (arriving, stop)) = (toward(from, near), toward(far, to));
    let shifted = |[x, y]: Point, [across, down]: Point, by: f32| [x + down * by, y - across * by];
    let (begin, end) = (shifted(from, leaving, first), shifted(to, arriving, last));
    let grown = |direction: Point| {
        let chord = |from: Point, to: Point| along([to[0] - from[0], to[1] - from[1]], direction);
        (chord(begin, end) / chord(from, to)).clamp(0.05, 4.0)
    };
    let (start, stop) = (start * grown(leaving), stop * grown(arriving));
    let controls = [
        begin,
        [begin[0] + leaving[0] * start, begin[1] + leaving[1] * start],
        [end[0] - arriving[0] * stop, end[1] - arriving[1] * stop],
        end,
    ];
    (0..=CURVE_STEPS).map(move |step| bezier(&controls, step as f32 / CURVE_STEPS as f32))
}

fn bend(corner: Point, before: Point, after: Point, reach: f32) -> impl Iterator<Item = Point> {
    let at = |to: Point, reach: f32| {
        let ([across, down], _) = toward(corner, to);
        [corner[0] + across * reach, corner[1] + down * reach]
    };
    let handle = reach * (1.0 - CIRCLE);
    let controls = [
        at(before, reach),
        at(before, handle),
        at(after, handle),
        at(after, reach),
    ];
    (0..=CORNER_STEPS).map(move |step| bezier(&controls, step as f32 / CORNER_STEPS as f32))
}

fn mix(from: Point, to: Point, share: f32) -> Point {
    [0, 1].map(|axis| from[axis] + (to[axis] - from[axis]) * share)
}

fn along([x, y]: Point, [across, down]: Point) -> f32 {
    x * across + y * down
}

fn trim(line: &mut Vec<Point>, reach: f32, measure: impl Fn(Point) -> f32) {
    let Some(kept) = line.iter().position(|&point| measure(point) >= reach) else {
        line.drain(..line.len() - 1);
        return;
    };
    if kept > 0 {
        let (before, after) = (line[kept - 1], line[kept]);
        let share = (reach - measure(before)) / (measure(after) - measure(before));
        line.splice(..kept, [mix(before, after, share)]);
    }
}

fn toward([x, y]: Point, to: Point) -> (Point, f32) {
    let (across, down) = (to[0] - x, to[1] - y);
    let length = across.hypot(down);
    ([across / length, down / length], length)
}

struct Drawing {
    stretch: f32,
    width: f32,
    pen: Pen,
    typeface: ClockTypeface,
    ink: Vec<Vec<Point>>,
}

impl Drawing {
    fn stroke(&mut self, path: Path, ends: [End; 2]) {
        let Pen { upright, level, .. } = self.pen;
        let last = path.0.len() - 1;
        let mut widths: Vec<f32> = (0..=last / 3)
            .map(|node| {
                let from = (node * 3).min(last - 1);
                let ([_, down], _) = toward(path.0[from], path.0[from + 1]);
                level + (upright - level) * down.abs()
            })
            .collect();
        for (end, node) in ends.into_iter().zip([0, last / 3]) {
            if end == End::Ball {
                widths[node] = level;
            }
        }
        self.swell(path, ends, &widths);
    }

    fn swell(&mut self, Path(points): Path, ends: [End; 2], widths: &[f32]) {
        let last = points.len() - 1;
        for (end, [x, y]) in ends.into_iter().zip([points[0], points[last]]) {
            if end == End::Ball {
                let radius = match self.typeface {
                    ClockTypeface::Serif => 4.5 + self.pen.upright * 0.21,
                    _ => (self.pen.upright * 0.48).max(BALL_LEAST),
                };
                let inward = radius - self.pen.level / 2.0;
                let side = if x < self.width / 2.0 {
                    inward
                } else {
                    -inward
                };
                self.dot([x + side, y], radius);
            }
        }
        let mut sides = [0.5, -0.5].map(|side| {
            let curves = points.windows(4).step_by(3).zip(widths.windows(2));
            curves
                .flat_map(|(curve, width)| offset(curve, [width[0] * side, width[1] * side]))
                .collect::<Vec<Point>>()
        });
        let limits = [(points[0], points[1]), (points[last], points[last - 1])];
        for (end, (limit, next)) in ends.into_iter().zip(limits) {
            let (inward, _) = toward(limit, next);
            if end == End::Cut {
                let away = |[x, y]: Point| along([x - limit[0], y - limit[1]], inward);
                sides
                    .iter_mut()
                    .for_each(|side| trim(side, self.pen.gap / 2.0, away));
            }
            if matches!(end, End::Cut | End::Free) {
                let corners = [sides[0][0], sides[1][0]];
                for (side, [corner, other]) in
                    sides.iter_mut().zip([corners, [corners[1], corners[0]]])
                {
                    let reach = toward(corner, other).1 / 2.0 * self.pen.corner;
                    trim(side, reach, |point| toward(corner, point).1);
                    side.splice(..0, bend(corner, other, side[0], reach));
                }
            }
            sides.iter_mut().for_each(|side| side.reverse());
        }
        let [mut outline, back] = sides;
        outline.extend(back.into_iter().rev());
        self.ink.push(outline);
    }

    fn dot(&mut self, [x, y]: Point, radius: f32) {
        let steps = 2 * CURVE_STEPS;
        let circle = (0..steps).map(|step| {
            let (down, along) = (std::f32::consts::TAU * step as f32 / steps as f32).sin_cos();
            [x + along * radius, y + down * radius]
        });
        self.ink.push(circle.collect());
    }

    fn shape(&mut self, corners: &[Point]) {
        let radius = match self.typeface {
            ClockTypeface::Rounded => self.pen.level * 0.5,
            ClockTypeface::Soft => self.pen.upright * 0.17,
            ClockTypeface::Serif => 1.0 + self.pen.upright * 0.02,
            _ => self.pen.upright * 0.11,
        };
        let count = corners.len();
        let mut outline = Vec::new();
        for (index, &corner) in corners.iter().enumerate() {
            let (before, after) = (
                corners[(index + count - 1) % count],
                corners[(index + 1) % count],
            );
            let (back, ahead) = (toward(corner, before), toward(corner, after));
            let turn = back.0[0] * ahead.0[1] - back.0[1] * ahead.0[0];
            let reach = radius.min(back.1 / 2.0).min(ahead.1 / 2.0);
            if turn > -0.1 || reach < 0.05 {
                outline.push(corner);
                continue;
            }
            outline.extend(bend(corner, before, after, reach));
        }
        self.ink.push(outline);
    }

    fn split(&self) -> End {
        if self.is_cut() { End::Cut } else { End::Joined }
    }

    fn terminal(&self) -> End {
        match self.typeface {
            ClockTypeface::Slab => End::Ball,
            _ => End::Free,
        }
    }

    fn hooks(&self) -> [f32; 5] {
        let Pen { upright, level, .. } = self.pen;
        let g = self.stretch;
        let tail = 100.0 * g - 22.7 - (g - 1.0) * 9.0 - upright * 0.24;
        let [second, third] =
            [25.6, 22.5].map(|thinnest| thinnest + (g - 1.0) * 9.0 + upright * 0.25);
        let sixth = 22.2 + (g - 1.0) * 9.0 + upright * 0.16;
        match self.typeface {
            ClockTypeface::Slab => [
                level / 2.0,
                24.6,
                24.8,
                77.5 - upright * 0.1,
                24.2 - upright * 0.17,
            ],
            ClockTypeface::Rounded => [
                upright / 2.0 - level * 0.1,
                second + level * 0.24,
                third + level * 0.24,
                tail - level * 0.24,
                sixth + level * 0.17,
            ],
            _ => [upright / 2.0, second, third, tail, sixth],
        }
    }

    fn hooked(&self) -> f32 {
        0.54 + self.pen.upright * 0.003
    }

    fn is_cut(&self) -> bool {
        self.typeface == ClockTypeface::Stencil
    }

    fn ring(&mut self, [left, right]: Point, [top, bottom]: Point, roundness: [f32; 2]) {
        let Pen { upright, level, .. } = self.pen;
        let (left, right) = (left + upright / 2.0, right - upright / 2.0);
        let (top, bottom) = (top + level / 2.0, bottom - level / 2.0);
        let (center, middle) = ((left + right) / 2.0, (top + bottom) / 2.0);
        for side in [right, left] {
            let half = Path::from(center, top)
                .over(side, middle, roundness[0])
                .down(center, bottom, roundness[1]);
            self.stroke(half, [self.split(); 2]);
        }
    }

    fn plain(&mut self, character: char) {
        let Pen {
            upright,
            level,
            bar,
            ..
        } = self.pen;
        let width = self.width;
        let g = self.stretch;
        let (cap, bottom_edge) = (CAP * g, CAP * g + OVERSHOOT);
        let full = FULL + (g - 1.0) * 0.09;
        let is_slab = self.typeface == ClockTypeface::Slab;
        let (split, terminal) = (self.split(), self.terminal());
        let (top, bottom) = (TOP + level / 2.0, bottom_edge - level / 2.0);
        let [hook, second, third, ..] = self.hooks();
        let hooked = self.hooked();
        match character {
            '0' => self.ring([0.0, width], [TOP, bottom_edge], [full; 2]),
            '1' => {
                let foot = if is_slab { 17.0 } else { 0.0 };
                let (left, right) = (width - foot - upright, width - foot);
                let (drop, thick) = if is_slab {
                    (13.0, bar * 0.84)
                } else {
                    (17.3, 0.7 + bar * 0.98)
                };
                let peak = left - 1.5;
                let slope = drop / peak;
                let below = |x: f32| drop + thick - slope * x + upright * 0.1 * x / left;
                if self.is_cut() {
                    let edge = left - self.pen.gap;
                    self.shape(&[
                        [0.0, drop],
                        [edge, drop - slope * edge],
                        [edge, below(edge)],
                        [0.0, drop + thick],
                    ]);
                    self.shape(&[[left, 0.0], [right, 0.0], [right, cap], [left, cap]]);
                } else {
                    self.shape(&[
                        [0.0, drop],
                        [peak, 0.0],
                        [right, 0.0],
                        [right, cap],
                        [left, cap],
                        [left, below(left)],
                        [0.0, drop + thick],
                    ]);
                }
                if is_slab {
                    self.slab([0.0, width]);
                }
            }
            '2' => {
                let middle = width * 0.48;
                let start = Path::from(hook, second).down(middle, top, hooked);
                self.stroke(start, [terminal, split]);
                let spare = if is_slab { 0.8 } else { 4.3 - upright * 0.12 };
                let right = width - spare - upright / 2.0;
                let elbow = [width * 0.64, 55.0 * g];
                let base = cap - bar;
                let end = [upright * if is_slab { 0.28 } else { 0.42 }, cap - bar / 2.0];
                let ([across, down], _) = toward(elbow, end);
                let thin = (level + bar) / 2.0;
                let covered = 4.0 + level * 0.55;
                let bowl = Path::from(middle, top)
                    .over(right, 27.0 * g, full)
                    .curve(
                        [right, 39.0 * g],
                        [elbow[0] - across * 9.0 * g, elbow[1] - down * 9.0 * g],
                        elbow,
                    )
                    .line(elbow[0] + across * covered, elbow[1] + down * covered);
                self.swell(bowl, [split, End::Joined], &[level, upright, thin, thin]);
                let slope = across / down;
                let half = thin / 2.0;
                let (left, right) = (elbow[0] - down * half, elbow[0] + down * half);
                let (above, below) = (elbow[1] + across * half, elbow[1] - across * half);
                let edge = |y: f32| right + (y - below) * slope;
                let heel = above - left / slope;
                if self.is_cut() {
                    let near = self.pen.gap / down;
                    self.shape(&[
                        [left, above],
                        [right, below],
                        [edge(cap), cap],
                        [0.0, cap],
                        [0.0, heel],
                    ]);
                    self.shape(&[
                        [edge(base) + near, base],
                        [width, base],
                        [width, cap],
                        [edge(cap) + near, cap],
                    ]);
                } else {
                    self.shape(&[
                        [left, above],
                        [right, below],
                        [edge(base), base],
                        [width, base],
                        [width, cap],
                        [0.0, cap],
                        [0.0, heel],
                    ]);
                }
                if is_slab {
                    let tick = width - upright * 0.6;
                    self.shape(&[
                        [tick, base - 13.5],
                        [width, base - 13.5],
                        [width, cap],
                        [tick, cap],
                    ]);
                }
            }
            '3' => {
                let (middle, waist) = (width * 0.5, 47.3 * g + upright * 0.08);
                let start = Path::from(width * 0.035 + hook, third);
                let start = start.down(middle, top, hooked);
                self.stroke(start, [terminal, split]);
                let bowl = Path::from(middle, top)
                    .over(
                        width * (0.92 + upright * 0.0014) - upright / 2.0,
                        24.5 * g,
                        full,
                    )
                    .down(width * 0.53, waist, WAIST)
                    .line(width * 0.33, waist);
                self.stroke(bowl, [split, End::Free]);
                let bowl = Path::from(width * 0.33, waist)
                    .line(width * 0.53, waist)
                    .over(width - upright / 2.0, 74.0 * g, WAIST)
                    .down(middle, bottom, full);
                self.stroke(bowl, [End::Free, split]);
                self.tail(middle, bottom);
            }
            '4' => {
                let arm = 17.0 - upright * 0.17 - if is_slab { 0.5 } else { 0.0 };
                let (left, right) = (width - arm - upright * 0.94, width - arm);
                let (above, below) = if is_slab {
                    let middle = 75.7 * g - upright * 0.31;
                    (middle - level / 2.0, middle + level / 2.0)
                } else {
                    let middle = 71.6 * g + upright * 0.08;
                    (middle - bar / 2.0, middle + bar / 2.0)
                };
                let (reach, thick) = if is_slab { (0.17, 0.76) } else { (0.48, 0.9) };
                let peak = left - upright * reach;
                let slope = (above - 1.5) / peak;
                let inner = peak + upright * thick;
                let tip = inner - above / slope;
                if self.is_cut() {
                    let edge = left - self.pen.gap;
                    self.shape(&[
                        [peak.min(edge), ((peak - edge) * slope).max(0.0)],
                        [edge.min(inner), ((peak - edge) * slope).max(0.0)],
                        [edge.min(inner), ((inner - edge) * slope).max(0.0)],
                        [tip, above],
                        [edge, above],
                        [edge, below],
                        [0.0, below],
                        [0.0, above - 1.5],
                    ]);
                    self.shape(&[[left, 0.0], [right, 0.0], [right, cap], [left, cap]]);
                    self.shape(&[
                        [left + 2.0, above],
                        [width, above],
                        [width, below],
                        [left + 2.0, below],
                    ]);
                } else {
                    self.shape(&[
                        [peak, 0.0],
                        [right, 0.0],
                        [right, above],
                        [width, above],
                        [width, below],
                        [right, below],
                        [right, cap],
                        [left, cap],
                        [left, below],
                        [0.0, below],
                        [0.0, above - 1.5],
                    ]);
                    self.shape(&[[left, (inner - left) * slope], [tip, above], [left, above]]);
                }
                if is_slab {
                    self.slab([left + right - width, width]);
                }
            }
            '5' => {
                let (corner, foot) = (7.5 - upright * 0.05, 2.6 - upright * 0.05);
                let end = width * 0.92;
                let heel = if is_slab {
                    55.6 * g + upright * 0.07
                } else {
                    52.2 * g + upright * 0.3
                };
                let thick = upright * 0.8;
                if self.is_cut() {
                    let near = corner + thick + self.pen.gap;
                    self.shape(&[
                        [corner, 0.0],
                        [corner + thick, 0.0],
                        [foot + thick, heel],
                        [foot, heel],
                    ]);
                    self.shape(&[[near, 0.0], [end, 0.0], [end, bar], [near - 1.5, bar]]);
                } else {
                    self.shape(&[
                        [corner, 0.0],
                        [end, 0.0],
                        [end, bar],
                        [corner + thick - 1.5, bar],
                        [foot + thick, heel],
                        [foot, heel],
                    ]);
                }
                let middle = width * 0.49;
                let start = [foot + thick * 0.72, heel - level * 0.26];
                let crown = 34.3 * g + level * 0.46;
                let bowl = Path::from(start[0], start[1])
                    .curve(
                        [start[0] + 5.5, start[1] - 8.0 * g],
                        [width * 0.36, crown],
                        [width * 0.5, crown],
                    )
                    .over(width - upright / 2.0, 68.0 * g, full)
                    .down(middle, bottom, full);
                let widths = [level * 0.7, level * 0.92, upright, level];
                self.swell(bowl, [End::Joined, split], &widths);
                self.tail(middle, bottom);
            }
            '6' => self.six(),
            '7' => {
                let foot = width
                    * if is_slab {
                        0.16
                    } else {
                        0.168 - upright * 0.0013
                    };
                let heel = bar * 0.87;
                let inner = width - upright * if is_slab { 0.73 } else { 0.92 };
                let slope = (inner - foot) / (cap - bar);
                let edge = |y: f32| foot + slope * (cap - y);
                if self.is_cut() {
                    let near = self.pen.gap * 1.1;
                    self.shape(&[
                        [edge(0.0), 0.0],
                        [width, 0.0],
                        [width, heel],
                        [foot + upright, cap],
                        [foot, cap],
                    ]);
                    self.shape(&[
                        [0.0, 0.0],
                        [edge(0.0) - near, 0.0],
                        [edge(bar) - near, bar],
                        [0.0, bar],
                    ]);
                } else {
                    self.shape(&[
                        [0.0, 0.0],
                        [width, 0.0],
                        [width, heel],
                        [foot + upright, cap],
                        [foot, cap],
                        [edge(bar), bar],
                        [0.0, bar],
                    ]);
                }
                if is_slab {
                    let tick = upright * 0.6;
                    self.shape(&[
                        [0.0, 0.0],
                        [tick, 0.0],
                        [tick, bar + 13.5],
                        [0.0, bar + 13.5],
                    ]);
                }
            }
            '8' => {
                let (waist, pinched) = (46.4 * g + upright * 0.1, 0.61 - upright * 0.004);
                let inset = width * (0.08 - upright * 0.0018);
                self.ring(
                    [inset, width - inset],
                    [TOP, waist + level / 2.0],
                    [full, pinched],
                );
                self.ring(
                    [0.0, width],
                    [waist - level / 2.0, bottom_edge],
                    [pinched, full],
                );
            }
            _ => self.nine(Drawing::six),
        }
    }

    fn tail(&mut self, middle: f32, bottom: f32) {
        let terminal = self.terminal();
        let [hook, _, _, rise, _] = self.hooks();
        let tail = Path::from(middle, bottom).over(hook, rise, self.hooked());
        self.stroke(tail, [self.split(), terminal]);
    }

    fn slab(&mut self, [from, to]: [f32; 2]) {
        let cap = CAP * self.stretch;
        let top = cap - self.pen.level;
        self.shape(&[[from, top], [to, top], [to, cap], [from, cap]]);
    }

    fn six(&mut self) {
        let width = self.width;
        let g = self.stretch;
        let bottom_edge = CAP * g + OVERSHOOT;
        let full = FULL + (g - 1.0) * 0.09;
        let Pen { upright, level, .. } = self.pen;
        let (split, terminal) = (self.split(), self.terminal());
        let (top, bottom) = (TOP + level / 2.0, bottom_edge - level / 2.0);
        let middle = width * 0.52;
        let [hook, .., drop] = self.hooks();
        let start = Path::from(width * 0.96 - hook, drop).down(middle, top, self.hooked());
        self.stroke(start, [terminal, split]);
        let fullness = 0.58 + upright * 0.0033;
        let shoulder = Path::from(middle, top).over(upright / 2.0, 54.0 * g, fullness);
        self.stroke(shoulder, [split, End::Joined]);
        let hip = upright * 0.75;
        let back = Path::from(hip / 2.0, 54.0 * g).down(middle, bottom, full);
        self.swell(back, [End::Joined, split], &[hip, level]);
        let bowl = Path::from(middle, bottom)
            .over(width - upright / 2.0, 68.0 * g, full)
            .down(width * 0.55, 34.5 * g + level * 0.46, full)
            .over(upright * 0.7 + 2.0, 68.0 * g, CIRCLE)
            .down(middle, bottom, CIRCLE);
        let widths = [level, upright, level * 0.92, upright * 0.6, level];
        self.swell(bowl, [split; 2], &widths);
    }

    fn nine(&mut self, six: fn(&mut Drawing)) {
        let first = self.ink.len();
        six(self);
        for [x, y] in self.ink[first..].iter_mut().flatten() {
            (*x, *y) = (self.width - *x, CAP * self.stretch - *y);
        }
    }

    fn modern(&mut self, character: char) {
        let width = self.width;
        let Pen {
            upright,
            level,
            bar,
            ..
        } = self.pen;
        let (top, bottom) = (TOP + level / 2.0, BOTTOM - level / 2.0);
        let base = CAP - bar;
        let ball = 84.5 - upright * 0.25;
        let floor = BOTTOM - bar * 0.2;
        match character {
            '0' => self.ring([0.0, width], [TOP, BOTTOM], [FULL; 2]),
            '1' => {
                let stem = upright * 0.93;
                let left = (width - stem) / 2.0;
                let right = left + stem;
                let foot = |from: f32, to: f32| {
                    let bracket = from + (to - from) * 0.5;
                    Path::from(from, 83.0)
                        .down(bracket, 95.8, 0.72)
                        .line(to, 97.0)
                        .flat()
                };
                let drop = 8.6 + upright * 0.36;
                let mut outline = Path::from(0.0, drop)
                    .curve(
                        [left * 0.6, drop - 4.5],
                        [left, drop * 0.4],
                        [left + stem * 0.4, 0.0],
                    )
                    .flat();
                outline.push([right, 0.0]);
                outline.extend(foot(right, width));
                outline.extend([[width, CAP], [0.0, CAP]]);
                outline.extend(foot(left, 0.0).into_iter().rev());
                outline.extend([[left, drop - 1.5], [1.0, drop + 2.5]]);
                self.shape(&outline);
            }
            '2' => {
                let thick = bar * 0.83;
                let (start, crown) = (14.0 + upright * 0.55, TOP + thick / 2.0);
                let hook = Path::from(1.5, start)
                    .curve(
                        [3.5, start * 0.5],
                        [width * 0.24, crown],
                        [width * 0.5, crown],
                    )
                    .over(width * 0.98 - upright / 2.0, 27.0, FULL)
                    .curve(
                        [width * 0.98 - upright / 2.0, 48.0],
                        [width * 0.4, 61.0],
                        [-1.0, base + 5.0],
                    );
                let widths = [3.0, thick, upright, 4.0 + upright * 0.12];
                self.swell(hook, [End::Free, End::Joined], &widths);
                self.shape(&[
                    [0.0, base + 2.0],
                    [6.0, base],
                    [width, base],
                    [width - 1.2, CAP],
                    [0.0, CAP],
                ]);
            }
            '3' => {
                let thick = bar * 0.8;
                let (start, crown) = (13.0 + upright * 0.55, TOP + thick / 2.0);
                let waist = 45.5 + upright * 0.11;
                let hook = Path::from(2.5, start)
                    .curve(
                        [5.0, start * 0.5],
                        [width * 0.24, crown],
                        [width * 0.47, crown],
                    )
                    .over(width * 0.96 - upright / 2.0, 23.0, FULL)
                    .down(width * 0.45, waist, CIRCLE)
                    .line(width * 0.25, waist + 0.5);
                self.swell(
                    hook,
                    [End::Free; 2],
                    &[3.0, thick, upright * 0.94, 4.0, 4.0],
                );
                let bowl = Path::from(width * 0.25, waist + 0.5)
                    .line(width * 0.4, waist + 0.5)
                    .over(width - upright / 2.0, 73.0, 0.66)
                    .down(width * 0.44, floor, FULL)
                    .curve([width * 0.23, floor], [3.0, 92.0], [level / 2.0, ball]);
                self.swell(
                    bowl,
                    [End::Free, End::Ball],
                    &[4.0, 4.0, upright, bar * 0.4, level],
                );
            }
            '4' => {
                let stem = upright * 0.86;
                let right = width * (0.74 + upright * 0.0033);
                let left = right - stem;
                let middle = 67.9 + upright * 0.11;
                let (above, below) = (middle - bar * 0.43, middle + bar * 0.43);
                self.shape(&[
                    [left + stem * 0.15, 0.0],
                    [right, 0.0],
                    [right, above],
                    [width, above],
                    [width - 0.8, below],
                    [right, below],
                    [right, CAP],
                    [left, CAP],
                    [left, below],
                    [0.0, below],
                    [0.0, above + 3.0],
                ]);
                self.shape(&[[left, 12.5], [width * 0.135, above], [left, above]]);
            }
            '5' => {
                let (corner, heel) = (width * 0.2, 51.4 + upright * 0.18);
                let crown = 38.0 + bar * 0.31;
                self.shape(&[
                    [corner, 0.0],
                    [width * 0.94, 0.0],
                    [width * 0.92, bar],
                    [corner + 2.3, bar],
                    [width * 0.125, heel - 5.5],
                    [width * 0.11, heel],
                    [width * 0.06, heel],
                ]);
                let bowl = Path::from(width * 0.11, heel - 2.0)
                    .curve(
                        [width * 0.2, crown + 2.0],
                        [width * 0.36, crown],
                        [width * 0.52, crown],
                    )
                    .over(width - upright / 2.0, 69.0, FULL)
                    .down(width * 0.43, floor, FULL)
                    .curve([width * 0.22, floor], [3.0, 92.0], [level / 2.0, ball]);
                let widths = [2.0, bar * 0.62, upright, bar * 0.4, level];
                self.swell(bowl, [End::Joined, End::Ball], &widths);
            }
            '6' => self.modern_six(),
            '7' => {
                let foot = 11.5 + upright * 0.34;
                let leg = |side: f32| {
                    let (start, heel) = (2.75 * side, upright * 0.485 * side);
                    let at = |share: f32| start + (heel - start) * share;
                    Path::from(width - 2.75 + start, bar - 1.0)
                        .curve(
                            [width * 0.78 + at(0.26), 37.0],
                            [foot + width * 0.18 + at(0.74), 64.0],
                            [foot + heel, CAP],
                        )
                        .flat()
                };
                let mut outline = vec![[1.0, 0.0], [width, 0.0]];
                outline.extend(leg(1.0));
                outline.extend(leg(-1.0).into_iter().rev());
                outline.extend([[width - 6.0, bar], [0.0, bar]]);
                self.shape(&outline);
            }
            '8' => {
                let spine = Path::from(width * 0.5, top)
                    .over(width * 0.04 + upright * 0.4, 23.0, FULL)
                    .curve(
                        [width * 0.04 + upright * 0.4, 36.0],
                        [width * 0.32, 41.0],
                        [width * 0.5, 47.5],
                    )
                    .curve(
                        [width * 0.7, 55.0],
                        [width - upright * 0.42, 60.0],
                        [width - upright * 0.42, 74.0],
                    )
                    .down(width * 0.5, bottom, FULL);
                let widths = [level, upright * 0.8, upright * 0.8, upright * 0.84, level];
                self.swell(spine, [End::Joined; 2], &widths);
                let upper = Path::from(width * 0.5, top)
                    .over(width * 0.965 - upright * 0.4, 20.0, FULL)
                    .curve(
                        [width * 0.965 - upright * 0.4, 31.0],
                        [width * 0.72, 38.0],
                        [width * 0.55, 46.5],
                    );
                self.swell(upper, [End::Joined; 2], &[level, upright * 0.8, 2.0]);
                let lower = Path::from(width * 0.42, 47.5)
                    .curve(
                        [width * 0.22, 56.0],
                        [upright * 0.4, 65.0],
                        [upright * 0.4, 77.0],
                    )
                    .down(width * 0.5, bottom, FULL);
                self.swell(lower, [End::Joined; 2], &[2.0, upright * 0.8, level]);
            }
            _ => self.nine(Drawing::modern_six),
        }
    }

    fn modern_six(&mut self) {
        let width = self.width;
        let Pen { upright, level, .. } = self.pen;
        let bottom = BOTTOM - level / 2.0;
        let crown = 43.7 + upright * 0.01;
        let back = Path::from(width * 0.925, 1.0)
            .curve(
                [width * 0.5, 2.5],
                [upright / 2.0, 24.0],
                [upright / 2.0, 60.0],
            )
            .down(width * 0.5, bottom, FULL);
        self.swell(back, [End::Free, End::Joined], &[3.6, upright, level]);
        let bowl = Path::from(width * 0.5, bottom)
            .over(width - upright / 2.0, 69.0, FULL)
            .down(width * 0.55, crown, FULL)
            .curve(
                [width * 0.42, crown],
                [upright - 0.5, 51.0],
                [upright - 1.0, 62.0],
            );
        self.swell(
            bowl,
            [End::Joined; 2],
            &[level, upright, upright * 0.42, 1.5],
        );
    }

    fn rails(&mut self, character: char) {
        let half = |x: f32, top: f32, side: f32, bottom: f32| {
            Path::from(x, top)
                .over(side, (top + bottom) / 2.0, FULL)
                .down(x, bottom, FULL)
        };
        let ring = |[left, right]: [f32; 2], [top, bottom]: [f32; 2]| {
            let (x, y) = ((left + right) / 2.0, (top + bottom) / 2.0);
            Path::from(x, top)
                .over(right, y, FULL)
                .down(x, bottom, FULL)
                .over(left, y, FULL)
                .down(x, top, FULL)
        };
        let line = |from: Point, to: Point| {
            let ([along, down], _) = toward(from, to);
            let cap = [along * RAIL / 2.0, down * RAIL / 2.0];
            Path::from(from[0] - cap[0], from[1] - cap[1]).line(to[0] + cap[0], to[1] + cap[1])
        };
        let paths = match character {
            '0' => vec![
                half(31.0, 0.8, 68.6, 100.4),
                ring([1.9, 59.9], [8.5, 92.9]),
                half(31.0, 15.5, 10.5, 86.0),
            ],
            '1' => vec![
                line([1.9, 21.0], [21.6, 8.2]),
                line([1.9, 30.2], [21.6, 17.4]),
                line([29.1, 2.4], [29.1, 98.1]),
                line([37.7, 2.4], [37.7, 98.1]),
            ],
            '2' => vec![
                Path::from(27.0, 0.8)
                    .over(59.8, 28.0, FULL)
                    .curve([59.8, 40.0], [54.0, 48.0], [47.0, 55.0])
                    .line(18.0, 85.0),
                Path::from(1.9, 31.5)
                    .curve([2.5, 16.0], [12.0, 8.5], [27.0, 8.5])
                    .over(50.4, 28.0, FULL)
                    .curve([50.4, 37.0], [46.0, 43.0], [40.5, 49.0])
                    .line(1.0, 91.8),
                Path::from(10.8, 31.5).curve([11.5, 21.0], [18.0, 15.5], [27.5, 15.5]),
                line([2.0, 90.8], [62.5, 90.8]),
                line([2.0, 98.2], [62.5, 98.2]),
            ],
            '3' => vec![
                Path::from(29.0, 0.8).over(61.5, 25.5, FULL).curve(
                    [61.5, 37.0],
                    [55.0, 45.0],
                    [45.0, 48.0],
                ),
                Path::from(3.8, 28.5)
                    .curve([5.0, 15.0], [15.0, 8.5], [29.0, 8.5])
                    .over(52.0, 26.5, FULL)
                    .down(33.0, 44.6, FULL)
                    .line(23.0, 44.6),
                Path::from(12.3, 28.5).curve([13.5, 20.0], [20.0, 15.5], [30.0, 15.5]),
                Path::from(45.0, 48.0)
                    .curve([57.0, 50.0], [65.0, 60.0], [65.0, 73.0])
                    .down(29.5, 100.2, FULL),
                Path::from(23.0, 52.6)
                    .line(33.0, 52.6)
                    .over(56.0, 72.5, FULL)
                    .down(29.5, 92.9, FULL)
                    .curve([14.0, 92.9], [2.5, 86.0], [1.9, 72.0]),
                Path::from(10.5, 72.0).curve([11.5, 80.0], [18.0, 86.0], [30.5, 86.0]),
            ],
            '4' => vec![
                line([43.3, 2.5], [2.0, 71.2]),
                line([2.0, 71.2], [44.9, 71.2]),
                line([43.3, 17.8], [15.8, 64.2]),
                line([2.0, 79.5], [44.9, 79.5]),
                line([51.3, 2.4], [51.3, 98.1]),
                line([59.9, 2.4], [59.9, 71.2]),
                line([59.9, 71.2], [72.7, 71.2]),
                line([59.9, 79.5], [72.7, 79.5]),
                line([59.9, 79.5], [59.9, 98.1]),
            ],
            '5' => vec![
                line([7.0, 3.0], [2.0, 55.2]),
                line([15.5, 3.0], [10.5, 55.2]),
                line([15.5, 3.0], [59.3, 3.0]),
                line([22.8, 10.5], [59.3, 10.5]),
                Path::from(10.4, 55.5)
                    .curve([14.0, 47.0], [21.0, 42.7], [30.5, 42.7])
                    .over(55.0, 67.8, CIRCLE)
                    .down(30.5, 92.9, CIRCLE)
                    .curve([14.0, 92.9], [2.5, 86.0], [1.9, 71.5]),
                half(29.0, 35.3, 63.7, 100.2),
                Path::from(10.5, 71.5).curve([11.5, 80.0], [18.0, 86.0], [29.5, 86.0]),
            ],
            '6' => vec![
                Path::from(31.0, 0.8).curve([49.0, 0.8], [61.0, 9.0], [63.6, 26.0]),
                Path::from(54.5, 26.0)
                    .curve([52.0, 14.0], [44.0, 8.5], [31.5, 8.5])
                    .over(1.5, 56.5, FULL),
                Path::from(31.5, 15.5).curve([18.0, 15.5], [8.5, 26.0], [8.5, 46.5]),
                half(31.0, 35.3, 66.2, 100.2),
                ring([5.4, 57.9], [42.7, 92.7]),
                half(31.5, 49.7, 13.6, 85.7),
            ],
            '7' => vec![
                line([2.0, 3.0], [60.5, 3.0]),
                line([2.0, 10.8], [49.2, 10.8]),
                line([60.5, 3.0], [13.6, 98.3]),
                line([60.5, 21.5], [22.7, 98.3]),
            ],
            '8' => vec![
                Path::from(28.0, 0.5).over(61.5, 26.5, FULL).curve(
                    [61.5, 37.0],
                    [54.0, 45.5],
                    [43.5, 48.5],
                ),
                ring([3.9, 53.0], [7.8, 47.0]),
                half(29.0, 14.7, 12.6, 40.0),
                Path::from(43.5, 48.5)
                    .curve([56.0, 50.5], [64.6, 60.0], [64.6, 73.0])
                    .down(28.0, 100.2, FULL),
                ring([1.9, 56.0], [52.9, 92.8]),
                half(29.0, 60.0, 10.5, 86.0),
            ],
            '9' => vec![
                half(27.0, 0.8, 66.2, 100.2),
                ring([1.9, 54.5], [8.4, 58.9]),
                Path::from(54.5, 33.6)
                    .curve([57.5, 40.0], [57.5, 45.0], [57.5, 52.0])
                    .curve([57.5, 78.0], [47.0, 92.8], [28.0, 92.8])
                    .curve([14.0, 92.8], [5.0, 86.0], [2.5, 74.0]),
                half(28.5, 15.6, 10.2, 51.7),
                Path::from(27.0, 65.9).curve([38.0, 65.9], [46.0, 62.5], [52.5, 55.5]),
                Path::from(11.5, 74.0).curve([14.0, 81.5], [19.0, 85.7], [28.5, 85.7]),
            ],
            _ => [25.0, 75.0]
                .into_iter()
                .flat_map(|y| {
                    [
                        ring([1.9, 11.7], [y - 4.9, y + 4.9]),
                        half(6.0, y - 11.0, 18.0, y + 11.0),
                    ]
                })
                .collect(),
        };
        for path in paths {
            let end = if path.0[0] == path.last() {
                End::Joined
            } else {
                End::Free
            };
            self.stroke(path, [end; 2]);
        }
    }
}

fn balance([thin, regular, heavy]: Masters, weight: f32) -> f32 {
    let [lightest, middle, heaviest] = MASTER_WEIGHTS;
    if weight < middle {
        thin + (regular - thin) * (weight - lightest) / (middle - lightest)
    } else {
        regular + (heavy - regular) * (weight - middle) / (heaviest - middle)
    }
}

const PLAIN_WIDTHS: [Masters; 11] = [
    [70.0, 73.5, 89.5],
    [30.5, 39.0, 54.5],
    [64.0, 66.5, 81.0],
    [65.5, 70.0, 85.0],
    [71.5, 76.5, 89.0],
    [65.5, 69.5, 82.0],
    [69.0, 73.5, 87.0],
    [63.0, 66.0, 77.0],
    [68.5, 72.5, 86.5],
    [69.0, 73.5, 87.0],
    [6.5, 16.0, 29.0],
];
const SLAB_WIDTHS: [Masters; 11] = [
    [62.5, 73.5, 89.5],
    [38.5, 47.5, 61.0],
    [56.0, 64.5, 76.5],
    [58.5, 68.0, 82.5],
    [67.0, 74.5, 85.5],
    [61.5, 68.5, 79.0],
    [63.0, 72.0, 85.5],
    [55.0, 62.5, 74.0],
    [62.0, 72.0, 86.5],
    [63.0, 72.0, 85.5],
    [7.0, 16.0, 29.0],
];
const SERIF_WIDTHS: [Masters; 11] = [
    [52.0, 69.5, 96.5],
    [24.0, 39.0, 61.5],
    [44.5, 56.0, 73.0],
    [48.5, 59.5, 77.0],
    [62.0, 71.0, 85.0],
    [48.5, 59.5, 76.5],
    [50.5, 66.5, 90.5],
    [50.0, 57.0, 67.5],
    [52.5, 66.0, 86.0],
    [50.5, 66.5, 90.5],
    [4.5, 16.0, 32.5],
];
const RAIL_WIDTHS: [f32; 11] = [
    70.5, 39.5, 64.5, 67.0, 74.6, 65.6, 68.1, 62.5, 66.5, 68.1, 19.9,
];

pub fn numeral(character: char, typeface: ClockTypeface, weight: f32, stretch: f32) -> Numeral {
    let (cap, bottom_edge) = (CAP * stretch, CAP * stretch + OVERSHOOT);
    let place = character.to_digit(10).map_or(10, |digit| digit as usize);
    let lightest = match typeface {
        ClockTypeface::Serif | ClockTypeface::Slab => LIGHTEST_WITH_SERIFS,
        _ => LIGHTEST,
    };
    let weight = lightest + (HEAVIEST - lightest) * weight / CLOCK_WEIGHTS.end();
    let master = |masters: Masters| balance(masters, weight);
    let [upright, level, bar] = match typeface {
        ClockTypeface::Serif => [[-1.0, 14.0, 36.0], [1.1, 3.0, 6.2], [0.8, 11.0, 26.4]],
        ClockTypeface::Slab => [[2.0, 12.6, 29.8], [4.0, 9.0, 15.6], [2.5, 11.0, 22.8]],
        ClockTypeface::Rail => [[RAIL; 3]; 3],
        _ => [[2.8, 12.4, 29.8], [2.7, 11.0, 23.0], [2.7, 11.0, 22.3]],
    }
    .map(master);
    let corner = match typeface {
        ClockTypeface::Rounded | ClockTypeface::Rail => 1.0,
        ClockTypeface::Soft => 0.33,
        _ => 0.22,
    };
    let width = match typeface {
        ClockTypeface::Serif => master(SERIF_WIDTHS[place]),
        ClockTypeface::Slab => master(SLAB_WIDTHS[place]),
        ClockTypeface::Rail => RAIL_WIDTHS[place],
        ClockTypeface::Rounded => master(PLAIN_WIDTHS[place]) * 0.98,
        _ => master(PLAIN_WIDTHS[place]),
    };
    let mut drawing = Drawing {
        stretch,
        width,
        pen: Pen {
            upright,
            level,
            bar,
            corner,
            gap: master([6.6, 5.8, 5.6]),
        },
        typeface,
        ink: Vec::new(),
    };
    match (character, typeface) {
        (_, ClockTypeface::Rail) => drawing.rails(character),
        (':', _) => {
            let spread = master(match typeface {
                ClockTypeface::Serif => [30.0, 25.0, 19.2],
                ClockTypeface::Slab => [28.0, 25.4, 22.5],
                _ => [31.4, 26.9, 22.5],
            });
            for y in [cap / 2.0 - spread * stretch, cap / 2.0 + spread * stretch] {
                drawing.dot([width / 2.0, y], width / 2.0);
            }
        }
        (_, ClockTypeface::Serif) => drawing.modern(character),
        _ => drawing.plain(character),
    }
    let tightness = master([1.15, 1.1, 0.75]);
    Numeral {
        width,
        sides: sides(character, typeface).map(|side| side * tightness),
        ink: drawing
            .ink
            .into_iter()
            .map(|outline| {
                let settled = |y: f32| match typeface {
                    ClockTypeface::Rounded => 3.0 + y * (1.0 - 3.0 / cap),
                    _ => y,
                };
                let within =
                    |[x, y]: Point| [x.clamp(0.0, width), settled(y).clamp(TOP, bottom_edge)];
                outline.into_iter().map(within).collect()
            })
            .collect(),
    }
}

fn sides(character: char, typeface: ClockTypeface) -> [f32; 2] {
    match (character, typeface) {
        ('1', ClockTypeface::Slab) => [4.0, 1.0],
        ('1', ClockTypeface::Serif) => [4.0, 3.2],
        ('1', _) => [2.5, 8.5],
        ('4', _) => [2.5, 2.5],
        ('7', _) => [4.0, 2.8],
        (_, ClockTypeface::Rail) => [6.5, 6.0],
        _ => [4.8, 4.8],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_numeral_plain_and_stretched() -> impl Iterator<Item = (char, f32)> {
        let stretched = |character| [1.0, 1.7, 2.5].map(|stretch| (character, stretch));
        "0123456789:".chars().flat_map(stretched)
    }

    #[test]
    fn every_numeral_is_drawn_inside_its_box_at_every_weight() {
        for typeface in ClockTypeface::ALL {
            for weight in [1.0, 300.0, 400.0, 700.0, 1000.0] {
                for (character, stretch) in every_numeral_plain_and_stretched() {
                    let stretch = if typeface.stretches() { stretch } else { 1.0 };
                    let numeral = numeral(character, typeface, weight, stretch);
                    let points: Vec<Point> = numeral.ink.into_iter().flatten().collect();
                    let reach = |axis: usize| {
                        let along = points.iter().map(|point| point[axis]);
                        assert!(
                            along.clone().all(f32::is_finite),
                            "{character} {typeface:?}"
                        );
                        along.clone().fold(f32::MIN, f32::max) - along.fold(f32::MAX, f32::min)
                    };
                    assert!(reach(0) > numeral.width * 0.9, "{character} {typeface:?}");
                    let least = if character == ':' { 45.0 } else { 96.0 };
                    let height = CAP * stretch + 2.0 * OVERSHOOT;
                    assert!(
                        reach(1) > least * stretch,
                        "{character} {typeface:?} {stretch}"
                    );
                    assert!(
                        reach(1) < height + 0.01,
                        "{character} {typeface:?} {stretch}"
                    );
                }
            }
        }
    }
}
