use std::cell::RefCell;
use std::ffi::CStr;
use std::rc::Rc;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::{Element, Id, RenderElement};
use smithay::backend::renderer::gles::{
    Capability, GlesError, GlesFrame, GlesRenderer, GlesTexProgram, GlesTexture, Uniform,
    UniformName, UniformType, ffi, link_program,
};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::backend::renderer::{Frame, FrameContext, Offscreen, Texture};
use smithay::utils::user_data::UserDataMap;
use smithay::utils::{Buffer, Physical, Point, Rectangle, Scale, Size};

use super::Shape;

pub mod glass;
mod material;
mod probe;
pub mod ring;
pub mod water;

pub use material::{
    DOCK, DOCK_TRIM, MODULE_VEIL, Material, NO_TRIM, PANEL, PANEL_TRIM, POCKET, SOFT_POCKET, STRIP,
    Trim, edge, material, tinted_veil, wallpaper_color,
};
pub use probe::Probe;

#[derive(Clone)]
pub struct Programs {
    pub(in crate::effects) blur: Pass,
    content: Pass,
    pub(in crate::effects) gathered: Pass,
    finish: GlesTexProgram,
    pub(in crate::effects) mask: GlesTexProgram,
}

#[derive(Clone)]
pub struct Pass {
    program: ffi::types::GLuint,
    framebuffers: [ffi::types::GLuint; 2],
    vert: ffi::types::GLuint,
    texel: ffi::types::GLint,
    valid: ffi::types::GLint,
    direction: ffi::types::GLint,
    sigma: ffi::types::GLint,
}

static CORNERS: [f32; 8] = [1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0];

pub const WIDEST_SIGMA: f32 = 10.5;

fn with_alpha(shader: &str) -> String {
    shader
        .replace("vec3 sum", "vec4 sum")
        .replace(").rgb", ")")
        .replace("vec4(sum / total, 1.0)", "sum / total")
}

pub fn compile(renderer: &mut GlesRenderer) -> Result<Option<Programs>, GlesError> {
    if !renderer.capabilities().contains(&Capability::Blit) {
        return Ok(None);
    }
    Ok(Some(Programs {
        blur: Pass::link(renderer, include_str!("blur.frag"))?,
        content: Pass::link(renderer, &with_alpha(include_str!("blur.frag")))?,
        gathered: Pass::link(renderer, include_str!("gather.frag"))?,
        mask: renderer.compile_custom_texture_shader(
            include_str!("mask.frag"),
            &[UniformName::new("gain", UniformType::_1f)],
        )?,
        finish: renderer.compile_custom_texture_shader(
            concat!(
                include_str!("finish.frag"),
                include_str!("../corner/coverage.glsl")
            ),
            &[
                UniformName::new("texel", UniformType::_2f),
                UniformName::new("valid", UniformType::_2f),
                UniformName::new("saturation", UniformType::_1f),
                UniformName::new("veil", UniformType::_4f),
                UniformName::new("cap", UniformType::_1f),
                UniformName::new("floor_level", UniformType::_1f),
                UniformName::new("frame_origin", UniformType::_2f),
                UniformName::new("frame_across", UniformType::_2f),
                UniformName::new("frame_down", UniformType::_2f),
                UniformName::new("frame_size", UniformType::_2f),
                UniformName::new("radius", UniformType::_1f),
                UniformName::new("curve", UniformType::_4f),
                UniformName::new("rise", UniformType::_1f),
                UniformName::new("edge", UniformType::_4f),
                UniformName::new("fade", UniformType::_4f),
                UniformName::new("fade_span", UniformType::_2f),
                UniformName::new("turn", UniformType::_4f),
                UniformName::new("channel_mix", UniformType::_4f),
                UniformName::new("rim", UniformType::_3f),
                UniformName::new("rim_rows", UniformType::_2f),
                UniformName::new("outline", UniformType::_4f),
                UniformName::new("mark", UniformType::_4f),
                UniformName::new("mark_lift", UniformType::_1f),
                UniformName::new("feather", UniformType::_1f),
                UniformName::new("arrow", UniformType::_4f),
                UniformName::new("arrow_slope", UniformType::_1f),
                UniformName::new("arrow_edge", UniformType::_1f),
            ],
        )?,
    }))
}

