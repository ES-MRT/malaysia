use std::cell::{Cell, RefCell};
use std::rc::Rc;

use smithay::backend::renderer::element::{Element, Id, RenderElement};
use smithay::backend::renderer::gles::{
    GlesError, GlesFrame, GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName,
    UniformType, ffi,
};
use smithay::backend::renderer::utils::{CommitCounter, DamageSet};
use smithay::backend::renderer::{Frame, FrameContext, Texture};
use smithay::utils::user_data::UserDataMap;
use smithay::utils::{Buffer, Physical, Point, Rectangle, Scale, Size, Transform};

use super::{
    Material, Pass, STRIP, Textures, blur_pass, copy, halve, levels, on_framebuffer, reduced,
    sampled, texel, texture,
};
use crate::effects::Shape;
use crate::effects::screen_frame::{Bump, GROUNDS, Outline};
use crate::workspaces::axis::Axis;

const KEPT_PICTURES: usize = 4;

thread_local! {
    static DRAWN: RefCell<Areas> = const { RefCell::new(Vec::new()) };
}

pub type Areas = Vec<Rectangle<i32, Physical>>;

struct Picture {
    transform: Transform,
    size: Size<i32, Physical>,
    captured: bool,
    sharp: GlesTexture,
    across: GlesTexture,
    blurred: GlesTexture,
}

pub struct Kept {
    pub rings: [Piece; 2],
    pub grounds: [Id; GROUNDS],
    pub seen: Cell<Option<(Outline, CommitCounter, f32)>>,
    pub commit: Cell<CommitCounter>,
    pub unsettled: Cell<bool>,
    pictures: RefCell<Vec<Picture>>,
}

pub struct Piece {
    pub id: Id,
    pub areas: RefCell<Areas>,
    pub areas_before: RefCell<Areas>,
}

impl Kept {
    pub fn new() -> Kept {
        Kept {
            rings: std::array::from_fn(|_| Piece {
                id: Id::new(),
                areas: RefCell::default(),
                areas_before: RefCell::default(),
            }),
            grounds: std::array::from_fn(|_| Id::new()),
            seen: Cell::default(),
            commit: Cell::default(),
            unsettled: Cell::default(),
            pictures: RefCell::default(),
        }
    }
}

pub struct Ground {
    pub(in crate::effects) id: Id,
    pub(in crate::effects) area: Rectangle<i32, Physical>,
    pub(in crate::effects) kept: Rc<Kept>,
    pub(in crate::effects) blur: Pass,
}

pub struct Ring {
    pub(in crate::effects) piece: usize,
    pub(in crate::effects) commit: CommitCounter,
    pub(in crate::effects) screen: Rectangle<i32, Physical>,
    pub(in crate::effects) hollow: Shape,
    pub(in crate::effects) copies: [f32; 2],
    pub(in crate::effects) axis: Axis,
    pub(in crate::effects) bump: Option<Bump>,
    pub(in crate::effects) grounds: [Rectangle<i32, Physical>; GROUNDS],
    pub(in crate::effects) corner: i32,
    pub(in crate::effects) material: Material,
    pub(in crate::effects) opacity: f32,
    pub(in crate::effects) scale: f64,
    pub(in crate::effects) kept: Rc<Kept>,
    pub(in crate::effects) program: GlesTexProgram,
    pub(in crate::effects) gathered: Option<Pass>,
    pub(in crate::effects) probing: Rc<Cell<bool>>,
}

