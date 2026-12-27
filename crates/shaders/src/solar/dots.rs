pub const TILE: usize = 64;
const TIGHTEST: f32 = 4.5;
const FARTHEST: isize = 6;

#[derive(Clone)]
struct Cells {
    is_on: Vec<bool>,
    crowding: Vec<f32>,
}

impl Cells {
    fn set(&mut self, cell: usize, on: bool) {
        let side = TILE as isize;
        self.is_on[cell] = on;
        for y in -FARTHEST..=FARTHEST {
            for x in -FARTHEST..=FARTHEST {
                let weight = (-((x * x + y * y) as f32) / TIGHTEST).exp();
                let column = (cell as isize % side + x).rem_euclid(side);
                let row = (cell as isize / side + y).rem_euclid(side);
                self.crowding[(row * side + column) as usize] += if on { weight } else { -weight };
            }
        }
    }

    fn extreme(&self, on: bool) -> usize {
        let mut best = (0, f32::NEG_INFINITY);
        for (cell, crowding) in self.crowding.iter().enumerate() {
            let crowded = if on { *crowding } else { -crowding };
            if self.is_on[cell] == on && crowded > best.1 {
                best = (cell, crowded);
            }
        }
        best.0
    }
}

pub fn evenly_spread() -> Vec<u8> {
    let count = TILE * TILE;
    let mut cells = Cells {
        is_on: vec![false; count],
        crowding: vec![0.0; count],
    };
    let first = count / 10;
    let mut seed = 7_u32;
    let mut placed = 0;
    while placed < first {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let cell = (seed >> 8) as usize % count;
        if !cells.is_on[cell] {
            cells.set(cell, true);
            placed += 1;
        }
    }
    for _ in 0..count {
        let cluster = cells.extreme(true);
        cells.set(cluster, false);
        let void = cells.extreme(false);
        cells.set(void, true);
        if void == cluster {
            break;
        }
    }
    let shade = |rank: usize| (rank * 256 / count) as u8;
    let mut shades = vec![0; count];
    let start = cells.clone();
    for rank in (0..first).rev() {
        let cluster = cells.extreme(true);
        cells.set(cluster, false);
        shades[cluster] = shade(rank);
    }
    cells = start;
    for rank in first..count {
        let void = cells.extreme(false);
        cells.set(void, true);
        shades[void] = shade(rank);
    }
    shades
}

#[cfg(test)]
mod tests {
    use super::{TILE, evenly_spread};

    #[test]
    fn every_shade_appears_as_often_as_the_others_and_any_part_of_the_tile_holds_them_evenly() {
        let shades = evenly_spread();
        let mut found = [0; 256];
        for shade in &shades {
            found[usize::from(*shade)] += 1;
        }
        assert!(found.iter().all(|count| *count == TILE * TILE / 256));
        for corner in
            (0..TILE * TILE).filter(|at| at.is_multiple_of(16) && (at / TILE).is_multiple_of(16))
        {
            let lit = (0..256)
                .filter(|at| shades[corner + at % 16 + at / 16 * TILE] < 128)
                .count();
            assert!((118..=138).contains(&lit), "{lit} of 256 dots are lit");
        }
    }
}
