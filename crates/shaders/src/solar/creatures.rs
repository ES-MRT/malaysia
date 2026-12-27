use std::f64::consts::{PI, TAU};

use super::math::eased;
use super::signals::{Drifter, Living, with};
use super::universe::Universe;

const ANT: f64 = 20.0;
const FIRST_SPECIES: f64 = 40.0;
const ANIMALS: usize = 80;
const SPECIES_COUNT: usize = 90;
const FIRST_FLYING: usize = 70;
const FLYING: usize = 9;
const GUESTS: usize = 33;
const GROUP: usize = 11;
const FALLERS: usize = 5;
const MOST_COPIES: usize = 4;
const ENTRIES: usize = 8;
const EXITS: usize = 4;
const THROUGH_YOU: usize = 2;
const MELTING: usize = 3;
const VISIT_SECONDS: f64 = 8.5;
const FIRST_VISIT: f64 = 82.0;
pub const MOST_LIVING: usize = 12;

type Species = ([u8; 3], u8, u8);

#[rustfmt::skip]
const SPECIES: [Species; SPECIES_COUNT] = [
    ([74, 111, 181], 0, 6),
    ([43, 47, 69], 3, 0),
    ([111, 149, 200], 0, 0),
    ([127, 147, 168], 0, 0),
    ([138, 143, 134], 0, 0),
    ([58, 79, 134], 0, 1),
    ([240, 165, 58], 4, 4),
    ([154, 166, 180], 0, 0),
    ([255, 122, 34], 3, 0),
    ([216, 85, 63], 4, 3),
    ([232, 143, 160], 4, 6),
    ([216, 111, 192], 0, 3),
    ([226, 83, 44], 0, 2),
    ([200, 50, 42], 0, 6),
    ([242, 134, 60], 4, 4),
    ([79, 154, 92], 2, 1),
    ([143, 163, 184], 4, 6),
    ([138, 131, 120], 0, 0),
    ([168, 115, 90], 0, 0),
    ([107, 95, 168], 4, 1),
    ([57, 64, 92], 0, 2),
    ([122, 74, 38], 0, 0),
    ([168, 122, 72], 4, 4),
    ([34, 168, 132], 0, 0),
    ([255, 127, 156], 0, 4),
    ([60, 184, 74], 0, 0),
    ([106, 86, 72], 0, 2),
    ([200, 80, 42], 0, 2),
    ([90, 138, 94], 0, 0),
    ([48, 50, 74], 0, 4),
    ([185, 196, 220], 0, 0),
    ([169, 182, 204], 0, 0),
    ([217, 160, 70], 0, 2),
    ([240, 138, 44], 1, 2),
    ([125, 132, 148], 0, 2),
    ([224, 154, 80], 1, 2),
    ([234, 106, 38], 0, 2),
    ([138, 86, 48], 0, 2),
    ([139, 147, 173], 0, 2),
    ([232, 179, 80], 2, 2),
    ([141, 139, 144], 0, 2),
    ([148, 112, 138], 0, 2),
    ([143, 79, 42], 0, 2),
    ([213, 216, 226], 1, 2),
    ([176, 112, 60], 0, 2),
    ([106, 61, 42], 0, 2),
    ([210, 162, 98], 0, 2),
    ([154, 110, 76], 0, 2),
    ([141, 147, 160], 0, 4),
    ([110, 90, 74], 0, 2),
    ([176, 138, 108], 1, 2),
    ([185, 147, 122], 0, 2),
    ([156, 143, 138], 0, 2),
    ([200, 100, 44], 0, 4),
    ([91, 68, 96], 0, 1),
    ([69, 69, 82], 0, 2),
    ([176, 134, 86], 0, 2),
    ([127, 98, 72], 4, 2),
    ([216, 219, 224], 3, 2),
    ([199, 156, 100], 0, 4),
    ([122, 82, 56], 0, 0),
    ([109, 79, 66], 0, 2),
    ([207, 194, 172], 0, 2),
    ([196, 176, 142], 2, 2),
    ([211, 156, 92], 0, 2),
    ([92, 122, 60], 4, 5),
    ([79, 174, 72], 1, 5),
    ([70, 192, 106], 1, 4),
    ([106, 168, 58], 1, 5),
    ([63, 181, 82], 4, 2),
    ([255, 159, 180], 4, 0),
    ([255, 138, 30], 5, 1),
    ([242, 182, 34], 1, 2),
    ([47, 166, 200], 0, 1),
    ([42, 143, 90], 0, 1),
    ([124, 200, 60], 0, 4),
    ([154, 184, 58], 0, 2),
    ([95, 64, 56], 4, 2),
    ([168, 112, 42], 0, 6),
    ([192, 138, 88], 1, 5),
    ([63, 160, 74], 0, 4),
    ([63, 154, 82], 8, 4),
    ([255, 194, 30], 6, 4),
    ([47, 128, 80], 8, 4),
    ([90, 154, 80], 8, 4),
    ([79, 154, 58], 8, 4),
    ([224, 86, 60], 4, 4),
    ([240, 68, 122], 7, 4),
    ([245, 138, 192], 7, 4),
    ([224, 102, 42], 0, 4),
];