impl Pass {
    fn link(renderer: &mut GlesRenderer, fragment: &str) -> Result<Pass, GlesError> {
        renderer.with_context(|gl| unsafe {
            let program = link_program(gl, include_str!("blur.vert"), fragment)?;
            let uniform = |name: &CStr| gl.GetUniformLocation(program, name.as_ptr());
            let mut framebuffers = [0; 2];
            gl.GenFramebuffers(2, framebuffers.as_mut_ptr());
            Ok(Pass {
                program,
                framebuffers,
                vert: gl.GetAttribLocation(program, c"vert".as_ptr()) as u32,
                texel: uniform(c"texel"),
                valid: uniform(c"valid"),
                direction: uniform(c"direction"),
                sigma: uniform(c"sigma"),
            })
        })?
    }

    fn within(&self, gl: &ffi::Gles2, passes: impl FnOnce()) {
        let mut framebuffer = 0;
        let mut viewport = [0; 4];
        unsafe {
            gl.GetIntegerv(ffi::FRAMEBUFFER_BINDING, &mut framebuffer);
            gl.GetIntegerv(ffi::VIEWPORT, viewport.as_mut_ptr());
            let tests = [ffi::SCISSOR_TEST, ffi::BLEND].map(|test| (test, gl.IsEnabled(test)));
            for (test, _) in tests {
                gl.Disable(test);
            }
            gl.UseProgram(self.program);
            gl.ActiveTexture(ffi::TEXTURE0);
            gl.BindBuffer(ffi::ARRAY_BUFFER, 0);
            gl.EnableVertexAttribArray(self.vert);
            gl.VertexAttribDivisor(self.vert, 0);
            gl.VertexAttribPointer(
                self.vert,
                2,
                ffi::FLOAT,
                ffi::FALSE,
                0,
                CORNERS.as_ptr().cast(),
            );
            passes();
            gl.DisableVertexAttribArray(self.vert);
            gl.BindTexture(ffi::TEXTURE_2D, 0);
            gl.BindFramebuffer(ffi::FRAMEBUFFER, framebuffer as u32);
            gl.Viewport(viewport[0], viewport[1], viewport[2], viewport[3]);
            for (test, enabled) in tests {
                if enabled == ffi::TRUE {
                    gl.Enable(test);
                }
            }
        }
    }
}

#[derive(Clone)]
pub struct Backdrop {
    pub(in crate::effects) id: Id,
    pub(in crate::effects) commit: CommitCounter,
    pub(in crate::effects) area: Rectangle<i32, Physical>,
    pub(in crate::effects) shape: Shape,
    pub(in crate::effects) material: Material,
    pub(in crate::effects) trim: Trim,
    pub(in crate::effects) scale: f64,
    pub(in crate::effects) opacity: f32,
    pub(in crate::effects) programs: Programs,
    pub(in crate::effects) probe: Option<Rc<Probe>>,
}

struct Textures {
    capacity: Size<i32, Physical>,
    levels: Vec<GlesTexture>,
    across: GlesTexture,
}

fn halved(size: Size<i32, Physical>) -> Size<i32, Physical> {
    Size::from(((size.w + 1) / 2, (size.h + 1) / 2))
}

fn reduced(size: Size<i32, Physical>, halvings: usize) -> Size<i32, Physical> {
    (0..halvings).fold(size, |size, _| halved(size))
}

const SPARE_TEXTURES: usize = 16;

thread_local! {
    static SPARE: RefCell<Vec<GlesTexture>> = const { RefCell::new(Vec::new()) };
}

fn fits_spare(spare: Size<i32, Buffer>, size: Size<i32, Physical>) -> bool {
    (size.w..=2 * size.w).contains(&spare.w) && (size.h..=2 * size.h).contains(&spare.h)
}

fn spare(textures: impl IntoIterator<Item = GlesTexture>) {
    SPARE.with_borrow_mut(|spare| {
        spare.extend(textures);
        let surplus = spare.len().saturating_sub(SPARE_TEXTURES);
        spare.drain(..surplus);
    });
}

fn texture(
    renderer: &mut GlesRenderer,
    size: Size<i32, Physical>,
) -> Result<GlesTexture, GlesError> {
    let reused = SPARE.with_borrow_mut(|spare| {
        let found = spare
            .iter()
            .rposition(|kept| fits_spare(kept.size(), size))?;
        Some(spare.swap_remove(found))
    });
    if let Some(texture) = reused {
        return Ok(texture);
    }
    let created: GlesTexture =
        renderer.create_buffer(Fourcc::Abgr8888, never_a_power_of_two(size))?;
    sample_within_edges(renderer, &created)?;
    Ok(created)
}

fn never_a_power_of_two(size: Size<i32, Physical>) -> Size<i32, Buffer> {
    Size::from((size.w | 1, size.h | 1))
}

