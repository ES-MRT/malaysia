use std::f64::consts::TAU;
use std::time::Instant;

use config::{SolarOrbits, SolarPalette, SolarSystem};
use design::{
    SOLAR_SYSTEM_BONE, SOLAR_SYSTEM_EMBER, SOLAR_SYSTEM_HARBOR, SOLAR_SYSTEM_ORBITS,
    SOLAR_SYSTEM_PHOSPHOR,
};
use image::GenericImageView;

use super::camera::{Owner, companion};
use super::creatures::MOST_LIVING;
use super::dots::{TILE, evenly_spread};
use super::monitors::View;
use super::signals::{Drifter, NO_DRIFTER, NOWHERE, with};
use super::stars::{CONSTELLATIONS, ORION};
use super::system::{EARTH, WORLD, moon_lean, moon_of};
use super::universe::Universe;
use crate::draw::{
    SNAPSHOT, VERTEX, bind_sources, encode, field, glsl_module, glsl_pipeline, render_pipeline,
    sources_layout,
};

const SHORTEST_WAIT: f64 = 1.0 / 90.0;
const DIMMED: f64 = 0.93;
const NIGHTFALL_SPIN: f64 = 2.4;
const COMPANION_SPIN: f64 = 0.12;
const MOST_LINES: usize = 14;
const BELT_STARS: [usize; 3] = [3, 4, 5];
const FAR_BELOW: [f64; 4] = [0.0, -999.0, 0.0, 0.01];
const FRAME_VALUES: usize = 4 * 159;

struct Values {
    written: [f32; FRAME_VALUES],
    count: usize,
}

impl Values {
    fn add<const COUNT: usize>(&mut self, values: [f64; COUNT]) {
        for value in values {
            self.written[self.count] = value as f32;
            self.count += 1;
        }
    }

    fn add_all<const COUNT: usize, const LENGTH: usize>(&mut self, values: [[f64; COUNT]; LENGTH]) {
        for value in values {
            self.add(value);
        }
    }
}

struct Look {
    inks: Option<[[f64; 3]; 2]>,
    paper_sky: bool,
    orbits: [[f64; 3]; WORLD.len()],
    orbits_shown: bool,
}

struct Canvas {
    size: (u32, u32),
    dots: wgpu::TextureView,
    finish: wgpu::Buffer,
    sources: wgpu::BindGroup,
}

pub struct Solar {
    pub universe: Universe,
    dark: bool,
    pub(super) device: wgpu::Device,
    pub(super) queue: wgpu::Queue,
    dotted: wgpu::RenderPipeline,
    sources: wgpu::BindGroup,
    frame: wgpu::Buffer,
    enlarging: wgpu::ShaderModule,
    enlarged: Option<wgpu::RenderPipeline>,
    canvases: Vec<Canvas>,
    stepped: Instant,
}

fn shader() -> String {
    [
        include_str!("frame.glsl"),
        include_str!("noise.glsl"),
        include_str!("worlds.glsl"),
        include_str!("craft.glsl"),
        include_str!("sky.glsl"),
        include_str!("eyes.glsl"),
        include_str!("horrors.glsl"),
        include_str!("bodies.glsl"),
        include_str!("main.glsl"),
    ]
    .concat()
}

fn pair(colors: [f32; 6]) -> [[f64; 3]; 2] {
    [0, 3].map(|from| std::array::from_fn(|part| f64::from(colors[from + part])))
}

fn own_pair(options: &SolarSystem) -> [[f64; 3]; 2] {
    let Some((sky, dots)) = options.sky.zip(options.dots) else {
        return pair(SOLAR_SYSTEM_BONE);
    };
    let shown = |color: [u8; 3]| color.map(|part| f64::from(part) / 255.0);
    match options.dark(true) {
        true => [shown(sky), shown(dots)],
        false => [shown(dots), shown(sky)],
    }
}