pub fn compile(renderer: &mut GlesRenderer) -> Result<GlesTexProgram, GlesError> {
    renderer.compile_custom_texture_shader(
        concat!(
            include_str!("ring.frag"),
            include_str!("../corner/coverage.glsl")
        ),
        &[
            UniformName::new("texel", UniformType::_2f),
            UniformName::new("valid", UniformType::_2f),
            UniformName::new("saturation", UniformType::_1f),
            UniformName::new("veil", UniformType::_4f),
            UniformName::new("cap", UniformType::_1f),
            UniformName::new("frame_origin", UniformType::_2f),
            UniformName::new("frame_across", UniformType::_2f),
            UniformName::new("frame_down", UniformType::_2f),
            UniformName::new("hollow", UniformType::_4f),
            UniformName::new("radius", UniformType::_1f),
            UniformName::new("curve", UniformType::_4f),
            UniformName::new("rise", UniformType::_1f),
            UniformName::new("copies", UniformType::_2f),
            UniformName::new("along", UniformType::_2f),
            UniformName::new("span", UniformType::_1f),
            UniformName::new("bump", UniformType::_4f),
            UniformName::new("bump_radius", UniformType::_1f),
            UniformName::new("joint", UniformType::_1f),
        ],
    )
}

fn picture<'p>(
    frame: &mut GlesFrame<'_, '_>,
    pictures: &'p mut Vec<Picture>,
) -> Result<&'p mut Picture, GlesError> {
    let (transform, size) = (frame.transformation(), frame.output_size());
    let found = pictures
        .iter()
        .position(|picture| picture.transform == transform && picture.size == size);
    let at = match found {
        Some(at) => at,
        None => {
            let small = reduced(transform.transform_size(size), STRIP.halvings);
            let mut renderer = frame.renderer();
            let mut made = || texture(renderer.as_mut(), small);
            let picture = Picture {
                transform,
                size,
                captured: false,
                sharp: made()?,
                across: made()?,
                blurred: made()?,
            };
            pictures.truncate(KEPT_PICTURES - 1);
            pictures.insert(0, picture);
            0
        }
    };
    Ok(&mut pictures[at])
}

fn shrunk(area: Rectangle<i32, Physical>, whole: Size<i32, Physical>) -> Rectangle<i32, Physical> {
    let size = reduced(area.size, STRIP.halvings);
    let along = |start: i32, length: i32, small: i32, limit: i32| {
        let middle = (f64::from(start) + f64::from(length) / 2.0) / f64::from(1 << STRIP.halvings);
        let start = (middle - f64::from(small) / 2.0).round() as i32;
        start.min(limit - small).max(0)
    };
    Rectangle::new(
        (
            along(area.loc.x, area.size.w, size.w, whole.w),
            along(area.loc.y, area.size.h, size.h, whole.h),
        )
            .into(),
        size,
    )
}

fn pixels_in(areas: &[Rectangle<i32, Physical>]) -> i32 {
    areas.iter().map(|area| area.size.w * area.size.h).sum()
}

fn gather(
    gl: &ffi::Gles2,
    pass: &Pass,
    picture: &Picture,
    grounds: [Rectangle<i32, Physical>; GROUNDS],
    (small, margin, sigma): (Size<i32, Physical>, i32, f32),
) {
    let [source, target] = pass.framebuffers;
    let attach = |at: ffi::types::GLenum, framebuffer, texture: &GlesTexture| unsafe {
        gl.BindFramebuffer(at, framebuffer);
        gl.FramebufferTexture2D(
            at,
            ffi::COLOR_ATTACHMENT0,
            ffi::TEXTURE_2D,
            texture.tex_id(),
            0,
        );
    };
    for emptied in [&picture.across, &picture.blurred] {
        attach(ffi::FRAMEBUFFER, target, emptied);
        unsafe {
            gl.ClearColor(0.0, 0.0, 0.0, 0.0);
            gl.Clear(ffi::COLOR_BUFFER_BIT);
        }
    }
    attach(ffi::READ_FRAMEBUFFER, source, &picture.sharp);
    let grounds = grounds.into_iter().filter(|ground| !ground.is_empty());
    for ground in grounds.clone() {
        copy(gl, target, ground, &picture.blurred, ground, ffi::NEAREST);
    }
    let mut scissor = [0; 4];
    unsafe {
        gl.GetIntegerv(ffi::SCISSOR_BOX, scissor.as_mut_ptr());
        gl.Enable(ffi::SCISSOR_TEST);
    }
    for (from, into, direction) in [
        (&picture.blurred, &picture.across, [1.0, 0.0]),
        (&picture.across, &picture.blurred, [0.0, 1.0]),
    ] {
        for ground in grounds.clone() {
            unsafe {
                gl.Scissor(
                    ground.loc.x - margin,
                    ground.loc.y - margin,
                    ground.size.w + 2 * margin,
                    ground.size.h + 2 * margin,
                );
            }
            let whole = Rectangle::from_size(small);
            blur_pass(gl, from, into, whole, direction, sigma, pass);
        }
    }
    unsafe {
        gl.Disable(ffi::SCISSOR_TEST);
        gl.Scissor(scissor[0], scissor[1], scissor[2], scissor[3]);
    }
}

