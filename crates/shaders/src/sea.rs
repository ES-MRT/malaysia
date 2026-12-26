use std::array::from_fn;
use std::f32::consts::{PI, TAU};

use config::{
    Behind, BlackHole as HoleOptions, HoleStands, Sea as Options, SeaSky, SeaWaves, SeaWeather,
};

use crate::black_hole::BlackHole;
use crate::draw::{Halved, LIGHT, Painter, Pass, encode, refill};
use crate::ink::linear;
use crate::overlay::Above;

const CODE: &str = concat!(
    include_str!("common.wgsl"),
    include_str!("sea.wgsl"),
    include_str!("sky.wgsl")
);
const WAVES: usize = 48;
const SWELLS: usize = 6;
const LOOK: usize = 32;
const FRAME_VALUES: usize = LOOK + 4 * SWELLS + 4 * 2 * WAVES;
const DAY: f32 = 86400.0;
const EYE: f32 = 3.2;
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
const CLEAR_AIR: f32 = 2600.0;
const RAINY_AIR: f32 = 380.0;
const SKY_EDGES: [f32; 2] = [0.12, 0.15];
const LOWEST_WAVES: f32 = 8.0;
const WAVES_GROW: f32 = 40.0;
const LOWEST_PULL: f32 = 12.0;
const PULL_GROWS: f32 = 48.0;
const SWELLS_HEAD: f32 = 0.15;
const DECK: f32 = 5.0;
const TSUNAMI_DECK: f32 = 9.0;
const TSUNAMIS: f32 = 10.0;
const TSUNAMI_STARTS: f32 = 0.55;
const TSUNAMI_FROM: f32 = 900.0;
const TSUNAMI_BEYOND: f32 = 160.0;
const TIDE_AT_ONE: f32 = 3.2238e06;
const BETWEEN_BOLTS: f32 = 9.0;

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
    skyless: wgpu::BindGroup,
    turn: f32,
    seconds: f32,
}

struct Drawn {
    format: wgpu::TextureFormat,
    sky: wgpu::RenderPipeline,
    calm: wgpu::RenderPipeline,
    ocean: wgpu::RenderPipeline,
}

pub struct Sea {
    painter: Painter,
    options: Options,
    hole: Option<BlackHole>,
    drawn: Option<Drawn>,
}

