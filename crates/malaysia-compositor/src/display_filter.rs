use std::convert::Infallible;

use malaysia_config::{Accessibility, ColorFilter};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::{Error as DamageError, OutputDamageTracker};
use smithay::backend::renderer::element::texture::{TextureRenderBuffer, TextureRenderElement};
use smithay::backend::renderer::element::{self, Id, Kind, RenderElement, RenderElementStates};
use smithay::backend::renderer::gles::{
    GlesError, GlesFrame, GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName,
    UniformType,
};
use smithay::backend::renderer::utils::{CommitCounter, DamageSet};
use smithay::backend::renderer::{Bind, Offscreen, Texture};
use smithay::output::Output;
use smithay::utils::user_data::UserDataMap;
use smithay::utils::{Buffer, Physical, Point, Rectangle, Scale, Size, Transform};

use crate::state::{Element, State};

type Matrix = [[f32; 3]; 3];

const IDENTITY: Matrix = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

const PROTANOPIA: Matrix = [
    [0.152286, 1.052583, -0.204868],
    [0.114503, 0.786281, 0.099216],
    [-0.003882, -0.048116, 1.051998],
];
const DEUTERANOPIA: Matrix = [
    [0.367322, 0.860646, -0.227968],
    [0.280085, 0.672501, 0.047413],
    [-0.011820, 0.042940, 0.968881],
];
const TRITANOPIA: Matrix = [
    [1.255528, -0.076749, -0.178779],
    [-0.078411, 0.930809, 0.147602],
    [0.004733, 0.691367, 0.303900],
];

const SHIFT_RED_GREEN: Matrix = [[0.0, 0.0, 0.0], [0.7, 1.0, 0.0], [0.7, 0.0, 1.0]];
const SHIFT_BLUE_YELLOW: Matrix = [[1.0, 0.0, 0.7], [0.0, 1.0, 0.7], [0.0, 0.0, 0.0]];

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
    fn chosen(settings: &Accessibility) -> Option<Filter> {
        let filter = Filter {
            matrix: match settings.color_filters {
                true => mix(
                    matrix_of(settings.color_filter),
                    settings.color_filter_intensity,
                ),
                false => IDENTITY,
            },
            inverted: settings.invert_colors,
            contrast: settings.display_contrast,
        };
        (filter != UNFILTERED).then_some(filter)
    }
}

fn matrix_of(filter: ColorFilter) -> Matrix {
    match filter {
        ColorFilter::Grayscale => [LUMA; 3],
        ColorFilter::RedGreen => daltonize(PROTANOPIA, SHIFT_RED_GREEN),
        ColorFilter::GreenRed => daltonize(DEUTERANOPIA, SHIFT_RED_GREEN),
        ColorFilter::BlueYellow => daltonize(TRITANOPIA, SHIFT_BLUE_YELLOW),
    }
}

fn daltonize(simulation: Matrix, shift: Matrix) -> Matrix {
    std::array::from_fn(|row| {
        std::array::from_fn(|column| {
            let lost = |k: usize| IDENTITY[k][column] - simulation[k][column];
            IDENTITY[row][column] + (0..3).map(|k| shift[row][k] * lost(k)).sum::<f32>()
        })
    })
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
        include_str!("display_filter.frag"),
        &[
            UniformName::new("red", UniformType::_3f),
            UniformName::new("green", UniformType::_3f),
            UniformName::new("blue", UniformType::_3f),
            UniformName::new("inverted", UniformType::_1f),
            UniformName::new("contrast", UniformType::_1f),
        ],
    )
}

struct Target {
    output: Output,
    texture: GlesTexture,
    buffer: TextureRenderBuffer<GlesTexture>,
    damage: OutputDamageTracker,
    scale: f64,
}

impl Target {
    fn new(
        renderer: &mut GlesRenderer,
        output: &Output,
        size: Size<i32, Physical>,
        scale: f64,
    ) -> Result<Target, GlesError> {
        let texture: GlesTexture =
            renderer.create_buffer(Fourcc::Abgr8888, Size::from((size.w, size.h)))?;
        Ok(Target {
            output: output.clone(),
            buffer: TextureRenderBuffer::from_texture(
                renderer,
                texture.clone(),
                1,
                Transform::Normal,
                None,
            ),
            texture,
            damage: OutputDamageTracker::new(size, scale, Transform::Normal),
            scale,
        })
    }

    fn fits(&self, size: Size<i32, Physical>, scale: f64) -> bool {
        self.texture.size() == Size::from((size.w, size.h)) && self.scale == scale
    }

