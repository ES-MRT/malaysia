use malaysia_snow::{BURIED, Drift, Snow};

const STEPS_PER_PIXEL: f32 = 8.0;
const SOLID_FROM: f32 = 1.5;

#[derive(Default)]
pub struct Piles {
    told: Vec<(u32, Vec<u8>)>,
    cells: Vec<u8>,
}

impl Piles {
    pub fn tell(&mut self, snow: Option<&Snow>, mut tell: impl FnMut(u32, &[u8])) {
        for drift in snow.map_or(&[][..], Snow::drifts) {
            if drift.floor {
                continue;
            }
            self.cells.clear();
            self.cells
                .extend((0..drift.heights.len()).flat_map(|index| cell(drift, index)));
            let id = drift.ledge.id;
            match self.told.iter_mut().find(|(told, _)| *told == id) {
                Some((_, cells)) if *cells == self.cells => continue,
                Some((_, cells)) => cells.clone_from(&self.cells),
                None => self.told.push((id, self.cells.clone())),
            }
            tell(id, &self.cells);
        }
        self.told.retain(|(id, _)| {
            let kept = snow.is_some_and(|snow| snow.holds(*id));
            if !kept {
                tell(*id, &[]);
            }
            kept
        });
    }

    pub fn clear(&mut self) {
        self.told.clear();
    }
}

fn cell(drift: &Drift, index: usize) -> [u8; 2] {
    let reach = (drift.surface(index) + BURIED) * STEPS_PER_PIXEL;
    let solid = drift.heights[index] / SOLID_FROM * 255.0;
    match reach > 0.0 {
        true => [reach as u8, solid as u8],
        false => [0; 2],
    }
}

#[cfg(test)]
mod tests {
    use malaysia_config::Snow as Options;
    use malaysia_snow::Ledge;

    use super::*;

    const WINDOW: Ledge = Ledge {
        id: 7,
        left: 100.0,
        top: 200.0,
        width: 600.0,
        height: 400.0,
    };

    fn told(piles: &mut Piles, snow: Option<&Snow>) -> Vec<(u32, usize)> {
        let mut told = Vec::new();
        piles.tell(snow, |id, cells| told.push((id, cells.len())));
        told
    }

    #[test]
    fn a_pile_is_told_once_kept_while_out_of_sight_and_taken_away_when_its_window_goes() {
        let mut snow = Snow::new([1280.0, 800.0], &Options::default(), 1.0, 5);
        let mut piles = Piles::default();
        snow.follow(1, [WINDOW].into_iter());
        assert_eq!(told(&mut piles, Some(&snow)), [(7, 400)]);
        assert_eq!(told(&mut piles, Some(&snow)), []);
        snow.follow(2, std::iter::empty());
        assert_eq!(told(&mut piles, Some(&snow)), []);
        snow.follow(1, [WINDOW].into_iter());
        assert_eq!(told(&mut piles, Some(&snow)), []);
        snow.follow(1, std::iter::empty());
        assert_eq!(told(&mut piles, Some(&snow)), [(7, 0)]);
        snow.follow(1, [WINDOW].into_iter());
        assert_eq!(told(&mut piles, Some(&snow)), [(7, 400)]);
        assert_eq!(told(&mut piles, None), [(7, 0)]);
    }
}