#[derive(Default)]
pub struct Decks([Vec<usize>; 2]);

#[derive(Clone, Copy)]
struct Being {
    index: usize,
    tones: [f64; 3],
    beat: f64,
    facing: f64,
    roll: f64,
    rolling: f64,
}

#[derive(Clone, Copy)]
struct Guest {
    being: Being,
    lane: usize,
    across: f64,
    height: f64,
    size: f64,
    arrives: f64,
}

struct Faller {
    being: Being,
    arrives: f64,
    aside: f64,
}

struct Ant {
    x: f64,
    side: f64,
    turn: f64,
}

pub struct Rebirth {
    entry: usize,
    exit: usize,
    side: f64,
    guests: Vec<Guest>,
    fallers: Vec<Faller>,
    ant: Ant,
    pub galaxies: [[f64; 3]; 4],
}

fn entering(kind: usize, guest: &Guest, seconds: f64, side: f64) -> [f64; 3] {
    let Guest { across, height, .. } = *guest;
    let around = across * TAU;
    let centred = across * 2.0 - 1.0;
    let sways = 0.1 * (seconds + height * 6.0).sin();
    match kind {
        0 => {
            let angle = around + side * (0.22 + 0.1 * height) * seconds;
            let reach = 0.35 + 0.8 * height;
            [1.35 * reach * angle.cos(), 0.8 * reach * angle.sin(), 1.0]
        }
        1 => [
            centred * 1.5 + sways,
            1.5 - (0.32 + 0.14 * height) * seconds,
            1.0,
        ],
        2 => [
            centred * 1.5 + sways,
            (0.32 + 0.14 * height) * seconds - 1.5,
            1.0,
        ],
        3 => [
            side * ((0.46 + 0.14 * height) * seconds - 2.2),
            (height * 2.0 - 1.0) * 0.72 + 0.06 * (seconds * 4.0).sin().abs(),
            1.0,
        ],
        4 => {
            let reach = 1.9 * (1.0 - (-seconds * (0.16 + 0.14 * height)).exp());
            [
                1.2 * reach * around.cos(),
                0.15 + 0.8 * reach * around.sin(),
                0.3 + 0.8 * (seconds / 5.0).min(1.0),
            ]
        }
        5 => {
            let angle = around + side * 0.42 * seconds;
            [
                1.3 * angle.cos(),
                (height * 2.0 - 1.0) * 0.55 + 0.22 * angle.sin(),
                1.0 - 0.4 * angle.sin(),
            ]
        }
        6 => [
            centred * 1.3 + 0.12 * (seconds * 0.5 + height * 6.0).sin(),
            (height * 2.0 - 1.0) * 0.7 + 0.1 * (seconds * 0.4 + across * 6.0).cos(),
            1.0,
        ],
        _ => {
            let x = 0.45 * seconds - 1.95;
            let turn = x * 2.2 + (guest.lane % 2) as f64 * PI;
            [side * x, 0.55 * turn.sin(), 1.0 + 0.35 * turn.cos()]
        }
    }
}

