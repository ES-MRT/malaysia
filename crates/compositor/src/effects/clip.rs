use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, WaylandSurfaceTexture,
};
use smithay::backend::renderer::element::texture::TextureRenderElement;
use smithay::backend::renderer::element::{Element, Id, Kind, RenderElement};
use smithay::backend::renderer::gles::{
    GlesError, GlesFrame, GlesPixelProgram, GlesRenderer, GlesTexProgram, GlesTexture, Uniform,
    UniformName, UniformType,
};
use smithay::backend::renderer::utils::{CommitCounter, DamageSet, OpaqueRegions};
use smithay::backend::renderer::{FrameContext, Renderer, Texture, TextureFilter};
use smithay::utils::user_data::UserDataMap;
use smithay::utils::{Buffer, Physical, Point, Rectangle, Scale, Transform};

use super::{Badge, Shape};

pub fn compile(renderer: &mut GlesRenderer) -> Result<GlesTexProgram, GlesError> {
    renderer.compile_custom_texture_shader(
        concat!(
            include_str!("clip.frag"),
            include_str!("corner/coverage.glsl"),
            include_str!("tone.glsl")
        ),
        &[
            UniformName::new("frame_from_texture", UniformType::_4f),
            UniformName::new("frame_size", UniformType::_2f),
            UniformName::new("radius", UniformType::_1f),
            UniformName::new("curve", UniformType::_4f),
            UniformName::new("rise", UniformType::_1f),
            UniformName::new("decoding", UniformType::_3f),
        ],
    )
}

pub struct Clipped {
    pub(super) surface: WaylandSurfaceRenderElement<GlesRenderer>,
    pub(super) shape: Shape,
    pub(super) origin: Point<i32, Physical>,
    pub(super) factor: f64,
    pub(super) decoding: Option<[f32; 3]>,
    pub(super) program: GlesTexProgram,
    pub(super) fill: GlesPixelProgram,
}

pub(super) fn scaled_about(
    rectangle: Rectangle<i32, Physical>,
    origin: Point<i32, Physical>,
    factor: f64,
) -> Rectangle<f64, Physical> {
    let origin = origin.to_f64();
    Rectangle::new(
        origin + (rectangle.loc.to_f64() - origin).upscale(factor),
        rectangle.size.to_f64().upscale(factor),
    )
}

pub fn round_edges(rectangle: Rectangle<f64, Physical>) -> Rectangle<i32, Physical> {
    Rectangle::from_extremities(
        rectangle.loc.to_i32_round(),
        (rectangle.loc + rectangle.size).to_i32_round(),
    )
}

impl Shape {
    pub(super) fn leaves_whole(
        &self,
        surface: Rectangle<i32, Physical>,
        opaque: &[Rectangle<i32, Physical>],
        factor: f64,
    ) -> bool {
        self.radius == 0.0
            && factor == 1.0
            && self.bounds.contains_rect(surface)
            && opaque
                .iter()
                .any(|region| region.contains_rect(Rectangle::from_size(surface.size)))
    }
}

impl Clipped {
    fn bands_without_corners(&self, origin: Point<i32, Physical>) -> [Rectangle<i32, Physical>; 3] {
        let corner = (self.shape.curve.reach() * self.shape.radius).ceil() as i32;
        let loc = self.shape.bounds.loc - origin;
        let (width, height) = (self.shape.bounds.size.w, self.shape.bounds.size.h);
        let inner_width = (width - 2 * corner).max(0);
        let inner_height = (height - 2 * corner).max(0);
        [
            Rectangle::new(loc + Point::from((0, corner)), (width, inner_height).into()),
            Rectangle::new(loc + Point::from((corner, 0)), (inner_width, corner).into()),
            Rectangle::new(
                loc + Point::from((corner, height - corner)),
                (inner_width, corner).into(),
            ),
        ]
    }
}

impl Element for Clipped {
    fn id(&self) -> &Id {
        self.surface.id()
    }

    fn current_commit(&self) -> CommitCounter {
        self.surface.current_commit()
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        self.surface.src()
    }

    fn transform(&self) -> Transform {
        self.surface.transform()
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        round_edges(scaled_about(
            self.surface.geometry(scale),
            self.origin,
            self.factor,
        ))
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        let surface_location = self.surface.geometry(scale).loc;
        let location = self.geometry(scale).loc;
        self.surface
            .damage_since(scale, commit)
            .into_iter()
            .map(|mut damage| {
                damage.loc += surface_location;
                let mut scaled = scaled_about(damage, self.origin, self.factor).to_i32_up::<i32>();
                scaled.loc -= location;
                scaled
            })
            .collect()
    }

    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        if self.factor != 1.0 {
            return OpaqueRegions::default();
        }
        let bands = self.bands_without_corners(self.surface.geometry(scale).loc);
        self.surface
            .opaque_regions(scale)
            .into_iter()
            .flat_map(|region| bands.map(|band| region.intersection(band)))
            .flatten()
            .filter(|region| !region.is_empty())
            .collect()
    }

    fn alpha(&self) -> f32 {
        self.surface.alpha()
    }

    fn kind(&self) -> Kind {
        self.surface.kind()
    }
}