fn sample_within_edges(
    renderer: &mut GlesRenderer,
    texture: &GlesTexture,
) -> Result<(), GlesError> {
    renderer.with_context(|gl| unsafe {
        gl.BindTexture(ffi::TEXTURE_2D, texture.tex_id());
        for (name, value) in [
            (ffi::TEXTURE_MIN_FILTER, ffi::LINEAR),
            (ffi::TEXTURE_MAG_FILTER, ffi::LINEAR),
            (ffi::TEXTURE_WRAP_S, ffi::CLAMP_TO_EDGE),
            (ffi::TEXTURE_WRAP_T, ffi::CLAMP_TO_EDGE),
        ] {
            gl.TexParameteri(ffi::TEXTURE_2D, name, value as i32);
        }
        gl.BindTexture(ffi::TEXTURE_2D, 0);
    })
}

pub(in crate::effects) struct Atlas(pub(in crate::effects) GlesTexture);

impl Drop for Atlas {
    fn drop(&mut self) {
        spare([self.0.clone()]);
    }
}

impl Drop for Textures {
    fn drop(&mut self) {
        spare(self.levels.iter().chain([&self.across]).cloned());
    }
}

impl Textures {
    fn new(
        renderer: &mut GlesRenderer,
        capacity: Size<i32, Physical>,
        halvings: usize,
    ) -> Result<Textures, GlesError> {
        Ok(Textures {
            capacity,
            levels: (1..=halvings)
                .map(|halvings| texture(renderer, reduced(capacity, halvings)))
                .collect::<Result<_, _>>()?,
            across: texture(renderer, reduced(capacity, halvings))?,
        })
    }
}

fn on_framebuffer(
    frame: &GlesFrame<'_, '_>,
    dst: Rectangle<i32, Physical>,
) -> Option<(Rectangle<i32, Physical>, Rectangle<i32, Physical>)> {
    let size = frame.output_size();
    let transform = frame.transformation();
    let visible = dst.intersection(Rectangle::from_size(size))?;
    Some((
        transform.transform_rect_in(visible, &size),
        transform.transform_rect_in(dst, &size),
    ))
}

fn sampled(
    frame: &GlesFrame<'_, '_>,
    visible: Rectangle<i32, Physical>,
    whole: Rectangle<i32, Physical>,
    texels: Size<i32, Buffer>,
    (across, down): (f64, f64),
    shape: Point<i32, Physical>,
) -> (Rectangle<f64, Buffer>, [[f32; 2]; 3]) {
    let src = Rectangle::new(
        (
            f64::from(whole.loc.x - visible.loc.x) * across,
            f64::from(whole.loc.y - visible.loc.y) * down,
        )
            .into(),
        (
            f64::from(whole.size.w) * across,
            f64::from(whole.size.h) * down,
        )
            .into(),
    );
    let transform = frame.transformation();
    let framebuffer = transform.transform_size(frame.output_size()).to_f64();
    let in_frame = |x: i32, y: i32| {
        let on_framebuffer =
            visible.loc.to_f64() + Point::from((f64::from(x) / across, f64::from(y) / down));
        transform
            .invert()
            .transform_point_in(on_framebuffer, &framebuffer)
            - shape.to_f64()
    };
    let origin = in_frame(0, 0);
    let frame_across = in_frame(texels.w, 0) - origin;
    let frame_down = in_frame(0, texels.h) - origin;
    (
        src,
        [
            [origin.x as f32, origin.y as f32],
            [frame_across.x as f32, frame_across.y as f32],
            [frame_down.x as f32, frame_down.y as f32],
        ],
    )
}

fn fade_span(area: Rectangle<i32, Physical>, frame: Point<i32, Physical>) -> [f32; 2] {
    let top = (area.loc.y - frame.y) as f32;
    [top, top + area.size.h as f32]
}

fn texel(texture: &GlesTexture) -> [f32; 2] {
    let size = texture.size();
    [1.0 / size.w as f32, 1.0 / size.h as f32]
}

fn roomy(visible: Size<i32, Physical>) -> Size<i32, Physical> {
    Size::from((super::stepped(visible.w), super::stepped(visible.h)))
}

fn levels<'t>(
    frame: &mut GlesFrame<'_, '_>,
    visible: Rectangle<i32, Physical>,
    slot: &'t mut Option<Textures>,
    halvings: usize,
) -> Result<Option<&'t Textures>, GlesError> {
    let holds = |kept: &Textures| {
        kept.capacity.w >= visible.size.w
            && kept.capacity.h >= visible.size.h
            && kept.levels.len() == halvings
    };
    let textures = match slot.take().filter(holds) {
        Some(kept) => kept,
        None => Textures::new(frame.renderer().as_mut(), roomy(visible.size), halvings)?,
    };
    Ok(Some(&*slot.insert(textures)).filter(|textures| !textures.levels.is_empty()))
}