fn leaving(kind: usize, [x, y, size]: [f64; 3], part: f64) -> [f64; 3] {
    match kind {
        0 => {
            let kept = 1.0 - 0.95 * part;
            [x * kept, y * kept, size * (1.0 - 0.8 * part * part)]
        }
        1 => [x, y + 2.6 * part * part, size],
        THROUGH_YOU => {
            let pushed = 1.0 + 2.4 * part;
            [x * pushed, y * pushed, size * (1.0 + 1.8 * part)]
        }
        _ => [x, y, size],
    }
}

fn drawn(
    being: &Being,
    direction: [f64; 3],
    seconds: f64,
    [size, distance]: [f64; 2],
    turned: f64,
) -> Living {
    let (_, coat, dance) = SPECIES[being.index];
    let facing = direction[0].atan2(direction[2]);
    let sway = 0.55 * (seconds * 0.4 + being.beat).sin();
    Living {
        drawn: Drifter {
            place: with(direction, FIRST_SPECIES + being.index as f64),
            turns: [
                being.facing - facing + sway,
                being.roll + being.rolling * (seconds - FIRST_VISIT) + turned,
                size,
                distance,
            ],
        },
        tones: with(being.tones, 0.0),
        dance: [f64::from(dance), being.beat, f64::from(coat), 0.0],
    }
}

impl Universe {
    fn draw_species(&mut self, plant: bool) -> usize {
        let deck = &mut self.memory.decks.0[usize::from(plant)];
        if deck.is_empty() {
            let kinds = if plant {
                ANIMALS..SPECIES_COUNT
            } else {
                0..ANIMALS
            };
            for index in kinds {
                deck.insert(self.chance.below(deck.len() + 1), index);
            }
        }
        deck.pop().unwrap_or_default()
    }

    fn being(&mut self, index: usize) -> Being {
        let chance = &mut self.chance;
        let shade = 0.9 + 0.2 * chance.part();
        Being {
            index,
            tones: SPECIES[index]
                .0
                .map(|part| (f64::from(part) / 255.0 * shade).min(1.0)),
            beat: chance.part() * 20.0,
            facing: if chance.part() < 0.5 { 0.0 } else { PI },
            roll: (chance.part() - 0.5) * 1.1,
            rolling: (chance.part() - 0.5) * 0.5,
        }
    }

    pub(super) fn deal_rebirth(&mut self) -> Rebirth {
        let entry = self.chance.other_than(ENTRIES, self.memory.entry);
        let exit = self.chance.other_than(EXITS, self.memory.exit);
        (self.memory.entry, self.memory.exit) = (entry, exit);
        let start = self.chance.part();
        let copies = match self.options.scenes {
            config::SolarScenes::MainDisplay => 1,
            _ => self.monitors.len().clamp(1, MOST_COPIES),
        };
        let mut guests = Vec::with_capacity(GUESTS * copies);
        for copy in 0..copies {
            let shifted = copy as f64 / copies as f64;
            for index in 0..GUESTS {
                let plant = self.chance.part() < 0.2;
                let species = self.draw_species(plant);
                let lane = index % GROUP;
                let number = index as f64;
                let wave = (index / GROUP) as f64;
                guests.push(Guest {
                    being: self.being(species),
                    lane,
                    across: (number * 0.7549 + start + shifted).fract(),
                    height: (number * 0.5698 + start * 7.0 + copy as f64 * 0.37).fract(),
                    size: 0.095 + 0.10 * self.chance.part().powf(1.4),
                    arrives: FIRST_VISIT - VISIT_SECONDS * 0.6
                        + (lane as f64 + shifted) * VISIT_SECONDS / GROUP as f64
                        + wave * VISIT_SECONDS,
                });
            }
        }
        let fallers = (0..FALLERS)
            .map(|index| {
                let species = if index == FALLERS - 1 {
                    FIRST_FLYING + self.chance.below(FLYING)
                } else {
                    self.draw_species(index == 0)
                };
                Faller {
                    being: self.being(species),
                    arrives: 98.0 + index as f64 * 1.5,
                    aside: 0.55 + (index % 2) as f64 * 0.4 + self.chance.part() * 0.35,
                }
            })
            .collect();
        Rebirth {
            entry,
            exit,
            side: self.chance.side(),
            guests,
            fallers,
            ant: Ant {
                x: self.chance.side() * (0.4 + 0.6 * self.chance.part()),
                side: self.chance.side(),
                turn: self.chance.part() * 6.0,
            },
            galaxies: std::array::from_fn(|index| {
                let number = index as f64;
                [
                    (number * 0.7549 + start).fract() * 1.9 - 0.35,
                    0.12 + (number * 0.5698 + start * 3.0).fract() * 0.75,
                    0.10 + 0.17 * self.chance.part(),
                ]
            }),
        }
    }