impl Sea {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        options: &Options,
        hole: &HoleOptions,
    ) -> Sea {
        let edges = wgpu::AddressMode::Repeat;
        let mut sea = Sea {
            painter: Painter::new(device, queue, CODE, FRAME_VALUES, edges),
            options: options.clone(),
            hole: None,
            drawn: None,
        };
        sea.show(options, hole);
        sea
    }

    pub fn show(&mut self, options: &Options, hole: &HoleOptions) {
        self.options.clone_from(options);
        if !options.black_hole {
            self.hole = None;
            return;
        }
        let painter = &self.painter;
        let shown = self
            .hole
            .get_or_insert_with(|| BlackHole::new(&painter.device, &painter.queue, hole));
        shown.options.clone_from(hole);
        if let Some(drawn) = &self.drawn {
            shown.set_format(drawn.format);
        }
    }

    pub fn formatted(&self) -> bool {
        self.drawn.is_some()
    }

    pub fn set_format(&mut self, format: wgpu::TextureFormat) {
        if self
            .drawn
            .as_ref()
            .is_none_or(|drawn| drawn.format != format)
        {
            let pipeline = |fragment| self.painter.pipeline(fragment, &[format]);
            self.drawn = Some(Drawn {
                format,
                sky: pipeline("sky"),
                calm: pipeline("sea"),
                ocean: pipeline("ocean"),
            });
        }
        if let Some(hole) = &mut self.hole {
            hole.set_format(format);
        }
    }

    pub fn fit(&self, above: &mut Above, size: (u32, u32)) {
        match &self.hole {
            Some(hole) => hole.fit(above, size),
            None => above.hole = None,
        }
        let Some(Drawn { format, .. }) = &self.drawn else {
            return;
        };
        if above.sea.as_ref().is_some_and(|sea| sea.size == size) {
            return;
        }
        let painter = &self.painter;
        let wallpaper = painter.halved(size, *format);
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
            skyless: painter.bound([&ripples.1.every; 4]),
            wallpaper,
            swell: [ripples, swell],
            gathered,
            turn: 0.0,
            seconds: 0.0,
        });
    }

    pub fn wallpaper(&self, above: &Above) -> Option<wgpu::TextureView> {
        match &self.hole {
            Some(_) => above.hole.as_ref().map(|hole| hole.wallpaper.whole.clone()),
            None => above.sea.as_ref().map(|sea| sea.wallpaper.whole.clone()),
        }
    }

    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        above: &mut Above,
        delta: f32,
    ) {
        let own_sky = match self.options.sky {
            SeaSky::Wallpaper => false,
            SeaSky::Natural => true,
            _ => self.hole.is_none(),
        };
        let sky = own_sky.then(|| self.wallpaper(above)).flatten();
        let (Some(drawn), Some(water)) = (&self.drawn, &mut above.sea) else {
            return;
        };
        water.turn = (water.turn + delta / PERIOD).fract();
        water.seconds = (water.seconds + delta) % DAY;
        let options = &self.options;
        let hour = match options.hour_fixed {
            true => options.hour,
            false => f32::from(config::local_minute().0) / 60.0,
        };
        let moment = Moment {
            hour,
            turn: water.turn,
            seconds: water.seconds,
        };
        let hole = self.hole.as_ref().map(|hole| HoleOptions {
            behind: match options.sky {
                SeaSky::Wallpaper | SeaSky::Natural => Behind::Wallpaper,
                SeaSky::Stars => Behind::Stars,
                SeaSky::Vortex => Behind::Vortex,
                SeaSky::Black => Behind::Black,
            },
            place: hole_place(options, hour),
            ..hole.options.clone()
        });
        self.painter
            .write(frame_values(options, hole.as_ref(), water.size, &moment));
        if let Some(sky) = &sky {
            encode(encoder, sky, &drawn.sky, &water.skyless);
        }
        let whole = water.wallpaper.whole.clone();
        if let (Some(painter), Some(hole)) = (&self.hole, &hole) {
            painter.draw_as(hole, encoder, &whole, above, delta);
        }
        let Some(water) = &above.sea else {
            return;
        };
        water.wallpaper.refill(encoder);
        for (pass, made) in water.swell.iter().chain([&water.gathered]) {
            refill(encoder, pass);
            made.refill(encoder);
        }
        let pipeline = match options.waves == SeaWaves::Calm && !pulled(options) {
            true => &drawn.calm,
            false => &drawn.ocean,
        };
        encode(encoder, view, pipeline, &water.drawn);
    }
}

pub struct Pull {
    pub tide: f32,
    pub slower: f32,
}

pub fn gravity(size: f32) -> Pull {
    let distance = 12.0 / ((15.0 + 60.0 * size) * PI / 360.0).tan();
    Pull {
        tide: TIDE_AT_ONE / distance.powi(3),
        slower: 100.0 * (1.0 - (1.0 - 1.5 / distance).sqrt()),
    }
}

struct Moment {
    hour: f32,
    turn: f32,
    seconds: f32,
}

fn pulled(options: &Options) -> bool {
    options.black_hole && options.gravity
}