fn copy(
    gl: &ffi::Gles2,
    framebuffer: ffi::types::GLuint,
    from: Rectangle<i32, Physical>,
    into: &GlesTexture,
    to: Rectangle<i32, Physical>,
    filter: ffi::types::GLenum,
) {
    unsafe {
        gl.BindFramebuffer(ffi::DRAW_FRAMEBUFFER, framebuffer);
        gl.FramebufferTexture2D(
            ffi::DRAW_FRAMEBUFFER,
            ffi::COLOR_ATTACHMENT0,
            ffi::TEXTURE_2D,
            into.tex_id(),
            0,
        );
        gl.BlitFramebuffer(
            from.loc.x,
            from.loc.y,
            from.loc.x + from.size.w,
            from.loc.y + from.size.h,
            to.loc.x,
            to.loc.y,
            to.loc.x + to.size.w,
            to.loc.y + to.size.h,
            ffi::COLOR_BUFFER_BIT,
            filter,
        );
    }
}

fn halve(gl: &ffi::Gles2, blur: &Pass, visible: Rectangle<i32, Physical>, levels: &[GlesTexture]) {
    let mut source = visible;
    for (level, framebuffer) in levels.iter().zip(blur.framebuffers.into_iter().cycle()) {
        let smaller = Rectangle::from_size(halved(source.size));
        copy(gl, framebuffer, source, level, smaller, ffi::LINEAR);
        unsafe { gl.BindFramebuffer(ffi::READ_FRAMEBUFFER, framebuffer) };
        source = smaller;
    }
}

fn blur_pass(
    gl: &ffi::Gles2,
    source: &GlesTexture,
    target: &GlesTexture,
    area: Rectangle<i32, Physical>,
    direction: [f32; 2],
    sigma: f32,
    blur: &Pass,
) {
    let [across, down] = texel(source);
    let valid = area.size;
    unsafe {
        gl.BindFramebuffer(ffi::FRAMEBUFFER, blur.framebuffers[0]);
        gl.FramebufferTexture2D(
            ffi::FRAMEBUFFER,
            ffi::COLOR_ATTACHMENT0,
            ffi::TEXTURE_2D,
            target.tex_id(),
            0,
        );
        gl.Viewport(area.loc.x, area.loc.y, valid.w, valid.h);
        gl.BindTexture(ffi::TEXTURE_2D, source.tex_id());
        for filter in [ffi::TEXTURE_MIN_FILTER, ffi::TEXTURE_MAG_FILTER] {
            gl.TexParameteri(ffi::TEXTURE_2D, filter, ffi::LINEAR as i32);
        }
        gl.Uniform2f(blur.texel, across, down);
        gl.Uniform2f(blur.valid, valid.w as f32, valid.h as f32);
        gl.Uniform2f(blur.direction, direction[0], direction[1]);
        gl.Uniform1f(blur.sigma, sigma);
        gl.DrawArrays(ffi::TRIANGLE_STRIP, 0, 4);
    }
}

pub fn blur_into(
    renderer: &mut GlesRenderer,
    programs: &Programs,
    picture: &GlesTexture,
    across: &mut GlesTexture,
    down: &mut GlesTexture,
    sigma: f32,
) -> Result<(), GlesError> {
    let size = picture.size();
    let area = Rectangle::from_size(Size::from((size.w, size.h)));
    let blur = &programs.content;
    renderer.with_context(|gl| {
        blur.within(gl, || {
            blur_pass(gl, picture, across, area, [1.0, 0.0], sigma, blur);
            blur_pass(gl, across, down, area, [0.0, 1.0], sigma, blur);
        })
    })
}

impl Element for Backdrop {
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

    fn is_framebuffer_effect(&self) -> bool {
        true
    }

    fn alpha(&self) -> f32 {
        self.opacity
    }
}