    fn draw(
        &mut self,
        renderer: &mut GlesRenderer,
        elements: &[Element],
    ) -> Result<RenderElementStates, DamageError<GlesError>> {
        let mut framebuffer = renderer
            .bind(&mut self.texture)
            .map_err(DamageError::Rendering)?;
        let drawn = self.damage.render_output(
            renderer,
            &mut framebuffer,
            1,
            elements,
            ctdesign::DESKTOP_BACKGROUND.premultiplied(),
        )?;
        let damage: Vec<Rectangle<i32, Buffer>> = drawn
            .damage
            .into_iter()
            .flatten()
            .map(|damage| {
                Rectangle::new(
                    (damage.loc.x, damage.loc.y).into(),
                    (damage.size.w, damage.size.h).into(),
                )
            })
            .collect();
        let Ok(()) = self.buffer.render().draw(|_| Ok::<_, Infallible>(damage));
        Ok(drawn.states)
    }
}

pub struct DisplayFilter {
    filter: Option<Filter>,
    targets: Vec<Target>,
}

impl DisplayFilter {
    pub fn new(settings: &Accessibility) -> DisplayFilter {
        DisplayFilter {
            filter: Filter::chosen(settings),
            targets: Vec::new(),
        }
    }

    pub fn element(
        &mut self,
        renderer: &mut GlesRenderer,
        program: &GlesTexProgram,
        output: &Output,
        elements: &[Element],
    ) -> Option<(Element, RenderElementStates)> {
        let filter = self.filter?;
        let size = output.current_mode()?.size;
        let scale = output.current_scale().fractional_scale();
        self.targets
            .retain(|target| target.output != *output || target.fits(size, scale));
        if !self.targets.iter().any(|target| target.output == *output) {
            let target = Target::new(renderer, output, size, scale)
                .inspect_err(|error| tracing::warn!(%error, "the display filter is off"))
                .ok()?;
            self.targets.push(target);
        }
        let target = self
            .targets
            .iter_mut()
            .find(|target| target.output == *output)?;
        let states = target
            .draw(renderer, elements)
            .inspect_err(|error| tracing::warn!(%error, "the display filter is off"))
            .ok()?;
        let area = size.to_f64().to_logical(scale).to_i32_round();
        let element = TextureRenderElement::from_texture_render_buffer(
            Point::default(),
            &target.buffer,
            None,
            None,
            Some(area),
            Kind::Unspecified,
        );
        let filtered = Filtered {
            element,
            texture: target.texture.clone(),
            program: program.clone(),
            filter,
        };
        Some((Element::Filtered(filtered), states))
    }
}

impl State {
    pub fn choose_display_filter(&mut self, settings: &Accessibility) {
        let filter = Filter::chosen(settings);
        if filter != self.display_filter.filter {
            self.display_filter.filter = filter;
            self.display_filter.targets.clear();
            self.needs_redraw = true;
        }
    }
}

pub struct Filtered {
    element: TextureRenderElement<GlesTexture>,
    texture: GlesTexture,
    program: GlesTexProgram,
    filter: Filter,
}

impl element::Element for Filtered {
    fn id(&self) -> &Id {
        self.element.id()
    }

    fn current_commit(&self) -> CommitCounter {
        self.element.current_commit()
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        self.element.src()
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.element.geometry(scale)
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        self.element.damage_since(scale, commit)
    }

    fn kind(&self) -> Kind {
        self.element.kind()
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
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(filter: Filter, rgb: [f32; 3]) -> [f32; 3] {
        filter.matrix.map(|row| {
            let channel = (row[0] * rgb[0] + row[1] * rgb[1] + row[2] * rgb[2]).clamp(0.0, 1.0);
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
        Filter::chosen(&Accessibility {
            color_filters: true,
            color_filter,
            color_filter_intensity: intensity,
            ..Accessibility::default()
        })
        .unwrap()
    }

    #[test]
    fn the_default_settings_need_no_filter_pass() {
        assert_eq!(Filter::chosen(&Accessibility::default()), None);
    }

    #[test]
    fn every_colour_filter_keeps_greys_and_changes_red_and_grayscale_turns_red_into_its_luma() {
        for color_filter in ColorFilter::ALL {
            let filter = filtered(color_filter, 1.0);
            assert!(close(shown(filter, [0.5; 3]), [0.5; 3]), "{color_filter:?}");
            assert!(
                !close(shown(filter, [1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]),
                "{color_filter:?}"
            );
        }
        assert!(close(
            shown(filtered(ColorFilter::Grayscale, 1.0), [1.0, 0.0, 0.0]),
            [LUMA[0]; 3]
        ));
    }

    #[test]
    fn intensity_blends_the_filter_with_the_original_colour() {
        let half = filtered(ColorFilter::Grayscale, 0.5);
        let red = 0.5 * LUMA[0];
        assert!(close(shown(half, [1.0, 0.0, 0.0]), [0.5 + red, red, red]));
    }

    #[test]
    fn invert_and_contrast_work_around_middle_grey() {
        let filter = Filter::chosen(&Accessibility {
            invert_colors: true,
            display_contrast: 2.0,
            ..Accessibility::default()
        })
        .unwrap();
        assert!(close(shown(filter, [0.0, 0.5, 0.75]), [1.0, 0.5, 0.0]));
    }
}
