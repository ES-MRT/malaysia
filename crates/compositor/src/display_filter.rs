use std::time::Duration;

use config::{
    Accessibility, ColorCorrection, ColorFilter, ColorProfile, Displays, RAMP_STEPS,
    SRGB_COLOR_PROFILE, local_minute, white_at,
};
use ctdesign::Rgba;
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::{Error as DamageError, OutputDamageTracker};
use smithay::backend::renderer::element::{self, Id, Kind, RenderElement, RenderElementStates};
use smithay::backend::renderer::gles::{
    GlesError, GlesFrame, GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName,
    UniformType, ffi,
};
use smithay::backend::renderer::utils::{CommitCounter, DamageSet};
use smithay::backend::renderer::{Bind, Offscreen, Texture};
use smithay::output::{Output, WeakOutput};
use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::utils::user_data::UserDataMap;
use smithay::utils::{Buffer, Physical, Rectangle, Scale, Size, Transform};

use crate::backend::signal::HighRange;
use crate::capture::transformed_size;
use crate::displays::identity;
use crate::protocols::color::{self, Description};
use crate::state::{Backend, Element, State};
use crate::zoom::Zoomed;

type Matrix = [[f32; 3]; 3];

const IDENTITY: Matrix = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

const RAMP_UNIT: i32 = 1;

const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

const PROTAN_CORRECTION: Matrix = [
    [0.622774, 0.377226, 0.0],
    [0.264275, 0.735725, 0.0],
    [0.216821, -0.216821, 1.0],
];
const DEUTAN_CORRECTION: Matrix = [
    [0.288299, 0.711701, 0.0],
    [0.052709, 0.947291, 0.0],
    [-0.257912, 0.257912, 1.0],
];
const TRITAN_CORRECTION: Matrix = [
    [1.0, -0.805712, 0.805712],
    [0.0, 0.378838, 0.621162],
    [0.0, 0.104823, 0.895177],
];

const UNFILTERED: Filter = Filter {
    matrix: IDENTITY,
    inverted: false,
    contrast: 1.0,
};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Filter {
    matrix: Matrix,
    inverted: bool,
    contrast: f32,
}

impl Filter {
    fn chosen(settings: &Accessibility, night: Option<[f32; 3]>) -> Option<Filter> {
        let matrix = match settings.color_filters {
            true => mix(matrix_of(settings), settings.color_filter_intensity),
            false => IDENTITY,
        };
        let filter = Filter {
            matrix: night.map_or(matrix, |tint| warmed(matrix, tint)),
            inverted: settings.invert_colors,
            contrast: settings.display_contrast,
        };
        (filter != UNFILTERED).then_some(filter)
    }
}

fn product(first: Matrix, second: Matrix) -> Matrix {
    std::array::from_fn(|row| {
        std::array::from_fn(|column| (0..3).map(|at| first[row][at] * second[at][column]).sum())
    })
}

fn saturated(saturation: f32) -> Matrix {
    mix([LUMA; 3], 1.0 - saturation)
}

fn matrix_of(settings: &Accessibility) -> Matrix {
    match settings.color_filter {
        ColorFilter::Grayscale => [LUMA; 3],
        ColorFilter::RedGreen => PROTAN_CORRECTION,
        ColorFilter::GreenRed => DEUTAN_CORRECTION,
        ColorFilter::BlueYellow => TRITAN_CORRECTION,
        ColorFilter::ColorTint => {
            let [r, g, b] = settings.color_tint;
            let tint = Rgba { r, g, b, a: 1.0 }.to_linear();
            [[tint.r, 0.0, 0.0], [0.0, tint.g, 0.0], [0.0, 0.0, tint.b]]
        }
    }
}

fn warmed(matrix: Matrix, [r, g, b]: [f32; 3]) -> Matrix {
    let tint = Rgba { r, g, b, a: 1.0 }.to_linear();
    let gains = [tint.r, tint.g, tint.b];
    std::array::from_fn(|row| matrix[row].map(|value| value * gains[row]))
}

fn night_tint() -> Option<[f32; 3]> {
    let night = Displays::load().night_shift;
    let (minute, now) = local_minute();
    night.on(minute, now).then(|| night.tint())
}

