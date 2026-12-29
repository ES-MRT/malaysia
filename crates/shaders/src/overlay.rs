use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::time::Instant;

use config::{
    BlackHole as HoleOptions, Rain as RainOptions, ShaderOptions, Snow as Options, SnowDetail,
    WallpaperShader,
};

use crate::black_hole::{BlackHole, Hole};
use crate::custom::{Custom, Layers};
use crate::glass::{Glass, Pane};
use crate::painter::SnowPainter;
use crate::piles::Piles;
use crate::rain::{DOCK, Rain};
use crate::snow::{Ledge, OUT_OF_PLACE, Snow};

const LONGEST_STEP: f32 = 1.0 / 20.0;
const RAINED_SECONDS: f32 = 20.0;
const FALLS_AWAY: f32 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Presence {
    pub part: f32,
    pub leaving: bool,
}

impl Presence {
    pub const WHOLE: Presence = Presence {
        part: 1.0,
        leaving: false,
    };
    pub const ENTERING: Presence = Presence {
        part: 0.0,
        leaving: false,
    };

    fn advance(&mut self, [enters, leaves]: [f32; 2], delta: f32) {
        let step = match self.leaving {
            true => -delta / leaves,
            false => delta / enters,
        };
        self.part = (self.part + step).clamp(0.0, 1.0);
    }

    pub fn gone(&self) -> bool {
        self.leaving && self.part == 0.0
    }
}

pub struct Effect {
    pub shader: WallpaperShader,
    pub overlay: Overlay,
    pub presence: Presence,
}

impl Effect {
    pub fn advance(&mut self, delta: f32) {
        if let Overlay::BlackHole(hole) = &mut self.overlay {
            hole.swarms.advance(delta, self.presence.leaving);
            self.presence.part = match (hole.swarms.changing(), self.presence.leaving) {
                (true, _) => 0.5,
                (false, leaving) => f32::from(u8::from(!leaving)),
            };
            return;
        }
        self.presence.advance(self.overlay.seconds(), delta);
    }
}

#[derive(Clone)]
pub struct Choices {
    pub shader: WallpaperShader,
    pub weather: WallpaperShader,
    pub snow: Options,
    pub rain: RainOptions,
    pub black_hole: HoleOptions,
    pub options: ShaderOptions,
}

impl Choices {
    pub fn shown(&self) -> impl Iterator<Item = &WallpaperShader> {
        let shaders = [&self.shader, &self.weather].into_iter();
        shaders.filter(|shader| **shader != WallpaperShader::None)
    }
}

pub enum Overlay {
    Snow(SnowPainter),
    Rain(Glass),
    BlackHole(BlackHole),
    Custom(Custom),
}