impl Element for Ground {
    fn id(&self) -> &Id {
        &self.id
    }

    fn current_commit(&self) -> CommitCounter {
        CommitCounter::default()
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        Rectangle::from_size((self.area.size.w as f64, self.area.size.h as f64).into())
    }

    fn geometry(&self, _scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.area
    }

    fn is_framebuffer_effect(&self) -> bool {
        true
    }
}

impl RenderElement<GlesRenderer> for Ground {
    fn capture_framebuffer(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        _src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        cache: &UserDataMap,
    ) -> Result<(), GlesError> {
        let Some((visible, _)) = on_framebuffer(frame, dst) else {
            return Ok(());
        };
        let mut slot = cache
            .get_or_insert(|| RefCell::new(None::<Textures>))
            .borrow_mut();
        let Some(textures) = levels(frame, visible, &mut slot, STRIP.halvings)? else {
            return Ok(());
        };
        let mut pictures = self.kept.pictures.borrow_mut();
        let picture = picture(frame, &mut pictures)?;
        picture.captured = true;
        let whole = reduced(
            picture.transform.transform_size(picture.size),
            STRIP.halvings,
        );
        let blur = &self.blur;
        frame.with_context(|gl| {
            blur.within(gl, || {
                halve(gl, blur, visible, &textures.levels);
                copy(
                    gl,
                    blur.framebuffers[STRIP.halvings % 2],
                    Rectangle::from_size(reduced(visible.size, STRIP.halvings)),
                    &picture.sharp,
                    shrunk(visible, whole),
                    ffi::NEAREST,
                );
            })
        })
    }

    fn draw(
        &self,
        _frame: &mut GlesFrame<'_, '_>,
        _src: Rectangle<f64, Buffer>,
        _dst: Rectangle<i32, Physical>,
        _damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
        _cache: Option<&UserDataMap>,
    ) -> Result<(), GlesError> {
        Ok(())
    }
}

impl Element for Ring {
    fn id(&self) -> &Id {
        &self.kept.rings[self.piece].id
    }

    fn current_commit(&self) -> CommitCounter {
        self.commit
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        Rectangle::from_size((self.screen.size.w as f64, self.screen.size.h as f64).into())
    }

    fn geometry(&self, _scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.screen
    }

    fn damage_since(
        &self,
        _scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        match self.commit.distance(commit) {
            Some(0) => DamageSet::default(),
            Some(1) => {
                let piece = &self.kept.rings[self.piece];
                let (areas, before) = (piece.areas.borrow(), piece.areas_before.borrow());
                areas.iter().chain(before.iter()).copied().collect()
            }
            _ => DamageSet::from_slice(&[self.screen]),
        }
    }

    fn alpha(&self) -> f32 {
        self.opacity
    }
}

