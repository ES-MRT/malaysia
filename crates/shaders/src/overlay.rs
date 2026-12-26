use std::hash::{BuildHasher, RandomState};
use std::time::Instant;

use config::{BlackHole as HoleOptions, Sea as SeaOptions, Snow as Options, WallpaperShader};

use crate::black_hole::{BlackHole, Hole};
use crate::custom::{Custom, Layers};
use crate::painter::SnowPainter;
use crate::piles::Piles;
use crate::sea::{Sea, Water};
use crate::snow::{Ledge, Snow};

const LONGEST_STEP: f32 = 1.0 / 20.0;

pub enum Overlay {
    Snow(SnowPainter),
    BlackHole(BlackHole),
    Sea(Sea),
    Custom(Custom),
}

impl Overlay {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sampler: &wgpu::Sampler,
        shader: &WallpaperShader,
        options: &Options,
        hole: &HoleOptions,
        sea: &SeaOptions,
    ) -> Option<Overlay> {
        match shader {
            WallpaperShader::None => None,
            WallpaperShader::Snow => {
                Some(Overlay::Snow(SnowPainter::new(device, queue, options)))
            }
            WallpaperShader::BlackHole => {
                Some(Overlay::BlackHole(BlackHole::new(device, queue, hole)))
            }
            WallpaperShader::Sea => Some(Overlay::Sea(Sea::new(device, queue, sea))),
            WallpaperShader::File(file) => Custom::read(device, queue, sampler, file)
                .inspect_err(|error| {
                    tracing::warn!(file = %file.display(), %error, "the shader is not shown")
                })
                .ok()
                .map(Overlay::Custom),
        }
    }

    pub fn set_format(&mut self, format: wgpu::TextureFormat) {
        match self {
            Overlay::Snow(snow) => snow.set_format(format),
            Overlay::BlackHole(hole) => hole.set_format(format),
            Overlay::Sea(sea) => sea.set_format(format),
            Overlay::Custom(custom) => custom.set_format(format),
        }
    }

    pub fn formatted(&self) -> bool {
        match self {
            Overlay::Snow(snow) => snow.formatted(),
            Overlay::BlackHole(hole) => hole.formatted(),
            Overlay::Sea(sea) => sea.formatted(),
            Overlay::Custom(custom) => custom.formatted(),
        }
    }

    pub fn wallpaper(
        &self,
        above: &mut Above,
        size: (u32, u32),
        shown: (u32, u32),
    ) -> Option<wgpu::TextureView> {
        match self {
            Overlay::Snow(_) => None,
            Overlay::BlackHole(hole) => {
                hole.fit(above, size, shown);
                above.hole.as_ref().map(|hole| hole.wallpaper.whole.clone())
            }
            Overlay::Sea(sea) => {
                sea.fit(above, size, shown);
                above.sea.as_ref().map(|sea| sea.wallpaper.whole.clone())
            }
            Overlay::Custom(custom) => {
                custom.fit(above, size);
                above.layers.as_ref().map(|layers| layers.wallpaper.clone())
            }
        }
    }

    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        above: &mut Above,
        delta: f32,
    ) {
        match self {
            Overlay::Snow(_) => {}
            Overlay::BlackHole(hole) => hole.draw(encoder, view, above, delta),
            Overlay::Sea(sea) => sea.draw(encoder, view, above, delta),
            Overlay::Custom(custom) => custom.draw(encoder, view, above, delta),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub id: u32,
    pub area: [f32; 4],
}

#[derive(Default)]
pub struct Above {
    pub size: [f32; 2],
    pub space: u32,
    pub frames: Vec<Frame>,
    pub pointer: Option<[f32; 2]>,
    pub snow: Option<Snow>,
    pub piles: Piles,
    pub layers: Option<Layers>,
    pub hole: Option<Hole>,
    pub sea: Option<Water>,
    pub stepped: Option<Instant>,
}

impl Above {
    pub fn clear(&mut self) {
        self.snow = None;
        self.layers = None;
        self.hole = None;
        self.sea = None;
        self.stepped = None;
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
    }

    pub fn delta(&mut self, still: bool) -> f32 {
        let now = (!still).then(Instant::now);
        match (now, std::mem::replace(&mut self.stepped, now)) {
            (Some(now), Some(before)) => (now - before).as_secs_f32().min(LONGEST_STEP),
            _ => 0.0,
        }
    }

    pub fn snowing(&mut self, options: &Options, delta: f32) -> &Snow {
        let snow = self.snow.get_or_insert_with(|| {
            Snow::new(self.size, options, 1.0, RandomState::new().hash_one(0))
        });
        let ledges = self.frames.iter().map(|frame| Ledge {
            id: frame.id,
            left: frame.area[0],
            top: frame.area[1],
            width: frame.area[2],
            height: frame.area[3],
        });
        snow.resize(self.size);
        snow.follow(self.space, ledges);
        snow.point_at(self.pointer);
        snow.step(options, delta);
        snow
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