pub fn follow_night_shift(handle: &LoopHandle<'static, State>) {
    let minute = Duration::from_secs(60);
    let checked = handle.insert_source(Timer::from_duration(minute), move |_, _, state| {
        state.choose_display_filter(&Accessibility::load());
        TimeoutAction::ToDuration(minute)
    });
    if let Err(error) = checked {
        tracing::warn!(%error, "night shift is not followed");
    }
}

fn mix(matrix: Matrix, amount: f32) -> Matrix {
    std::array::from_fn(|row| {
        std::array::from_fn(|column| {
            IDENTITY[row][column] + (matrix[row][column] - IDENTITY[row][column]) * amount
        })
    })
}

pub fn compile(renderer: &mut GlesRenderer) -> Result<GlesTexProgram, GlesError> {
    renderer.compile_custom_texture_shader(
        concat!(
            include_str!("display_filter.frag"),
            include_str!("effects/tone.glsl")
        ),
        &[
            UniformName::new("red", UniformType::_3f),
            UniformName::new("green", UniformType::_3f),
            UniformName::new("blue", UniformType::_3f),
            UniformName::new("inverted", UniformType::_1f),
            UniformName::new("contrast", UniformType::_1f),
            UniformName::new("profiled", UniformType::_1f),
            UniformName::new("profile_red", UniformType::_3f),
            UniformName::new("profile_green", UniformType::_3f),
            UniformName::new("profile_blue", UniformType::_3f),
            UniformName::new("ramp", UniformType::_1i),
            UniformName::new("ramp_steps", UniformType::_1f),
            UniformName::new("high_range", UniformType::_2f),
        ],
    )
}

#[derive(Clone)]
struct Correction {
    matrix: Matrix,
    ramp: GlesTexture,
}

impl Correction {
    fn new(
        renderer: &mut GlesRenderer,
        correction: &ColorCorrection,
    ) -> Result<Correction, GlesError> {
        let texture = renderer.with_context(|gl| unsafe {
            let mut texture = 0;
            gl.GenTextures(1, &mut texture);
            gl.BindTexture(ffi::TEXTURE_2D, texture);
            gl.TexImage2D(
                ffi::TEXTURE_2D,
                0,
                ffi::RGBA16F as i32,
                RAMP_STEPS as i32,
                1,
                0,
                ffi::RGBA,
                ffi::FLOAT,
                correction.ramp.as_ptr().cast(),
            );
            for (parameter, value) in [
                (ffi::TEXTURE_MIN_FILTER, ffi::LINEAR),
                (ffi::TEXTURE_MAG_FILTER, ffi::LINEAR),
                (ffi::TEXTURE_WRAP_S, ffi::CLAMP_TO_EDGE),
                (ffi::TEXTURE_WRAP_T, ffi::CLAMP_TO_EDGE),
            ] {
                gl.TexParameteri(ffi::TEXTURE_2D, parameter, value as i32);
            }
            gl.BindTexture(ffi::TEXTURE_2D, 0);
            texture
        })?;
        let size = Size::from((RAMP_STEPS as i32, 1));
        let ramp =
            unsafe { GlesTexture::from_raw(renderer, Some(ffi::RGBA16F), true, texture, size) };
        Ok(Correction {
            matrix: correction.matrix,
            ramp,
        })
    }
}

struct Profiled {
    output: WeakOutput,
    choice: String,
    saturation: f32,
    temperature: f32,
    correction: Option<Correction>,
    high_range: Option<HighRange>,
}

struct Target {
    output: WeakOutput,
    texture: GlesTexture,
    damage: OutputDamageTracker,
    scale: f64,
    id: Id,
    commit: CommitCounter,
    view: Rectangle<f64, Buffer>,
}

impl Target {
    fn new(
        renderer: &mut GlesRenderer,
        output: &Output,
        size: Size<i32, Physical>,
        scale: f64,
        high_range: bool,
    ) -> Result<Target, GlesError> {
        let format = match high_range {
            true => Fourcc::Abgr16161616f,
            false => Fourcc::Abgr8888,
        };
        Ok(Target {
            output: output.downgrade(),
            texture: renderer.create_buffer(format, Size::from((size.w, size.h)))?,
            damage: OutputDamageTracker::new(size, scale, Transform::Normal),
            scale,
            id: Id::new(),
            commit: CommitCounter::default(),
            view: Rectangle::default(),
        })
    }

    fn fits(&self, size: Size<i32, Physical>, scale: f64) -> bool {
        self.texture.size() == Size::from((size.w, size.h)) && self.scale == scale
    }