fn look(options: &SolarSystem, dark: bool) -> Look {
    let own = |world: usize| -> [f64; 3] {
        std::array::from_fn(|part| f64::from(SOLAR_SYSTEM_ORBITS[world * 3 + part]))
    };
    Look {
        inks: match options.palette {
            SolarPalette::Space => None,
            SolarPalette::Bone => Some(pair(SOLAR_SYSTEM_BONE)),
            SolarPalette::Ember => Some(pair(SOLAR_SYSTEM_EMBER)),
            SolarPalette::Harbor => Some(pair(SOLAR_SYSTEM_HARBOR)),
            SolarPalette::Phosphor => Some(pair(SOLAR_SYSTEM_PHOSPHOR)),
            SolarPalette::Custom => Some(own_pair(options)),
        },
        paper_sky: !options.dark(dark),
        orbits: std::array::from_fn(|world| match options.orbits {
            SolarOrbits::White => [1.0; 3],
            SolarOrbits::Single | SolarOrbits::Custom => {
                options.world_orbit_color(world).map_or_else(
                    || own(world),
                    |color| color.map(|part| f64::from(part) / 255.0),
                )
            }
            SolarOrbits::Multicolor | SolarOrbits::Hidden => own(world),
        }),
        orbits_shown: options.orbits != SolarOrbits::Hidden,
    }
}

impl Solar {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        repeated: bool,
    ) -> Result<Solar, String> {
        let layout = sources_layout(device, 4);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let frame = uniforms(device, size_of::<[f32; FRAME_VALUES]>());
        let picture = |bytes: &[u8], format| {
            let picture =
                image::load_from_memory(bytes).map_err(|error| format!("a bad map: {error}"))?;
            let pixels = match format {
                wgpu::TextureFormat::R8Unorm => picture.to_luma8().into_raw(),
                _ => picture.to_rgba8().into_raw(),
            };
            Ok::<_, String>(loaded(device, queue, &pixels, picture.dimensions(), format))
        };
        let (color, grey) = (
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::R8Unorm,
        );
        let tile = (TILE as u32, TILE as u32);
        let sources = bind_sources(
            device,
            &layout,
            &frame,
            &sampler,
            &[
                &loaded(device, queue, &evenly_spread(), tile, grey),
                &picture(include_bytes!("earth-day.jpg"), color)?,
                &picture(include_bytes!("earth-night.jpg"), color)?,
                &picture(include_bytes!("species.png"), grey)?,
            ],
        );
        let module = |code: String, stage| glsl_module(device, code, stage);
        let dotted = glsl_pipeline(
            device,
            Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: None,
                    bind_group_layouts: &[Some(&layout)],
                    immediate_size: 0,
                }),
            ),
            &module(VERTEX.into(), wgpu::naga::ShaderStage::Vertex)?,
            &module(shader(), wgpu::naga::ShaderStage::Fragment)?,
            SNAPSHOT,
        );
        Ok(Solar {
            universe: Universe::new(repeated),
            dark: true,
            device: device.clone(),
            queue: queue.clone(),
            dotted,
            sources,
            frame,
            enlarging: device.create_shader_module(wgpu::include_wgsl!("enlarge.wgsl")),
            enlarged: None,
            canvases: Vec::new(),
            stepped: Instant::now(),
        })
    }

    pub fn show(&mut self, options: &SolarSystem, dark: bool) {
        self.dark = dark;
        self.universe.show(options);
    }

    pub fn formatted(&self) -> bool {
        self.enlarged.is_some()
    }

    pub fn set_format(&mut self, format: wgpu::TextureFormat) {
        self.canvases.clear();
        self.enlarged = Some(render_pipeline(
            &self.device,
            &self.enlarging,
            None,
            "enlarge",
            &[format],
        ));
    }

    pub fn advance(&mut self) {
        let waited = self.stepped.elapsed().as_secs_f64();
        if waited >= SHORTEST_WAIT {
            self.universe.advance(waited);
            self.stepped = Instant::now();
        }
    }

    pub fn draw<'e>(
        &mut self,
        encoder: &'e mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        monitor: usize,
        size: (u32, u32),
    ) -> Option<wgpu::RenderPass<'e>> {
        let enlarged = self.enlarged.as_ref()?;
        let dot = self.universe.pixels_in_a_dot(monitor, size.0);
        let small = (size.0.div_ceil(dot), size.1.div_ceil(dot));
        while self.canvases.len() <= monitor {
            self.canvases.push(canvas(&self.device, enlarged, (1, 1)));
        }
        if self.canvases[monitor].size != small {
            self.canvases[monitor] = canvas(&self.device, enlarged, small);
        }
        let canvas = &self.canvases[monitor];
        let shown = self.universe.view(monitor);
        let look = look(&self.universe.monitors[monitor].options, self.dark);
        let values = frame_values(&self.universe, &look, &shown, monitor, small);
        self.queue
            .write_buffer(&self.frame, 0, values.map(f32::to_ne_bytes).as_flattened());
        let finish = [dot as f32, (shown.dimmed * DIMMED) as f32, 0.0, 0.0];
        self.queue.write_buffer(
            &canvas.finish,
            0,
            finish.map(f32::to_ne_bytes).as_flattened(),
        );
        encode(encoder, &canvas.dots, &self.dotted, &self.sources);
        Some(encode(encoder, view, enlarged, &canvas.sources))
    }
}

