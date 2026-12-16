use std::cell::RefCell;

use smithay::backend::renderer::element::{Element, Id, RenderElement};
use smithay::backend::renderer::gles::{
    GlesError, GlesFrame, GlesPixelProgram, GlesRenderer, Uniform,
};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::utils::user_data::UserDataMap;
use smithay::utils::{Buffer, Physical, Rectangle, Scale, Size};

pub struct Shaded<const N: usize, const TAG: u8 = 0> {
    pub(super) id: Id,
    pub(super) commit: CommitCounter,
    pub(super) area: Rectangle<i32, Physical>,
    pub(super) opacity: f32,
    pub(super) program: GlesPixelProgram,
    pub(super) uniforms: [Uniform<'static>; N],
    pub(super) hollow: [Rectangle<i32, Physical>; 2],
}

thread_local! {
    static SHADED: RefCell<Vec<Rectangle<i32, Physical>>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn cross(
    size: Size<i32, Physical>,
    corner: (i32, i32),
    edge: (i32, i32),
) -> [Rectangle<i32, Physical>; 2] {
    let band = |x: i32, y: i32| {
        Rectangle::new(
            (x, y).into(),
            ((size.w - 2 * x).max(0), (size.h - 2 * y).max(0)).into(),
        )
    };
    [band(corner.0, edge.1), band(edge.0, corner.1)]
}

impl<const N: usize, const TAG: u8> Element for Shaded<N, TAG> {
    fn id(&self) -> &Id {
        &self.id
    }

    fn current_commit(&self) -> CommitCounter {
        self.commit
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        Rectangle::from_size((self.area.size.w as f64, self.area.size.h as f64).into())
    }

    fn geometry(&self, _scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.area
    }

    fn alpha(&self) -> f32 {
        self.opacity
    }
}

impl<const N: usize, const TAG: u8> RenderElement<GlesRenderer> for Shaded<N, TAG> {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
        _cache: Option<&UserDataMap>,
    ) -> Result<(), GlesError> {
        let hollow = match dst.size == self.area.size {
            true => self.hollow,
            false => Default::default(),
        };
        SHADED.with_borrow_mut(|shaded| {
            shaded.clear();
            shaded.extend_from_slice(damage);
            let visible = Rectangle::subtract_rects_many_in_place(std::mem::take(shaded), hollow);
            let drawn = frame.render_pixel_shader_to(
                &self.program,
                src,
                dst,
                Size::from((self.area.size.w, self.area.size.h)),
                Some(&visible),
                self.opacity,
                &self.uniforms,
            );
            *shaded = visible;
            drawn
        })
    }
}