    fn draw(
        &mut self,
        renderer: &mut GlesRenderer,
        elements: &[Element],
    ) -> Result<(RenderElementStates, DamageSet<i32, Physical>), DamageError<GlesError>> {
        let mut framebuffer = renderer
            .bind(&mut self.texture)
            .map_err(DamageError::Rendering)?;
        let drawn = self.damage.render_output(
            renderer,
            &mut framebuffer,
            1,
            elements,
            design::DESKTOP_BACKGROUND.premultiplied(),
        )?;
        let damage: DamageSet<_, _> = drawn.damage.into_iter().flatten().copied().collect();
        if !damage.is_empty() {
            self.commit.increment();
        }
        Ok((drawn.states, damage))
    }
}

pub struct DisplayFilter {
    filter: Option<Filter>,
    targets: Vec<Target>,
    profiled: Vec<Profiled>,
}

impl DisplayFilter {
    pub fn new(settings: &Accessibility) -> DisplayFilter {
        DisplayFilter {
            filter: Filter::chosen(settings, night_tint()),
            targets: Vec::new(),
            profiled: Vec::new(),
        }
    }

    pub fn element(
        &mut self,
        renderer: &mut GlesRenderer,
        program: &GlesTexProgram,
        output: &Output,
        zoomed: Option<Zoomed>,
        elements: &[Element],
    ) -> Option<(Element, RenderElementStates)> {
        let profiled = self
            .profiled
            .iter()
            .find(|profiled| profiled.output == *output);
        let high_range = profiled.and_then(|profiled| profiled.high_range);
        let correction = profiled
            .filter(|_| high_range.is_none())
            .and_then(|profiled| profiled.correction.clone());
        let (saturation, temperature) = profiled.map_or((1.0, 0.0), |profiled| {
            (profiled.saturation, profiled.temperature)
        });
        if self.filter.is_none()
            && zoomed.is_none()
            && correction.is_none()
            && high_range.is_none()
            && saturation == 1.0
            && temperature == 0.0
        {
            self.targets.retain(|target| target.output != *output);
            return None;
        }
        let size = transformed_size(output)?;
        let scale = output.current_scale().fractional_scale();
        self.targets.retain(|target| {
            target
                .output
                .upgrade()
                .is_some_and(|kept| kept != *output || target.fits(size, scale))
        });
        if !self.targets.iter().any(|target| target.output == *output) {
            let target = Target::new(renderer, output, size, scale, high_range.is_some())
                .inspect_err(|error| tracing::warn!(%error, "the display filter is off"))
                .ok()?;
            self.targets.push(target);
        }
        let target = self
            .targets
            .iter_mut()
            .find(|target| target.output == *output)?;
        let (states, mut drawn) = target
            .draw(renderer, elements)
            .inspect_err(|error| tracing::warn!(%error, "the display filter is off"))
            .ok()?;
        let picture = target.texture.size().to_f64();
        let view = zoomed.map_or(Rectangle::from_size(picture), |zoomed| zoomed.view(picture));
        let moved = std::mem::replace(&mut target.view, view) != view;
        if moved {
            target.commit.increment();
        }
        if moved || zoomed.is_some() && !drawn.is_empty() {
            drawn = DamageSet::from_slice(&[Rectangle::from_size(size)]);
        }
        let filter = self.filter.unwrap_or(UNFILTERED);
        let filtered = Filtered {
            id: target.id.clone(),
            commit: target.commit,
            drawn,
            texture: target.texture.clone(),
            program: program.clone(),
            filter: Filter {
                matrix: warmed(
                    product(filter.matrix, saturated(saturation)),
                    white_at(temperature),
                ),
                ..filter
            },
            correction,
            high_range,
            view,
        };
        Some((Element::Filtered(filtered), states))
    }
}

impl State {
    pub fn choose_display_filter(&mut self, settings: &Accessibility) {
        let filter = Filter::chosen(settings, night_tint());
        if filter != self.display_filter.filter {
            self.display_filter.filter = filter;
            self.display_filter.targets.clear();
            self.needs_redraw = true;
        }
    }