impl Overlay {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sampler: &wgpu::Sampler,
        chosen: &Choices,
        shader: &WallpaperShader,
    ) -> Option<Overlay> {
        match shader {
            WallpaperShader::None => None,
            WallpaperShader::Snow => {
                Some(Overlay::Snow(SnowPainter::new(device, queue, &chosen.snow)))
            }
            WallpaperShader::Rain => Some(Overlay::Rain(Glass::new(device, queue, &chosen.rain))),
            WallpaperShader::BlackHole => Some(Overlay::BlackHole(BlackHole::new(
                device,
                queue,
                &chosen.black_hole,
            ))),
            WallpaperShader::Sun | WallpaperShader::File(_) => {
                Custom::read(device, queue, sampler, shader, &chosen.options)
                    .inspect_err(|error| tracing::warn!(?shader, %error, "the shader is not shown"))
                    .ok()
                    .map(Overlay::Custom)
            }
        }
    }

    fn seconds(&self) -> [f32; 2] {
        match self {
            Overlay::Snow(_) => [2.0, 14.0],
            Overlay::Rain(_) => [5.0, 9.0],
            Overlay::BlackHole(_) | Overlay::Custom(_) => [1.2, 1.2],
        }
    }

    pub fn ground(
        &self,
        above: &mut Above,
        size: (u32, u32),
        output: u32,
    ) -> Option<wgpu::TextureView> {
        match self {
            Overlay::Snow(_) => None,
            Overlay::Rain(glass) => {
                glass.fit(above, size, size);
                above.pane.as_ref().map(|pane| pane.wallpaper.clone())
            }
            Overlay::BlackHole(hole) => {
                hole.swarms.shown_on(output)?;
                hole.fit(above, size, size);
                above.hole.as_ref().map(|hole| hole.wallpaper.clone())
            }
            Overlay::Custom(custom) => {
                custom.fit(above, size);
                custom.layers(above).map(|layers| layers.wallpaper.clone())
            }
        }
    }

    pub fn choose(&mut self, chosen: &Choices) {
        match self {
            Overlay::Snow(snow) => snow.options.clone_from(&chosen.snow),
            Overlay::Rain(glass) => glass.options.clone_from(&chosen.rain),
            Overlay::BlackHole(shown) => shown.swarms.follow(&chosen.black_hole),
            Overlay::Custom(custom) => {
                if let Err(error) = custom.choose(&chosen.options) {
                    tracing::warn!(%error, "the shader keeps its last options");
                }
            }
        }
    }

    pub fn set_format(&mut self, format: wgpu::TextureFormat) {
        match self {
            Overlay::Snow(snow) => snow.set_format(format),
            Overlay::Rain(glass) => glass.set_format(format),
            Overlay::BlackHole(hole) => hole.set_format(format),
            Overlay::Custom(custom) => custom.set_format(format),
        }
    }

    pub fn formatted(&self) -> bool {
        match self {
            Overlay::Snow(snow) => snow.formatted(),
            Overlay::Rain(glass) => glass.formatted(),
            Overlay::BlackHole(hole) => hole.formatted(),
            Overlay::Custom(custom) => custom.formatted(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub id: u32,
    pub area: [f32; 4],
}

impl Frame {
    pub fn ledge(&self) -> Ledge {
        let [left, top, width, height] = self.area;
        Ledge {
            id: self.id,
            left,
            top,
            width,
            height,
        }
    }
}

fn ledges<'a>(
    space: u32,
    frames: &'a [Frame],
    settled: &'a [Frame],
) -> impl Iterator<Item = Ledge> + Clone + 'a {
    let whole = move |frame: &&Frame| {
        let same_size = |known: &Frame| known.id == frame.id && known.area[2..] == frame.area[2..];
        space != OUT_OF_PLACE || frame.id == DOCK || settled.iter().any(same_size)
    };
    frames.iter().filter(whole).map(Frame::ledge)
}

#[derive(Default)]
pub struct Above {
    pub size: [f32; 2],
    pub space: u32,
    pub frames: Vec<Frame>,
    pub settled: Vec<Frame>,
    pub pointer: Option<[f32; 2]>,
    pub detail: SnowDetail,
    pub snow: Option<Snow>,
    pub piles: Piles,
    pub drops: Piles,
    pub layers: HashMap<WallpaperShader, Layers>,
    pub hole: Option<Hole>,
    pub rain: Option<Rain>,
    pub pane: Option<Pane>,
    pub stepped: Option<Instant>,
}

impl Above {
    pub fn forget(&mut self, shader: &WallpaperShader) {
        match shader {
            WallpaperShader::None => {}
            WallpaperShader::Snow => self.snow = None,
            WallpaperShader::Rain => (self.rain, self.pane) = (None, None),
            WallpaperShader::BlackHole => self.hole = None,
            WallpaperShader::Sun | WallpaperShader::File(_) => {
                self.layers.remove(shader);
            }
        }
    }

    pub fn read_frames(&mut self, space: u32, bytes: &[u8]) {
        self.space = space;
        self.frames.clear();
        let (words, _) = bytes.as_chunks::<4>();
        let (frames, _) = words.as_chunks::<5>();
        self.frames.extend(frames.iter().map(|frame| {
            let [id, area @ ..] = frame.map(i32::from_ne_bytes);
            Frame {
                id: id as u32,
                area: area.map(|side| side as f32),
            }
        }));
        if space != OUT_OF_PLACE {
            self.settled.clone_from(&self.frames);
        }
    }

    pub fn delta(&mut self, still: bool) -> f32 {
        let now = (!still).then(Instant::now);
        match (now, std::mem::replace(&mut self.stepped, now)) {
            (Some(now), Some(before)) => (now - before).as_secs_f32().min(LONGEST_STEP),
            _ => 0.0,
        }
    }