impl RenderElement<GlesRenderer> for Clipped {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&UserDataMap>,
    ) -> Result<(), GlesError> {
        if let WaylandSurfaceTexture::SolidColor(color) = self.surface.texture() {
            let (id, color, fill) = (self.id().clone(), color.components(), self.fill.clone());
            let mut filled = Badge::new(id, self.shape, color, [0.0; 4], 0.0, 0.0, fill);
            filled.opacity = self.surface.alpha();
            let within = (dst.loc - self.shape.bounds.loc).to_f64();
            let src = Rectangle::new(
                (within.x, within.y).into(),
                (dst.size.w as f64, dst.size.h as f64).into(),
            );
            return filled.draw(frame, src, dst, damage, opaque_regions, cache);
        }
        let (WaylandSurfaceTexture::Texture(texture), Transform::Normal) =
            (self.surface.texture(), self.surface.transform())
        else {
            return self
                .surface
                .draw(frame, src, dst, damage, opaque_regions, cache);
        };
        draw_clipped(
            frame,
            texture,
            (src, dst),
            damage,
            opaque_regions,
            self.surface.alpha(),
            (self.shape, self.decoding, &self.program),
        )
    }
}

pub struct Magnified {
    pub(super) element: TextureRenderElement<GlesTexture>,
    pub(super) texture: GlesTexture,
    pub(super) commit: CommitCounter,
    pub(super) shape: Shape,
    pub(super) program: GlesTexProgram,
}

impl Element for Magnified {
    fn id(&self) -> &Id {
        self.element.id()
    }

    fn current_commit(&self) -> CommitCounter {
        self.commit
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        self.element.src()
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.element.geometry(scale)
    }

    fn kind(&self) -> Kind {
        self.element.kind()
    }
}

impl RenderElement<GlesRenderer> for Magnified {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
        _cache: Option<&UserDataMap>,
    ) -> Result<(), GlesError> {
        frame
            .renderer()
            .as_mut()
            .upscale_filter(TextureFilter::Nearest)?;
        let drawn = draw_clipped(
            frame,
            &self.texture,
            (src, dst),
            damage,
            &[],
            1.0,
            (self.shape, None, &self.program),
        );
        frame
            .renderer()
            .as_mut()
            .upscale_filter(TextureFilter::Linear)?;
        drawn
    }
}

fn draw_clipped(
    frame: &mut GlesFrame<'_, '_>,
    texture: &GlesTexture,
    (src, dst): (Rectangle<f64, Buffer>, Rectangle<i32, Physical>),
    damage: &[Rectangle<i32, Physical>],
    opaque_regions: &[Rectangle<i32, Physical>],
    alpha: f32,
    (shape, decoding, program): (Shape, Option<[f32; 3]>, &GlesTexProgram),
) -> Result<(), GlesError> {
    let texture_size = texture.size().to_f64();
    let dst_per_src_x = dst.size.w as f64 / src.size.w;
    let dst_per_src_y = dst.size.h as f64 / src.size.h;
    let scale_x = (texture_size.w * dst_per_src_x) as f32;
    let scale_y = (texture_size.h * dst_per_src_y) as f32;
    let offset_x = ((dst.loc.x - shape.bounds.loc.x) as f64 - src.loc.x * dst_per_src_x) as f32;
    let offset_y = ((dst.loc.y - shape.bounds.loc.y) as f64 - src.loc.y * dst_per_src_y) as f32;
    let size = shape.bounds.size;
    frame.render_texture_from_to(
        texture,
        src,
        dst,
        damage,
        opaque_regions,
        Transform::Normal,
        alpha,
        Some(program),
        &[
            Uniform::new("frame_from_texture", [scale_x, scale_y, offset_x, offset_y]),
            Uniform::new("frame_size", [size.w as f32, size.h as f32]),
            Uniform::new("radius", shape.radius),
            Uniform::new("curve", shape.curve.bezier),
            Uniform::new("rise", shape.curve.rise),
            Uniform::new("decoding", decoding.unwrap_or_default()),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::super::{Arrow, Curve};
    use super::*;

    #[test]
    fn a_rectangle_scaled_about_its_origin_rounds_both_edges_so_neighbours_stay_adjacent() {
        let origin = Point::from((5, 5));
        let left = Rectangle::new((15, 5).into(), (10, 10).into());
        let right = Rectangle::new((25, 5).into(), (10, 10).into());
        let left = round_edges(scaled_about(left, origin, 0.33));
        let right = round_edges(scaled_about(right, origin, 0.33));
        assert_eq!(left.loc.x + left.size.w, right.loc.x);
    }

    #[test]
    fn a_window_is_left_unclipped_only_square_unscaled_inside_its_frame_and_opaque_in_one_piece() {
        let screen = Rectangle::from_size((1920, 1080).into());
        let shape = Shape {
            bounds: screen,
            radius: 0.0,
            curve: Curve::new(0.0),
            arrow: Arrow::default(),
            turn: 0.0,
        };
        let rounded = Shape {
            radius: 0.5,
            ..shape
        };
        let half = Rectangle::from_size((960, 1080).into());
        let right = Rectangle::new((960, 0).into(), half.size);
        let shadowed = Rectangle::new((-10, 0).into(), (1940, 1080).into());
        assert!(shape.leaves_whole(screen, &[screen], 1.0));
        assert!(shape.leaves_whole(right, &[half], 1.0));
        assert!(!rounded.leaves_whole(screen, &[screen], 1.0));
        assert!(!shape.leaves_whole(screen, &[screen], 0.99));
        assert!(!shape.leaves_whole(shadowed, &[Rectangle::from_size(shadowed.size)], 1.0));
        assert!(!shape.leaves_whole(screen, &[], 1.0));
        assert!(!shape.leaves_whole(screen, &[half, right], 1.0));
    }
}