impl RenderElement<GlesRenderer> for Backdrop {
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
        let halvings = self.material.halvings;
        let Some(textures) = levels(frame, visible, &mut slot, halvings)? else {
            return Ok(());
        };
        let size = reduced(visible.size, halvings);
        let sigma = self.material.blur * self.scale as f32 / (1 << halvings) as f32;
        let blurred = &textures.levels[halvings - 1];
        let blur = &self.programs.blur;
        frame.with_context(|gl| {
            blur.within(gl, || {
                halve(gl, blur, visible, &textures.levels);
                blur_pass(
                    gl,
                    blurred,
                    &textures.across,
                    Rectangle::from_size(size),
                    [1.0, 0.0],
                    sigma,
                    blur,
                );
                blur_pass(
                    gl,
                    &textures.across,
                    blurred,
                    Rectangle::from_size(size),
                    [0.0, 1.0],
                    sigma,
                    blur,
                );
            })
        })?;
        if let Some(probe) = &self.probe {
            probe.sample(frame.renderer().as_mut(), blurred, size);
        }
        Ok(())
    }

    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        _src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&UserDataMap>,
    ) -> Result<(), GlesError> {
        let Some(slot) = cache.and_then(|cache| cache.get::<RefCell<Option<Textures>>>()) else {
            return Ok(());
        };
        let slot = slot.borrow();
        let (Some(textures), Some((visible, whole))) = (slot.as_ref(), on_framebuffer(frame, dst))
        else {
            return Ok(());
        };
        let Some(smallest) = textures.levels.last() else {
            return Ok(());
        };
        let blurred = reduced(visible.size, textures.levels.len());
        let across = f64::from(blurred.w) / f64::from(visible.size.w);
        let down = f64::from(blurred.h) / f64::from(visible.size.h);
        let (src, [origin, frame_across, frame_down]) = sampled(
            frame,
            visible,
            whole,
            smallest.size(),
            (across, down),
            self.shape.bounds.loc,
        );
        let transform = frame.transformation().invert();
        let material = &self.material;
        let size = self.shape.bounds.size;
        let scale = self.scale as f32;
        let narrow_side = self.area.size.w.min(self.area.size.h) as f32;
        let edge = material.edge.map_or([0.0, 1.0, 0.0, 1.0], |edge| {
            [
                edge.near,
                edge.near_length * scale,
                edge.far,
                edge.far_reach * narrow_side,
            ]
        });
        frame.render_texture_from_to(
            smallest,
            src,
            dst,
            damage,
            &[],
            transform,
            self.opacity,
            Some(&self.programs.finish),
            &[
                Uniform::new("texel", texel(smallest)),
                Uniform::new("valid", [blurred.w as f32, blurred.h as f32]),
                Uniform::new("saturation", material.saturation),
                Uniform::new("veil", material.veil.premultiplied()),
                Uniform::new("cap", material.cap),
                Uniform::new("floor_level", material.floor),
                Uniform::new("frame_origin", origin),
                Uniform::new("frame_across", frame_across),
                Uniform::new("frame_down", frame_down),
                Uniform::new("frame_size", [size.w as f32, size.h as f32]),
                Uniform::new("radius", self.shape.radius),
                Uniform::new("curve", self.shape.curve.bezier),
                Uniform::new("rise", self.shape.curve.rise),
                Uniform::new("edge", edge),
                Uniform::new(
                    "fade",
                    [
                        material.fade[0] * scale,
                        material.fade[1] * scale,
                        material.fade[2] * scale,
                        material.fade[3],
                    ],
                ),
                Uniform::new("fade_span", fade_span(self.area, self.shape.bounds.loc)),
                Uniform::new("turn", {
                    let [cos, sin] = self.shape.turned();
                    [cos, sin, 0.0, 0.0]
                }),
                Uniform::new("channel_mix", material.mix),
                Uniform::new("rim", self.trim.rim),
                Uniform::new("rim_rows", [scale, self.trim.glow_depth.max(1.0) * scale]),
                Uniform::new("outline", self.trim.outline.premultiplied()),
                Uniform::new("mark", self.trim.mark),
                Uniform::new("mark_lift", self.trim.mark_lift),
                Uniform::new("feather", self.trim.feather * scale),
                Uniform::new("arrow", self.shape.arrow.uniform()),
                Uniform::new("arrow_slope", self.shape.arrow.slope),
                Uniform::new("arrow_edge", self.shape.arrow.edge),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strip_fades_between_its_own_rows_wherever_it_lies_in_the_frame_that_clips_it() {
        let window = Point::from((100, 40));
        let band = Rectangle::new((100, 70).into(), (230, 52).into());
        assert_eq!(fade_span(band, window), [30.0, 82.0]);
        assert_eq!(fade_span(band, band.loc), [0.0, 52.0]);
    }

    #[test]
    fn the_content_blur_sums_and_writes_alpha_with_the_colour() {
        let shader = with_alpha(include_str!("blur.frag"));
        assert!(!shader.contains(".rgb") && !shader.contains("vec3"));
        assert!(shader.contains("gl_FragColor = sum / total;"));
    }
}