fn uniforms(device: &wgpu::Device, size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: size as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn loaded(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pixels: &[u8],
    size: (u32, u32),
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    let texture = field(device, size, 1, format, wgpu::TextureUsages::COPY_DST);
    queue.write_texture(
        texture.as_image_copy(),
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some((pixels.len() / size.1 as usize) as u32),
            rows_per_image: None,
        },
        texture.size(),
    );
    texture.create_view(&Default::default())
}

fn canvas(device: &wgpu::Device, enlarged: &wgpu::RenderPipeline, size: (u32, u32)) -> Canvas {
    let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT;
    let dots = field(device, size, 1, SNAPSHOT, drawn).create_view(&Default::default());
    let finish = uniforms(device, size_of::<[f32; 4]>());
    let sources = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &enlarged.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: finish.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&dots),
            },
        ],
    });
    Canvas {
        size,
        dots,
        finish,
        sources,
    }
}

fn frame_values(
    universe: &Universe,
    look: &Look,
    view: &View,
    monitor: usize,
    size: (u32, u32),
) -> [f32; FRAME_VALUES] {
    let mut values = Values {
        written: [0.0; FRAME_VALUES],
        count: 0,
    };
    let View {
        system,
        shot,
        signals,
        ..
    } = view;
    let [ink, paper] = look.inks.unwrap_or_default();
    let flag = |on: bool| f64::from(u8::from(on));
    values.add([size.0.into(), size.1.into()]);
    values.add([system.seconds, system.world_seconds]);
    values.add(with(shot.at, shot.focal));
    values.add(with(shot.forward, flag(look.inks.is_some())));
    values.add(with(shot.above, flag(look.paper_sky)));
    let orbit_light = if look.orbits_shown { 1.0 } else { system.blur };
    values.add(with(ink, orbit_light));
    values.add(with(paper, system.blur));
    values.add(shot.shift);
    values.add([view.glow_width, system.belt_turned]);
    values.add(with(view.focus, system.swirl));
    values.add(with(view.focus_up, system.closeness));
    let (moon, moon_radius, moon_tone) = companion(system, shot.owner);
    let (owner, moon_turn) = match shot.owner {
        Owner::World(world) if moon_of(world).is_some() => {
            (world as f64, [moon_lean(world), system.moon_phase(world)])
        }
        Owner::World(world) => (world as f64, [0.0, system.world_seconds * COMPANION_SPIN]),
        Owner::Ceres => (9.0, [0.0, system.world_seconds * COMPANION_SPIN]),
        Owner::Nobody => (-1.0, [0.0; 2]),
    };
    values.add(with(moon_tone.map(f64::from), owner));
    values.add([
        signals.bolt_world as f64,
        signals.birth_star,
        signals.newborn_light,
        signals.strokes,
    ]);
    values.add([signals.figure_light, 0.0, 0.0, 0.0]);
    values.add_all::<4, { WORLD.len() }>(std::array::from_fn(|world| {
        with(system.places[world], system.radii[world])
    }));
    values.add(with(moon, moon_radius));
    values.add(
        signals
            .twin
            .map_or(FAR_BELOW, |twin| with(twin, system.radii[EARTH])),
    );
    values.add_all::<4, { WORLD.len() }>(std::array::from_fn(|world| {
        [WORLD[world].tilt, system.spun(world) % TAU, 0.0, 0.0]
    }));
    values.add([moon_turn[0], moon_turn[1] % TAU, 0.0, 0.0]);
    let twin_spin = system.world_seconds * WORLD[EARTH].spin + NIGHTFALL_SPIN;
    values.add([WORLD[EARTH].tilt, twin_spin % TAU, 0.0, 0.0]);
    values.add_all(look.orbits.map(|tone| with(tone, 0.0)));
    values.add_all([signals.trail_from, signals.trail_to, signals.landing]);
    values.add_all(signals.tear_from);
    values.add_all(signals.tear_to);
    values.add_all([
        signals.crack,
        signals.other_sun,
        signals.omen,
        signals.clash,
        signals.reset,
        signals.cross_light,
    ]);
    add_craft(&mut values, universe, view, monitor);
    values.add_all(signals.newborn);
    values.add_all([signals.gaze_at, signals.gaze, signals.gaze_kind]);
    values.add_all([
        signals.horror,
        signals.horror_mist,
        signals.devourer,
        signals.devoured,
        signals.bethlehem,
        signals.lady,
        signals.lady_light,
    ]);
    values.add_all::<4, 3>(std::array::from_fn(|index| {
        let star = CONSTELLATIONS[ORION].star(BELT_STARS[index]);
        with(star, signals.magi_light[index])
    }));
    let figure = &CONSTELLATIONS[signals.figure.unwrap_or(ORION)];
    for end in 0..2 {
        values.add_all::<4, MOST_LINES>(std::array::from_fn(|line| {
            let line = figure.lines.get(line).unwrap_or(&figure.lines[0]);
            with(figure.star(line[end]), 0.0)
        }));
    }
    values.add_all([
        signals.lens,
        signals.comet,
        signals.nova,
        signals.bolt,
        signals.flare,
        [shot.arc, signals.eclipse, 0.0, 0.0],
    ]);
    values.written
}