impl RenderElement<GlesRenderer> for Ring {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        _src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
        _cache: Option<&UserDataMap>,
    ) -> Result<(), GlesError> {
        let Some((visible, whole)) = on_framebuffer(frame, dst) else {
            return Ok(());
        };
        let mut pictures = self.kept.pictures.borrow_mut();
        let picture = picture(frame, &mut pictures)?;
        let small = reduced(visible.size, STRIP.halvings);
        let areas = self.kept.rings[self.piece].areas.borrow();
        DRAWN.with_borrow_mut(|drawn| {
            drawn.clear();
            drawn.extend(
                damage
                    .iter()
                    .flat_map(|rect| areas.iter().filter_map(|area| area.intersection(*rect))),
            );
            if let Some(pass) = &self.gathered
                && std::mem::take(&mut picture.captured)
            {
                let grounds = self.grounds.map(|ground| {
                    on_framebuffer(frame, ground)
                        .map_or_else(Rectangle::default, |(ground, _)| shrunk(ground, small))
                });
                let texels = f64::from(1 << STRIP.halvings);
                let margin = (f64::from(self.corner) / texels).ceil() as i32 + 1;
                let sigma = STRIP.blur * self.scale as f32 / texels as f32;
                frame.with_context(|gl| {
                    pass.within(gl, || {
                        gather(gl, pass, picture, grounds, (small, margin, sigma))
                    })
                })?;
                if pixels_in(drawn) < pixels_in(&areas) {
                    self.kept.unsettled.set(true);
                    self.probing.set(true);
                }
            }
            let across = f64::from(small.w) / f64::from(visible.size.w);
            let down = f64::from(small.h) / f64::from(visible.size.h);
            let (src, [origin, frame_across, frame_down]) = sampled(
                frame,
                visible,
                whole,
                picture.blurred.size(),
                (across, down),
                Point::default(),
            );
            let transform = frame.transformation().invert();
            let corners = |area: Rectangle<i32, Physical>| {
                [area.loc.x, area.loc.y, area.size.w, area.size.h].map(|edge| edge as f32)
            };
            let along: Point<i32, Physical> = self.axis.point(1, 0);
            let (bump, bump_radius, joint) = self.bump.map_or(([0.0; 4], 0.0, 0.0), |bump| {
                (corners(bump.area), bump.radius, bump.joint)
            });
            frame.render_texture_from_to(
                &picture.blurred,
                src,
                dst,
                drawn,
                &[],
                transform,
                self.opacity,
                Some(&self.program),
                &[
                    Uniform::new("texel", texel(&picture.blurred)),
                    Uniform::new("valid", [small.w as f32, small.h as f32]),
                    Uniform::new("saturation", self.material.saturation),
                    Uniform::new("veil", self.material.veil.premultiplied()),
                    Uniform::new("cap", self.material.cap),
                    Uniform::new("frame_origin", origin),
                    Uniform::new("frame_across", frame_across),
                    Uniform::new("frame_down", frame_down),
                    Uniform::new("hollow", corners(self.hollow.bounds)),
                    Uniform::new("radius", self.hollow.radius),
                    Uniform::new("curve", self.hollow.curve.bezier),
                    Uniform::new("rise", self.hollow.curve.rise),
                    Uniform::new("copies", self.copies),
                    Uniform::new("along", [along.x as f32, along.y as f32]),
                    Uniform::new("span", self.axis.length(self.screen.size) as f32),
                    Uniform::new("bump", bump),
                    Uniform::new("bump_radius", bump_radius),
                    Uniform::new("joint", joint),
                ],
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_band_is_gathered_over_the_texels_it_covers_and_never_outside_the_picture() {
        let screen = Size::from((1366, 768));
        let small = reduced(screen, STRIP.halvings);
        let band = |x: i32, y: i32, w: i32, h: i32| {
            shrunk(Rectangle::new((x, y).into(), (w, h).into()), small)
        };
        assert_eq!(band(0, 0, 1366, 32).loc, Point::from((0, 0)));
        assert_eq!(band(0, 0, 1366, 32).size, Size::from((small.w, 4)));
        let right = band(1358, 32, 8, 728);
        assert_eq!(right.loc.x + right.size.w, small.w);
        let bottom = band(0, 760, 1366, 8);
        assert_eq!(bottom.loc.y + bottom.size.h, small.h);
    }
}