    pub fn snowing(&mut self, options: &Options, delta: f32, presence: Presence) -> &Snow {
        let snow = self.snow.get_or_insert_with(|| {
            let mut snow = Snow::new(self.size, options, 1.0, RandomState::new().hash_one(0));
            if presence.part < 1.0 {
                snow.clear_the_air();
            }
            snow
        });
        snow.leaving = presence.leaving;
        snow.opacity = match presence.leaving {
            true => (presence.part / FALLS_AWAY).min(1.0),
            false => 1.0,
        };
        let ledges = ledges(self.space, &self.frames, &self.settled);
        snow.detail = self.detail;
        snow.resize(self.size);
        snow.follow(self.space, ledges);
        snow.point_at(self.pointer);
        snow.step(options, delta);
        snow
    }

    pub fn raining(&mut self, options: &RainOptions, delta: f32, presence: Presence) {
        let still = self.rain.is_none() && self.stepped.is_none();
        let rain = self
            .rain
            .get_or_insert_with(|| Rain::new(self.size, options, RandomState::new().hash_one(0)));
        rain.detail = self.detail;
        rain.leaving = presence.leaving;
        rain.resize(self.size);
        rain.follow(
            options,
            self.space,
            ledges(self.space, &self.frames, &self.settled),
            delta,
        );
        rain.point_at(options, self.pointer);
        rain.step(options, if still { RAINED_SECONDS } else { delta });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_presence_grows_whole_leaves_from_where_it_was_and_is_gone_only_after_leaving() {
        let seconds = [2.0, 4.0];
        let mut presence = Presence::ENTERING;
        assert!(!presence.gone());
        presence.advance(seconds, 1.0);
        assert_eq!(presence.part, 0.5);
        presence.leaving = true;
        presence.advance(seconds, 1.0);
        assert_eq!(presence.part, 0.25);
        presence.leaving = false;
        presence.advance(seconds, 9.0);
        assert_eq!(presence, Presence::WHOLE);
        presence.leaving = true;
        presence.advance(seconds, 9.0);
        assert!(presence.gone());
    }

    #[test]
    fn snow_that_enters_starts_with_clear_air_and_snow_already_there_fills_it() {
        let flakes = |presence| {
            let mut above = Above {
                size: [1280.0, 800.0],
                ..Above::default()
            };
            let snow = above.snowing(&Options::default(), 0.0, presence);
            snow.marks().count()
        };
        assert_eq!(flakes(Presence::ENTERING), 0);
        assert!(flakes(Presence::WHOLE) > 100);
    }

    #[test]
    fn a_window_that_shrinks_out_of_place_carries_no_snow_and_the_dock_always_does() {
        let mut above = Above::default();
        let mut carriers = |space, frames: [[i32; 5]; 3]| {
            let words = frames.as_flattened().iter();
            let bytes: Vec<u8> = words.flat_map(|word| word.to_ne_bytes()).collect();
            above.read_frames(space, &bytes);
            ledges(above.space, &above.frames, &above.settled)
                .map(|ledge| ledge.id)
                .collect::<Vec<_>>()
        };
        let rest = [
            [0, 300, 700, 680, 74],
            [1, 10, 40, 800, 500],
            [3, 90, 90, 400, 300],
        ];
        assert_eq!(carriers(1, rest), [0, 1, 3]);
        let flying = [
            [0, 260, 700, 760, 74],
            [1, 400, 600, 90, 60],
            [3, 900, 90, 400, 300],
        ];
        assert_eq!(carriers(OUT_OF_PLACE, flying), [0, 3]);
        assert_eq!(carriers(1, rest), [0, 1, 3]);
    }

    #[test]
    fn the_frames_read_are_the_ones_the_compositor_wrote_and_a_cut_one_is_left_out() {
        let words = [0, 300, 700, 680, 74, -5, 10, 40, 800, 500, 9, 9];
        let bytes: Vec<u8> = words
            .iter()
            .flat_map(|word: &i32| word.to_ne_bytes())
            .collect();
        let mut above = Above::default();
        above.read_frames(2, &bytes);
        assert_eq!(above.space, 2);
        assert_eq!(
            above.frames,
            [
                Frame {
                    id: 0,
                    area: [300.0, 700.0, 680.0, 74.0]
                },
                Frame {
                    id: -5i32 as u32,
                    area: [10.0, 40.0, 800.0, 500.0]
                },
            ]
        );
    }
}