fn add_craft(values: &mut Values, universe: &Universe, view: &View, monitor: usize) {
    let nothing = Drifter {
        place: NOWHERE,
        ..NO_DRIFTER
    };
    let mut slots = [(nothing, [0.0; 4], [0.0; 4]); MOST_LIVING + 1];
    slots[0].0 = view.signals.drifter;
    let craft = universe
        .craft_on(view)
        .map(|craft| (craft, [0.0; 4], [0.0; 4]));
    let living = universe
        .living_on(monitor, &view.shot)
        .map(|living| (living.drawn, living.tones, living.dance));
    for (slot, shown) in slots[1..].iter_mut().zip(craft.chain(living)) {
        *slot = shown;
    }
    values.add_all(slots.map(|(craft, ..)| craft.place));
    values.add_all(slots.map(|(craft, ..)| craft.turns));
    values.add_all(slots.map(|(_, tones, _)| tones));
    values.add_all(slots.map(|(.., dance)| dance));
}

#[cfg(test)]
mod tests {
    use wgpu::naga::front::glsl::{Frontend, Options};
    use wgpu::naga::valid::{Capabilities, ValidationFlags, Validator};
    use wgpu::naga::{ShaderStage, TypeInner};

    use super::*;

    #[test]
    fn the_shader_compiles_and_its_frame_is_as_large_as_the_values_written() {
        let module = Frontend::default()
            .parse(&Options::from(ShaderStage::Fragment), &shader())
            .unwrap();
        Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap();
        let spans = module
            .types
            .iter()
            .filter_map(|(_, kind)| match kind.inner {
                TypeInner::Struct { span, .. } => Some(span as usize),
                _ => None,
            });
        assert!(spans.max() == Some(size_of::<[f32; FRAME_VALUES]>()));
    }
}
