use crate::rain::Rain;
use crate::snow::{BURIED, Drift, Snow};

const STEPS_PER_PIXEL: f32 = 8.0;
const SOLID_FROM: f32 = 1.5;
const PARTS: f32 = 256.0;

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
            self.say(drift.ledge.id, &mut tell);
        }
        self.keep(|id| snow.is_some_and(|snow| snow.holds(id)), tell);
    }

    pub fn tell_drops(&mut self, rain: Option<&Rain>, mut tell: impl FnMut(u32, Option<&[u8]>)) {
        for window in rain.into_iter().flat_map(Rain::windows) {
            self.cells.clear();
            let parts = rain
                .into_iter()
                .flat_map(|rain| rain.over(window))
                .flatten();
            self.cells
                .extend(parts.flat_map(|part| ((part * PARTS).round() as i32).to_ne_bytes()));
            self.say(window.id, |id, drops| tell(id, Some(drops)));
        }
        let rained_on = |id| rain.is_some_and(|rain| rain.windows().any(|window| window.id == id));
        self.keep(rained_on, |id, _| tell(id, None));
    }

    fn say(&mut self, id: u32, mut tell: impl FnMut(u32, &[u8])) {
        match self.told.iter_mut().find(|(told, _)| *told == id) {
            Some((_, cells)) if *cells == self.cells => return,
            Some((_, cells)) => cells.clone_from(&self.cells),
            None => self.told.push((id, self.cells.clone())),
        }
        tell(id, &self.cells);
    }

    fn keep(&mut self, holds: impl Fn(u32) -> bool, mut tell: impl FnMut(u32, &[u8])) {
        self.told.retain(|(id, _)| {
            let kept = holds(*id);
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
    use config::{Rain as RainOptions, RainWeather, Snow as Options};

    use super::*;
    use crate::snow::Ledge;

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

    #[test]
    fn a_window_is_told_it_rains_on_it_before_its_first_drop_and_when_the_option_goes() {
        let options = RainOptions {
            weather: RainWeather::Downpour,
            amount: 1.0,
            over_windows: true,
            ..RainOptions::default()
        };
        let mut rain = Rain::new([1280.0, 800.0], &options, 5);
        rain.follow(&options, 1, [WINDOW].into_iter(), 0.0);
        let mut drops = Piles::default();
        let mut told = Vec::new();
        drops.tell_drops(Some(&rain), |id, bytes| {
            told.push((id, bytes.map(<[u8]>::len)))
        });
        assert_eq!(told, [(7, Some(0))]);
        rain.step(&options, 20.0);
        told.clear();
        drops.tell_drops(Some(&rain), |id, bytes| {
            told.push((id, bytes.map(<[u8]>::len)))
        });
        let [(7, Some(bytes))] = told[..] else {
            panic!("{told:?}");
        };
        assert!(bytes > 0 && bytes % 24 == 0 && bytes < 4000);
        told.clear();
        drops.tell_drops(None, |id, bytes| told.push((id, bytes.map(<[u8]>::len))));
        assert_eq!(told, [(7, None)]);
    }
}