    pub fn choose_color_profiles(&mut self) {
        let displays = Displays::load();
        self.display_filter
            .profiled
            .retain(|profiled| profiled.output.upgrade().is_some());
        for index in 0..self.frames.len() {
            let output = self.frames[index].output.clone();
            let identity = identity(&output);
            let choice = displays
                .color_profile_of(&identity, &output.name())
                .unwrap_or_else(|| SRGB_COLOR_PROFILE.to_owned());
            let saturation = displays.saturation_of(&identity, &output.name());
            let temperature = displays.temperature_of(&identity, &output.name());
            let high_range = match &self.backend {
                Backend::Drm(drm) => drm.high_range(&output),
                Backend::Winit(_) => None,
            };
            let description = high_range.map_or_else(Description::default, |range| {
                Description::high_range(range.white, range.peak)
            });
            color::describe(&output, description);
            let filter = &mut self.display_filter;
            if let Some(known) = filter
                .profiled
                .iter_mut()
                .find(|known| known.output == output && known.choice == choice)
            {
                let wanted = (saturation, temperature, high_range);
                if (known.saturation, known.temperature, known.high_range) != wanted {
                    (known.saturation, known.temperature, known.high_range) = wanted;
                    filter.targets.retain(|target| target.output != output);
                    self.needs_redraw = true;
                }
                continue;
            }
            let own = match &self.backend {
                Backend::Drm(drm) => drm.color_profile(&output),
                Backend::Winit(_) => None,
            };
            let profile = ColorProfile::chosen(&choice, own);
            if profile.is_none() && choice != SRGB_COLOR_PROFILE {
                tracing::warn!(output = output.name(), choice, "color profile not read");
            }
            let correction =
                profile
                    .and_then(|profile| profile.correction())
                    .and_then(|correction| {
                        Correction::new(self.backend.renderer(), &correction)
                            .inspect_err(
                                |error| tracing::warn!(%error, "color profile not applied"),
                            )
                            .ok()
                    });
            tracing::info!(
                output = output.name(),
                choice,
                corrected = correction.is_some(),
                "color profile chosen"
            );
            let filter = &mut self.display_filter;
            filter.targets.retain(|target| target.output != output);
            filter.profiled.retain(|known| known.output != output);
            filter.profiled.push(Profiled {
                output: output.downgrade(),
                choice,
                saturation,
                temperature,
                correction,
                high_range,
            });
            self.needs_redraw = true;
        }
    }
}

pub struct Filtered {
    id: Id,
    commit: CommitCounter,
    drawn: DamageSet<i32, Physical>,
    texture: GlesTexture,
    program: GlesTexProgram,
    filter: Filter,
    correction: Option<Correction>,
    high_range: Option<HighRange>,
    view: Rectangle<f64, Buffer>,
}

impl element::Element for Filtered {
    fn id(&self) -> &Id {
        &self.id
    }

    fn current_commit(&self) -> CommitCounter {
        self.commit
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        self.view
    }

    fn geometry(&self, _scale: Scale<f64>) -> Rectangle<i32, Physical> {
        let size = self.texture.size();
        Rectangle::from_size(Size::from((size.w, size.h)))
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        match self.commit.distance(commit) {
            Some(0) => DamageSet::default(),
            Some(1) => DamageSet::from_slice(&self.drawn),
            _ => DamageSet::from_slice(&[self.geometry(scale)]),
        }
    }

    fn kind(&self) -> Kind {
        Kind::Unspecified
    }
}