    pub(super) fn fill_with_life(&mut self, rebirth: &Rebirth, seconds: f64) {
        let mut living = std::mem::take(&mut self.living);
        living.clear();
        if seconds > 88.0 && seconds < 119.0 {
            living.push(self.falling_ant(&rebirth.ant, seconds));
        }
        for faller in &rebirth.fallers {
            let since = seconds - faller.arrives;
            if since > 0.0 && since < 11.0 {
                let part = (since / 11.0).powf(1.7);
                let start = [faller.aside, 1.45 - 0.24 * since];
                let (direction, distance) = self.falling(start, part, 0.6, faller.aside);
                let size = (0.085 * (1.0 - 0.85 * part) / distance).min(0.5);
                living.push(drawn(
                    &faller.being,
                    direction,
                    seconds,
                    [size, distance],
                    since * 0.35,
                ));
            }
        }
        if seconds < 100.0 {
            let guests = rebirth
                .guests
                .iter()
                .filter_map(|guest| self.visiting(rebirth, guest, seconds));
            living.extend(guests);
        }
        living.truncate(MOST_LIVING * self.monitors.len().max(1));
        self.living = living;
    }

    fn falling_ant(&self, ant: &Ant, seconds: f64) -> Living {
        let nears = eased(seconds, 88.0, 97.0);
        let part = ((seconds - 106.0) / 12.4).clamp(0.0, 1.0).powf(2.2);
        let start = [
            ant.x - (ant.x - 0.22) * nears,
            ant.side * 0.95 - (ant.side * 0.95 - 0.15) * nears,
        ];
        let (direction, distance) = self.falling(start, part, 0.5, 0.0);
        let facing = direction[0].atan2(direction[2]);
        Living {
            drawn: Drifter {
                place: with(direction, ANT),
                turns: [
                    0.5 - facing + ant.turn * (1.0 - nears) + 0.8 * (seconds * 0.5).sin(),
                    (seconds - 88.0) * 0.42 * ant.side,
                    (0.125 * nears * (1.0 - 0.85 * part) / distance).min(0.5),
                    distance,
                ],
            },
            tones: [0.0; 4],
            dance: [0.0; 4],
        }
    }

    fn visiting(&self, rebirth: &Rebirth, guest: &Guest, seconds: f64) -> Option<Living> {
        let since = seconds - guest.arrives;
        if !(0.0..=VISIT_SECONDS).contains(&since) {
            return None;
        }
        let leaves = eased(seconds, 94.0, 99.5);
        let entered = entering(rebirth.entry, guest, since, rebirth.side);
        let [x, y, scale] = leaving(rebirth.exit, entered, leaves);
        let lane = guest.lane as f64 * 0.12;
        let gone = if rebirth.exit == THROUGH_YOU {
            98.5
        } else {
            97.0
        };
        let size = guest.size
            * scale
            * eased(since, 0.0, 1.2)
            * (1.0 - eased(since, VISIT_SECONDS - 1.2, VISIT_SECONDS))
            * eased(seconds, 82.2 + lane, 84.0 + lane)
            * (1.0 - eased(seconds, gone, 99.6));
        if size <= 0.006 || x.abs() >= 2.3 || y.abs() >= 1.6 {
            return None;
        }
        let melted = if rebirth.exit == MELTING {
            17.0 * leaves
        } else {
            0.0
        };
        let distance = 4.0 + (0.195 - guest.size) * 95.0 + melted;
        Some(drawn(
            &guest.being,
            self.viewer.spread_way(x, y),
            seconds,
            [size.min(0.5), distance],
            0.0,
        ))
    }
}
