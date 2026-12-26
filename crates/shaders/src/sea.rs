use std::array::from_fn;
use std::f32::consts::TAU;

use config::Sea as Options;

use crate::draw::{Halved, LIGHT, Painter, Pass, encode, refill};
use crate::ink::linear;
use crate::overlay::Above;

const CODE: &str = concat!(include_str!("common.wgsl"), include_str!("sea.wgsl"));
const WAVES: usize = 48;
const FRAME_VALUES: usize = 12 + 4 * 2 * WAVES;
const PERIOD: f32 = 600.0;
const GRAVITY: f32 = 9.81;
const TILES: [Tile; 2] = [
    Tile {
        metres: 7.3,
        texels: 512,
        shortest: 0.16,
    },
    Tile {
        metres: 61.0,
        texels: 256,
        shortest: 4.0,
    },
];
const LONGEST: f32 = 0.7;
const HEADING: f32 = 1.2;
const SPREAD: f32 = 2.6;
const STEEPNESS: f32 = 0.034;
const SMOOTHED: f32 = 0.92;
const SMOOTHED_BELOW: [f32; 2] = [0.15, 5.0];

struct Tile {
    metres: f32,
    texels: u32,
    shortest: f32,
}

pub struct Water {
    size: (u32, u32),
    pub wallpaper: Halved,
    swell: [(Pass, Halved); 2],
    gathered: (Pass, Halved),
    drawn: wgpu::BindGroup,
    turn: f32,
}

pub struct Sea {
    painter: Painter,
    pub options: Options,
    drawn: Option<(wgpu::RenderPipeline, wgpu::TextureFormat)>,
}

impl Sea {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, options: &Options) -> Sea {
        let edges = wgpu::AddressMode::Repeat;
        Sea {
            painter: Painter::new(device, queue, CODE, FRAME_VALUES, edges),
            options: options.clone(),
            drawn: None,
        }
    }

    pub fn formatted(&self) -> bool {
        self.drawn.is_some()
    }

    pub fn set_format(&mut self, format: wgpu::TextureFormat) {
        if self
            .drawn
            .as_ref()
            .is_none_or(|(_, drawn)| *drawn != format)
        {
            self.drawn = Some((self.painter.pipeline("sea", &[format]), format));
        }
    }

    pub fn fit(&self, above: &mut Above, size: (u32, u32), shown: (u32, u32)) {
        let Some((_, format)) = &self.drawn else {
            return;
        };
        if above.sea.as_ref().is_some_and(|sea| sea.size == size) {
            return;
        }
        let painter = &self.painter;
        let wallpaper = painter.halved(shown, *format);
        let pass = |fragment, tile: &Tile, source: &wgpu::TextureView| {
            let made = painter.halved((tile.texels, tile.texels), LIGHT);
            let pass = Pass {
                pipeline: painter.pipeline(fragment, &[LIGHT]),
                sources: painter.bound([source; 4]),
                target: made.whole.clone(),
            };
            (pass, made)
        };
        let [near, far] = &TILES;
        let ripples = pass("ripples", near, &wallpaper.every);
        let swell = pass("swell", far, &wallpaper.every);
        let gathered = pass("gather", near, &ripples.1.every);
        above.sea = Some(Water {
            size,
            drawn: painter.bound([
                &wallpaper.every,
                &ripples.1.every,
                &swell.1.every,
                &gathered.1.every,
            ]),
            wallpaper,
            swell: [ripples, swell],
            gathered,
            turn: 0.0,
        });
    }

    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        above: &mut Above,
        delta: f32,
    ) {
        let (Some((pipeline, _)), Some(water)) = (&self.drawn, &mut above.sea) else {
            return;
        };
        water.turn = (water.turn + delta / PERIOD).fract();
        self.painter
            .write(frame_values(&self.options, water.size, water.turn));
        water.wallpaper.refill(encoder);
        for (pass, made) in water.swell.iter().chain([&water.gathered]) {
            refill(encoder, pass);
            made.refill(encoder);
        }
        encode(encoder, view, pipeline, &water.drawn);
    }
}

fn scattered(index: usize, step: f32) -> f32 {
    (index as f32 * step).fract()
}

fn wave(tile: &Tile, index: usize, clarity: f32, turn: f32) -> [f32; 4] {
    let part = index as f32 / (WAVES - 1) as f32;
    let length = tile.metres * LONGEST * (tile.shortest / tile.metres / LONGEST).powf(part);
    let heading = HEADING + (scattered(index + 1, 0.618_034) - 0.5) * SPREAD;
    let cycles = tile.metres / length;
    let mut across = (cycles * heading.cos()).round();
    let down = (cycles * heading.sin()).round();
    if across == 0.0 && down == 0.0 {
        across = 1.0;
    }
    let length = tile.metres / across.hypot(down);
    let [from, to] = SMOOTHED_BELOW;
    let long = ((length - from) / (to - from)).clamp(0.0, 1.0);
    let kept = 1.0 - clarity * SMOOTHED * (1.0 - long * long * (3.0 - 2.0 * long));
    let slope = STEEPNESS * (0.7 + 0.6 * scattered(index + 1, 0.754_877_7)) * kept;
    let turns = ((GRAVITY * TAU / length).sqrt() * PERIOD / TAU).round();
    let phase = (scattered(index + 1, 0.569_840_3) - turns * turn).rem_euclid(1.0);
    [across, down, slope, phase]
}

fn frame_values(options: &Options, size: (u32, u32), turn: f32) -> [f32; FRAME_VALUES] {
    let [red, green, blue] = options.water.map(linear);
    let look = [
        size.0 as f32,
        size.1 as f32,
        options.horizon,
        options.clarity,
        red,
        green,
        blue,
        0.0,
        TILES[0].metres,
        TILES[1].metres,
        TILES[0].texels as f32,
        TILES[1].texels as f32,
    ];
    let waves: [[f32; 4]; 2 * WAVES] = from_fn(|index| {
        let tile = &TILES[index / WAVES];
        wave(tile, index % WAVES, options.clarity, turn)
    });
    from_fn(|value| match value.checked_sub(look.len()) {
        Some(value) => waves.as_flattened()[value],
        None => look[value],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::assert_draws;

    #[test]
    fn the_sea_shader_compiles_and_its_frame_is_as_large_as_the_values_written() {
        assert_draws(CODE, FRAME_VALUES);
    }

    #[test]
    fn every_wave_meets_itself_at_the_edge_of_its_tile_and_when_time_starts_again() {
        for tile in &TILES {
            for index in 0..WAVES {
                let [across, down, slope, start] = wave(tile, index, 0.6, 0.0);
                let [.., end] = wave(tile, index, 0.6, 1.0);
                assert_eq!([across.fract(), down.fract()], [0.0; 2]);
                assert!(across != 0.0 || down != 0.0);
                assert!(slope > 0.0);
                let apart = (start - end).abs();
                assert!(apart.min(1.0 - apart) < 1e-3, "{index}: {start} {end}");
            }
        }
    }
}
