use config::{Behind, BlackHole as Options};

use crate::draw::{Halved, LIGHT, Painter, Pass, encode, refill};
use crate::ink::linear;
use crate::overlay::Above;

const CODE: &str = concat!(include_str!("common.wgsl"), include_str!("black_hole.wgsl"));

const FRAME_VALUES: usize = 16;
const PERIOD: f32 = 896.0;
const SPAN: [f32; 2] = [29.0, 20.0];
const SMALLEST: f32 = 0.3;
const STEEPEST: f32 = 85.0;
const INNERMOST_EDGE: f32 = 5.0;
const WIDEST_DISC: f32 = 11.0;
const DIMMEST: f32 = 0.2;
const BRIGHTEST: f32 = 3.2;
const DARKEST_LIGHT: f32 = 0.05;
const BEHIND: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub struct Hole {
    size: (u32, u32),
    pub wallpaper: Halved,
    traced: wgpu::BindGroup,
    seen: [wgpu::TextureView; 2],
    glows: [Pass; 6],
    developed: wgpu::BindGroup,
    turn: f32,
}

pub struct BlackHole {
    painter: Painter,
    pub options: Options,
    trace: wgpu::RenderPipeline,
    drawn: Option<(wgpu::RenderPipeline, wgpu::TextureFormat)>,
}

impl BlackHole {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, options: &Options) -> BlackHole {
        let edges = wgpu::AddressMode::MirrorRepeat;
        let painter = Painter::new(device, queue, CODE, FRAME_VALUES, edges);
        BlackHole {
            trace: painter.pipeline("trace", &[LIGHT, BEHIND]),
            painter,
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
            self.drawn = Some((self.painter.pipeline("develop", &[format]), format));
        }
    }

    pub fn fit(&self, above: &mut Above, size: (u32, u32)) {
        let Some((_, format)) = &self.drawn else {
            return;
        };
        if above.hole.as_ref().is_some_and(|hole| hole.size == size) {
            return;
        }
        let painter = &self.painter;
        let part =
            |by: u32, format| painter.field((size.0.div_ceil(by), size.1.div_ceil(by)), format);
        let [light, behind] = [LIGHT, BEHIND].map(|format| part(1, format));
        let [near, near_scratch] = [(); 2].map(|()| part(4, LIGHT));
        let [far, far_scratch] = [(); 2].map(|()| part(16, LIGHT));
        let pass = |fragment, source, target: &wgpu::TextureView| Pass {
            pipeline: painter.pipeline(fragment, &[LIGHT]),
            sources: painter.bound([source; 4]),
            target: target.clone(),
        };
        let wallpaper = painter.halved(size, *format);
        above.hole = Some(Hole {
            size,
            traced: painter.bound([&wallpaper.every; 4]),
            glows: [
                pass("shrink", &light, &near),
                pass("shrink", &near, &far),
                pass("near_across", &near, &near_scratch),
                pass("near_down", &near_scratch, &near),
                pass("far_across", &far, &far_scratch),
                pass("far_down", &far_scratch, &far),
            ],
            developed: painter.bound([&light, &near, &far, &behind]),
            seen: [light, behind],
            wallpaper,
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
        self.draw_as(&self.options, encoder, view, above, delta);
    }

    pub fn draw_as(
        &self,
        options: &Options,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        above: &mut Above,
        delta: f32,
    ) {
        let (Some((develop, _)), Some(hole)) = (&self.drawn, &mut above.hole) else {
            return;
        };
        hole.turn = (hole.turn + delta / PERIOD).fract();
        self.painter
            .write(frame_values(options, hole.size, hole.turn));
        hole.wallpaper.refill(encoder);
        let mut trace = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &hole.seen.each_ref().map(|view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })
            }),
            ..Default::default()
        });
        trace.set_pipeline(&self.trace);
        trace.set_bind_group(0, &hole.traced, &[]);
        trace.draw(0..3, 0..1);
        drop(trace);
        for pass in &hole.glows {
            refill(encoder, pass);
        }
        encode(encoder, view, develop, &hole.developed);
    }
}

fn frame_values(options: &Options, size: (u32, u32), turn: f32) -> [f32; FRAME_VALUES] {
    let [width, height] = [size.0 as f32, size.1 as f32];
    let light = options.light.map(linear);
    let strongest = light.into_iter().fold(DARKEST_LIGHT, f32::max);
    let [red, green, blue] = light.map(|part| part / strongest);
    let behind = match options.behind {
        Behind::Wallpaper => 0.0,
        Behind::Stars => 1.0,
        Behind::Vortex => 2.0,
        Behind::Black => 3.0,
    };
    [
        width,
        height,
        options.place[0],
        options.place[1],
        red,
        green,
        blue,
        DIMMEST + options.brightness * options.brightness * BRIGHTEST,
        (width / SPAN[0]).min(height / SPAN[1]) * (SMALLEST + options.size),
        ((options.tilt - 0.5) * 2.0 * STEEPEST).to_radians(),
        INNERMOST_EDGE + options.disc * WIDEST_DISC,
        options.bend,
        turn,
        f32::from(u8::from(options.beamed)),
        behind,
        0.0,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::assert_draws;

    #[test]
    fn the_black_hole_shader_compiles_and_its_frame_is_as_large_as_the_values_written() {
        assert_draws(CODE, FRAME_VALUES);
    }

    #[test]
    fn any_light_shines_as_strong_as_the_default_one_and_black_gives_none() {
        let light = |light| {
            let options = Options {
                light,
                ..Options::default()
            };
            frame_values(&options, (1280, 800), 0.0)[4..7]
                .iter()
                .copied()
                .fold(0.0, f32::max)
        };
        assert_eq!(light(Options::default().light), 1.0);
        assert!((light([0, 0, 120]) - 1.0).abs() < 1e-6);
        assert_eq!(light([0; 3]), 0.0);
    }
}