impl RenderElement<GlesRenderer> for Filtered {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        _cache: Option<&UserDataMap>,
    ) -> Result<(), GlesError> {
        let [red, green, blue] = self.filter.matrix;
        let [profile_red, profile_green, profile_blue] = self
            .correction
            .as_ref()
            .map_or(IDENTITY, |correction| correction.matrix);
        let high_range = self
            .high_range
            .map_or([0.0; 2], |HighRange { white, peak }| {
                [white, peak].map(f32::from)
            });
        if let Some(correction) = &self.correction {
            frame.with_context(|gl| unsafe {
                gl.ActiveTexture(ffi::TEXTURE0 + RAMP_UNIT as u32);
                gl.BindTexture(ffi::TEXTURE_2D, correction.ramp.tex_id());
                gl.ActiveTexture(ffi::TEXTURE0);
            })?;
        }
        frame.render_texture_from_to(
            &self.texture,
            src,
            dst,
            damage,
            opaque_regions,
            Transform::Normal,
            1.0,
            Some(&self.program),
            &[
                Uniform::new("red", red),
                Uniform::new("green", green),
                Uniform::new("blue", blue),
                Uniform::new("inverted", f32::from(u8::from(self.filter.inverted))),
                Uniform::new("contrast", self.filter.contrast),
                Uniform::new("profiled", f32::from(u8::from(self.correction.is_some()))),
                Uniform::new("profile_red", profile_red),
                Uniform::new("profile_green", profile_green),
                Uniform::new("profile_blue", profile_blue),
                Uniform::new("ramp", RAMP_UNIT),
                Uniform::new("ramp_steps", RAMP_STEPS as f32),
                Uniform::new("high_range", high_range),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded([r, g, b]: [f32; 3]) -> [f32; 3] {
        let encoded = Rgba::from_linear(Rgba { r, g, b, a: 1.0 });
        [encoded.r, encoded.g, encoded.b]
    }

    fn shown(filter: Filter, [r, g, b]: [f32; 3]) -> [f32; 3] {
        let linear = Rgba { r, g, b, a: 1.0 }.to_linear();
        encoded(
            filter.matrix.map(|row| {
                (row[0] * linear.r + row[1] * linear.g + row[2] * linear.b).clamp(0.0, 1.0)
            }),
        )
        .map(|channel| {
            let channel = if filter.inverted {
                1.0 - channel
            } else {
                channel
            };
            ((channel - 0.5) * filter.contrast + 0.5).clamp(0.0, 1.0)
        })
    }

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3)
    }

    fn filtered(color_filter: ColorFilter, intensity: f32) -> Filter {
        Filter::chosen(
            &Accessibility {
                color_filters: true,
                color_filter,
                color_filter_intensity: intensity,
                ..Accessibility::default()
            },
            None,
        )
        .unwrap()
    }

    #[test]
    fn the_default_settings_need_no_filter_pass() {
        assert_eq!(Filter::chosen(&Accessibility::default(), None), None);
    }

    #[test]
    fn every_colour_blindness_filter_keeps_greys_and_changes_orange_and_grayscale_turns_red_into_its_luma()
     {
        for color_filter in ColorFilter::ALL
            .into_iter()
            .filter(|filter| *filter != ColorFilter::ColorTint)
        {
            let filter = filtered(color_filter, 1.0);
            assert!(close(shown(filter, [0.5; 3]), [0.5; 3]), "{color_filter:?}");
            assert!(
                !close(shown(filter, [1.0, 0.5, 0.0]), [1.0, 0.5, 0.0]),
                "{color_filter:?}"
            );
        }
        assert!(close(
            shown(filtered(ColorFilter::Grayscale, 1.0), [1.0, 0.0, 0.0]),
            encoded([LUMA[0]; 3])
        ));
    }

    #[test]
    fn intensity_blends_the_filter_with_the_original_colour() {
        let half = filtered(ColorFilter::Grayscale, 0.5);
        let red = 0.5 * LUMA[0];
        assert!(close(
            shown(half, [1.0, 0.0, 0.0]),
            encoded([0.5 + red, red, red])
        ));
    }

    #[test]
    fn saturation_keeps_greys_and_does_not_show_under_grayscale() {
        for amount in [0.0, 0.5, 2.0] {
            let vivid = Filter {
                matrix: saturated(amount),
                ..UNFILTERED
            };
            assert!(close(shown(vivid, [0.5; 3]), [0.5; 3]));
        }
        let gray = product([LUMA; 3], saturated(2.0));
        for (row, luma) in gray.iter().zip([LUMA; 3]) {
            assert!(close(*row, luma));
        }
        assert_eq!(saturated(1.0), IDENTITY);
    }

    #[test]
    fn colour_tint_turns_white_into_the_tint_and_keeps_black() {
        let filter = Filter::chosen(
            &Accessibility {
                color_filters: true,
                color_filter: ColorFilter::ColorTint,
                color_tint: [1.0, 0.5, 0.0],
                ..Accessibility::default()
            },
            None,
        )
        .unwrap();
        assert!(close(shown(filter, [1.0; 3]), [1.0, 0.5, 0.0]));
        assert!(close(shown(filter, [0.0; 3]), [0.0; 3]));
    }

    #[test]
    fn invert_and_contrast_work_around_middle_grey() {
        let filter = Filter::chosen(
            &Accessibility {
                invert_colors: true,
                display_contrast: 2.0,
                ..Accessibility::default()
            },
            None,
        )
        .unwrap();
        assert!(close(shown(filter, [0.0, 0.5, 0.75]), [1.0, 0.5, 0.0]));
    }
}