fn smoothstep(from: f32, to: f32, at: f32) -> f32 {
    let part = ((at - from) / (to - from)).clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

fn light_place(hour: f32, horizon: f32) -> [f32; 3] {
    let half_days = (hour - 6.0).rem_euclid(24.0) / 12.0;
    let height = (PI * half_days).sin();
    let across = match half_days <= 1.0 {
        true => half_days,
        false => 2.0 - half_days,
    };
    let [side, top] = SKY_EDGES;
    [
        side + (1.0 - 2.0 * side) * across,
        horizon - height * (horizon - top),
        height,
    ]
}

fn hole_place(options: &Options, hour: f32) -> [f32; 2] {
    if options.hole_moves() {
        return options.hole_place;
    }
    let after_the_sun = match options.hole_stands {
        HoleStands::Moon => 12.0,
        _ => 0.0,
    };
    let [across, down, _] = light_place(hour + after_the_sun, options.horizon);
    [across, down]
}

fn lightning(seconds: f32) -> [f32; 3] {
    let index = (seconds / BETWEEN_BOLTS).floor();
    let dice = |step| scattered(index as usize % 1024 + 1, step);
    let age = seconds % BETWEEN_BOLTS - 1.0 - 6.0 * dice(0.618_034);
    let pulse = |start: f32| match age < start {
        true => 0.0,
        false => (-(age - start) * 7.0).exp(),
    };
    let flash = pulse(0.0).max(0.7 * pulse(0.35));
    let seen = if flash < 0.01 { 0.0 } else { flash };
    [
        0.1 + 0.8 * dice(0.754_877_7),
        seen,
        40.0 * dice(0.569_840_3),
    ]
}

struct Swell {
    waves: [[f32; 4]; SWELLS],
    wall: [f32; 4],
    camera: f32,
}

fn swell(options: &Options, hole: Option<&HoleOptions>, turn: f32) -> Swell {
    let pull = hole.filter(|_| options.gravity);
    let height = match pull {
        Some(hole) => LOWEST_PULL + PULL_GROWS * hole.size,
        None => LOWEST_WAVES + WAVES_GROW * options.height,
    };
    let heading = pull.map_or(SWELLS_HEAD, |hole| ((hole.place[0] - 0.5) * 1.5).atan());
    let tsunami = pull.is_none() && options.waves == SeaWaves::Tsunami;
    let share = if tsunami { 0.06 } else { 1.15 };
    let waves = from_fn(|index| {
        let length = (150.0 - 19.0 * index as f32) * (0.6 + height / 60.0);
        let way = heading + (scattered(index + 1, 0.618_034) - 0.5) * 0.75;
        let turning = TAU / length;
        let turns = ((GRAVITY * turning).sqrt() * PERIOD / TAU).round();
        let first = if index == 0 { 0.34 } else { 0.17 };
        [
            turning * way.sin(),
            turning * way.cos(),
            height * share * first,
            TAU * (scattered(index + 1, 0.569_840_3) + turns * turn).fract(),
        ]
    });
    if !tsunami {
        let lifted: f32 = waves
            .iter()
            .map(|[_, _, tall, start]| tall * ((0.5 + 0.5 * start.sin()).powf(1.7) - 0.4))
            .sum();
        return Swell {
            waves,
            wall: [0.0, 0.0, 0.0, height * 0.82],
            camera: lifted + DECK + 0.16 * height,
        };
    }
    let passed = turn * TSUNAMIS + TSUNAMI_STARTS;
    let away = TSUNAMI_FROM - passed.fract() * (TSUNAMI_FROM + TSUNAMI_BEYOND);
    let dice = scattered(passed as usize % TSUNAMIS as usize + 1, 0.618_034);
    let tall = height * (0.8 + 0.4 * dice) * (1.0 - smoothstep(450.0, TSUNAMI_FROM, away));
    let carried = (1.0 - smoothstep(20.0, 170.0, away)) * smoothstep(-TSUNAMI_BEYOND, -20.0, away);
    Swell {
        waves,
        wall: [away, tall, TAU * dice, height * 1.25],
        camera: TSUNAMI_DECK + 0.05 * height + tall * carried,
    }
}

fn scattered(index: usize, step: f32) -> f32 {
    (index as f32 * step).fract()
}

fn wave(tile: &Tile, index: usize, clarity: f32, breeze: f32, turn: f32) -> [f32; 4] {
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
    let kept = 1.0 - clarity * SMOOTHED * (1.0 - smoothstep(from, to, length));
    let slope = STEEPNESS * breeze * (0.7 + 0.6 * scattered(index + 1, 0.754_877_7)) * kept;
    let turns = ((GRAVITY * TAU / length).sqrt() * PERIOD / TAU).round();
    let phase = (scattered(index + 1, 0.569_840_3) - turns * turn).rem_euclid(1.0);
    [across, down, slope, phase]
}

fn frame_values(
    options: &Options,
    hole: Option<&HoleOptions>,
    size: (u32, u32),
    moment: &Moment,
) -> [f32; FRAME_VALUES] {
    let natural = options.sky == SeaSky::Natural;
    let [cover, rain, breeze] = match options.weather {
        _ if !natural => [0.0, 0.0, 1.0],
        SeaWeather::Clear => [0.0, 0.0, 0.85],
        SeaWeather::Clouds => [0.55, 0.0, 0.95],
        SeaWeather::Rain => [1.0, 1.0, 1.0],
        SeaWeather::Storm => [1.0, 2.0, 1.45],
    };
    let light = |hour, taken| {
        let [across, down, height] = light_place(hour, options.horizon);
        let shines = natural && !(options.black_hole && options.hole_stands == taken);
        let up = smoothstep(-0.12, 0.0, height);
        [across, down, height, if shines { up } else { 0.0 }]
    };
    let sun = light(moment.hour, HoleStands::Sun);
    let moon = light(moment.hour + 12.0, HoleStands::Moon);
    let bolt = match options.weather == SeaWeather::Storm && natural {
        true => lightning(moment.seconds),
        false => [0.0; 3],
    };
    let sky = match options.sky {
        SeaSky::Wallpaper | SeaSky::Black => 0.0,
        SeaSky::Natural => 1.0,
        SeaSky::Stars | SeaSky::Vortex => 2.0,
    };
    let (swells, wall, camera) = match options.waves == SeaWaves::Calm && !pulled(options) {
        true => ([[0.0; 4]; SWELLS], [0.0; 4], EYE),
        false => {
            let swell = swell(options, hole, moment.turn);
            (swell.waves, swell.wall, swell.camera)
        }
    };
    let [red, green, blue] = options.water.map(linear);
    let look: [[f32; 4]; LOOK / 4] = [
        [
            size.0 as f32,
            size.1 as f32,
            options.horizon,
            options.clarity,
        ],
        [red, green, blue, moment.seconds],
        [
            TILES[0].metres,
            TILES[1].metres,
            TILES[0].texels as f32,
            TILES[1].texels as f32,
        ],
        sun,
        moon,
        [
            bolt[0],
            bolt[1],
            bolt[2],
            if rain > 0.0 { RAINY_AIR } else { CLEAR_AIR },
        ],
        [cover, rain, sky, camera],
        wall,
    ];
    let waves: [[f32; 4]; 2 * WAVES] = from_fn(|index| {
        let tile = &TILES[index / WAVES];
        wave(tile, index % WAVES, options.clarity, breeze, moment.turn)
    });
    let mut values = [0.0; FRAME_VALUES];
    let written = [
        look.as_flattened(),
        swells.as_flattened(),
        waves.as_flattened(),
    ];
    for (value, written) in values.iter_mut().zip(written.into_iter().flatten()) {
        *value = *written;
    }
    values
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
                let [across, down, slope, start] = wave(tile, index, 0.6, 1.0, 0.0);
                let [.., end] = wave(tile, index, 0.6, 1.0, 1.0);
                assert_eq!([across.fract(), down.fract()], [0.0; 2]);
                assert!(across != 0.0 || down != 0.0);
                assert!(slope > 0.0);
                let apart = (start - end).abs();
                assert!(apart.min(1.0 - apart) < 1e-3, "{index}: {start} {end}");
            }
        }
    }
    #[test]
    fn the_sun_rises_at_six_stands_highest_at_noon_and_the_moon_takes_its_place_at_night() {
        let [left, down, height] = light_place(6.0, 0.6);
        assert!(left < 0.2 && (down - 0.6).abs() < 1e-3 && height.abs() < 1e-3);
        let [middle, top, height] = light_place(12.0, 0.6);
        assert!((middle - 0.5).abs() < 1e-3 && (top - SKY_EDGES[1]).abs() < 1e-3 && height > 0.99);
        assert!(light_place(0.0, 0.6)[2] < -0.99);
        assert!(light_place(0.0 + 12.0, 0.6)[2] > 0.99);
    }

    #[test]
    fn the_camera_stays_over_the_water_while_giant_waves_and_tsunamis_pass() {
        let hole = HoleOptions::default();
        for (waves, gravity) in [
            (SeaWaves::Giant, false),
            (SeaWaves::Tsunami, false),
            (SeaWaves::Calm, true),
        ] {
            let options = Options {
                waves,
                gravity,
                height: 1.0,
                ..Options::default()
            };
            for step in 0..6000 {
                let Swell {
                    waves,
                    wall,
                    camera,
                } = swell(&options, Some(&hole), step as f32 / 6000.0);
                let swells: f32 = waves
                    .iter()
                    .map(|[_, _, tall, start]| tall * ((0.5 + 0.5 * start.sin()).powf(1.7) - 0.4))
                    .sum();
                let past = -wall[0] - 14.0 * wall[2].sin();
                let crest = past / if past > 0.0 { 60.0 } else { 16.0 };
                let water = swells + wall[1] * (-crest * crest).exp();
                assert!(camera > water + 2.0, "{waves:?} {step}: {camera} {water}");
            }
        }
    }

    #[test]
    fn lightning_never_flashes_more_than_three_times_in_a_second() {
        let flashes: Vec<f32> = (0..60 * 600)
            .map(|frame| lightning(frame as f32 / 60.0)[1])
            .collect();
        let starts: Vec<bool> = flashes.windows(2).map(|two| two[1] > two[0]).collect();
        let most = starts
            .windows(60)
            .map(|second| second.iter().filter(|start| **start).count())
            .max();
        assert!(most.is_some_and(|most| (1..=3).contains(&most)));
    }
}
