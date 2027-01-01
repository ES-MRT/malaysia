use std::cell::RefCell;
use std::rc::Rc;
use std::sync::LazyLock;

use ctdesign::{
    GlassRim, GlassSet, GlassTint, RIM_ANGLE_BIN, RIM_BINS, RIM_FINE_STEP, RIM_SHADOW_FROM,
    RIM_START, Rgba,
};
use limitless::server::effects::limitless_effects_v1::limitless_glass_effect_v1::{Place, Style};
use smithay::backend::renderer::element::{Element, Id, RenderElement};
use smithay::backend::renderer::gles::{
    Capability, GlesError, GlesFrame, GlesRenderer, GlesTexProgram, GlesTexture, Uniform,
    UniformName, UniformType, UniformValue, ffi,
};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::backend::renderer::{Bind, Frame, FrameContext, Renderer, Texture};
use smithay::utils::user_data::UserDataMap;
use smithay::utils::{Buffer, Physical, Rectangle, Scale, Size, Transform};

use super::material::toned;
use super::{
    Atlas, Pass, Probe, Textures, WIDEST_SIGMA, blur_pass, copy, halve, levels, on_framebuffer,
    reduced, roomy, sampled, spare, texel, texture,
};
use crate::effects::Shape;

const PACKED_BINS: usize = ((RIM_SHADOW_FROM - RIM_START) / RIM_FINE_STEP - 0.5) as usize;
const SENT_BINS: usize = PACKED_BINS.next_multiple_of(4);
const FRAME_UNIFORMS: usize = 19;
pub const BLUR: usize = 3 + (24 + 2 * SENT_BINS) / 4;
const TONE: usize = BLUR + 2;
const TONE_KNOTS: usize = 9;
const LOOK_VECTORS: usize = TONE + TONE_KNOTS.div_ceil(4);
pub const FACE: usize = 1;
pub const FILL: usize = 2;
const RIM_LAYOUT: [f32; 4] = [
    RIM_ANGLE_BIN,
    1.0 / RIM_FINE_STEP,
    -RIM_START / RIM_FINE_STEP - 0.5,
    RIM_START,
];

const TOOLBAR_GROUP: [([f32; 2], [f32; 4]); 2] = [
    (
        ctdesign::GLASS_TOOLGROUP_INACTIVE_DARK,
        ctdesign::GLASS_TOOLGROUP_INACTIVE_OUTLINE_DARK,
    ),
    (
        ctdesign::GLASS_TOOLGROUP_TONE_DARK,
        ctdesign::GLASS_TOOLGROUP_OUTLINE_DARK,
    ),
];

static TOOLBAR_GROUP_RIM: LazyLock<GlassRim> = LazyLock::new(GlassRim::toolbar_group_dark);

static REDUCED_TOOLBAR_GROUP_RIM: LazyLock<GlassRim> =
    LazyLock::new(GlassRim::toolbar_group_reduced_dark);

const REDUCED_TOOLBAR_GROUP: [(Rgba, Rgba); 2] = [
    (
        ctdesign::GLASS_TOOLGROUP_REDUCED_LIGHT,
        ctdesign::GLASS_TOOLGROUP_REDUCED_OUTLINE_LIGHT,
    ),
    (
        ctdesign::GLASS_TOOLGROUP_REDUCED_DARK,
        ctdesign::GLASS_TOOLGROUP_REDUCED_OUTLINE_DARK,
    ),
];

const UNLIT_RIM: GlassRim = GlassRim {
    angle_1: [0.0; 12],
    angle_2: [0.0; 12],
    distance_1: [0.0; RIM_BINS],
    distance_2: [0.0; RIM_BINS],
};

static LETTERS_RIM: LazyLock<GlassRim> = LazyLock::new(|| {
    let [line, glow, power] = design::LOCK_CLOCK_LIGHT;
    let center = |bin: usize, step: f32| (bin as f32 + 0.5) * step;
    GlassRim {
        angle_1: std::array::from_fn(|bin| {
            center(bin, RIM_ANGLE_BIN).to_radians().sin().powf(power)
        }),
        distance_1: std::array::from_fn(|bin| match -RIM_START - center(bin, RIM_FINE_STEP) {
            depth if depth <= 0.0 => 0.0,
            depth if depth <= 1.0 => line,
            depth => glow * (-depth).exp2(),
        }),
        ..UNLIT_RIM
    }
});

const UNIFORMS: [(&str, UniformType); FRAME_UNIFORMS + LOOK_VECTORS] = [
    ("texel", UniformType::_2f),
    ("valid", UniformType::_2f),
    ("frame_origin", UniformType::_2f),
    ("frame_across", UniformType::_2f),
    ("frame_down", UniformType::_2f),
    ("frame_size", UniformType::_2f),
    ("radius", UniformType::_1f),
    ("curve", UniformType::_4f),
    ("rise", UniformType::_1f),
    ("points", UniformType::_1f),
    ("level", UniformType::_2f),
    ("rim_layout", UniformType::_4f),
    ("field", UniformType::_1i),
    ("silhouette", UniformType::_1i),
    ("field_sigma", UniformType::_1f),
    ("field_texel", UniformType::_4f),
    ("tube", UniformType::_4f),
    ("tube_light", UniformType::_4f),
    ("tube_body", UniformType::_2f),
    ("lens", UniformType::_4f),
    ("face", UniformType::_4f),
    ("fill", UniformType::_4f),
    ("rim_angle_1_0", UniformType::_4f),
    ("rim_angle_1_1", UniformType::_4f),
    ("rim_angle_1_2", UniformType::_4f),
    ("rim_angle_2_0", UniformType::_4f),
    ("rim_angle_2_1", UniformType::_4f),
    ("rim_angle_2_2", UniformType::_4f),
    ("rim_distance_1_0", UniformType::_4f),
    ("rim_distance_1_1", UniformType::_4f),
    ("rim_distance_1_2", UniformType::_4f),
    ("rim_distance_1_3", UniformType::_4f),
    ("rim_distance_1_4", UniformType::_4f),
    ("rim_distance_2_0", UniformType::_4f),
    ("rim_distance_2_1", UniformType::_4f),
    ("rim_distance_2_2", UniformType::_4f),
    ("rim_distance_2_3", UniformType::_4f),
    ("rim_distance_2_4", UniformType::_4f),
    ("blur", UniformType::_4f),
    ("outline", UniformType::_4f),
    ("tone_0", UniformType::_4f),
    ("tone_1", UniformType::_4f),
    ("tone_2", UniformType::_4f),
];

type Look = [[f32; 4]; LOOK_VECTORS];

#[derive(Clone)]
pub struct Glass {
    pub(in crate::effects) id: Id,
    pub(in crate::effects) commit: CommitCounter,
    pub(in crate::effects) area: Rectangle<i32, Physical>,
    pub(in crate::effects) shape: Shape,
    pub(in crate::effects) scale: f64,
    pub(in crate::effects) look: Look,
    pub(in crate::effects) program: GlesTexProgram,
    pub(in crate::effects) blur: Pass,
    pub(in crate::effects) opacity: f32,
    pub(in crate::effects) mask: Option<Mask>,
    pub(in crate::effects) probe: Option<Rc<Probe>>,
}

#[derive(Clone)]
pub struct Mask {
    pub(in crate::effects) texture: GlesTexture,
    pub(in crate::effects) src: Rectangle<f64, Buffer>,
    pub(in crate::effects) commit: CommitCounter,
    pub(in crate::effects) program: GlesTexProgram,
    pub(in crate::effects) tube: bool,
}

struct Field {
    commit: CommitCounter,
    size: Size<i32, Physical>,
    texture: GlesTexture,
    across: GlesTexture,
}

impl Drop for Field {
    fn drop(&mut self) {
        spare([self.texture.clone(), self.across.clone()]);
    }
}

fn field(
    renderer: &mut GlesRenderer,
    mask: &Mask,
    size: Size<i32, Physical>,
    sigma: f32,
    blur: &Pass,
    cache: &UserDataMap,
) -> Result<(), GlesError> {
    let mut slot = cache
        .get_or_insert(|| RefCell::new(None::<Field>))
        .borrow_mut();
    if slot
        .as_ref()
        .is_some_and(|kept| kept.commit == mask.commit && kept.size == size)
    {
        return Ok(());
    }
    let holds = |kept: &Field| {
        let held = kept.texture.size();
        held.w >= size.w && held.h >= size.h
    };
    let mut kept = match slot.take().filter(holds) {
        Some(kept) => kept,
        None => Field {
            commit: mask.commit,
            size,
            texture: texture(renderer, size)?,
            across: texture(renderer, size)?,
        },
    };
    kept.commit = mask.commit;
    kept.size = size;
    let field = slot.insert(kept);
    let whole = Rectangle::from_size(size);
    cover(renderer, mask, &mut field.texture, whole)?;
    renderer.with_context(|gl| {
        blur.within(gl, || {
            blur_pass(
                gl,
                &field.texture,
                &field.across,
                whole,
                [1.0, 0.0],
                sigma,
                blur,
            );
            blur_pass(
                gl,
                &field.across,
                &field.texture,
                whole,
                [0.0, 1.0],
                sigma,
                blur,
            );
        })
    })?;
    cover(renderer, mask, &mut field.across, whole)
}

fn cover(
    renderer: &mut GlesRenderer,
    mask: &Mask,
    into: &mut GlesTexture,
    whole: Rectangle<i32, Physical>,
) -> Result<(), GlesError> {
    let held = into.size();
    let mut target = renderer.bind(into)?;
    let mut pass = renderer.render(&mut target, Size::from((held.w, held.h)), Transform::Normal)?;
    pass.render_texture_from_to(
        &mask.texture,
        mask.src,
        whole,
        &[whole],
        &[],
        Transform::Normal,
        1.0,
        Some(&mask.program),
        &[Uniform::new("gain", 1.0 / ctdesign::GLASS_MASK_ALPHA)],
    )?;
    pass.finish().map(drop)
}

fn bound(
    frame: &mut GlesFrame<'_, '_>,
    textures: [ffi::types::GLuint; 2],
) -> Result<(), GlesError> {
    frame.with_context(|gl| unsafe {
        for (unit, texture) in [ffi::TEXTURE1, ffi::TEXTURE2].into_iter().zip(textures) {
            gl.ActiveTexture(unit);
            gl.BindTexture(ffi::TEXTURE_2D, texture);
        }
        gl.ActiveTexture(ffi::TEXTURE0);
    })
}

pub fn compile(renderer: &mut GlesRenderer, fragment: &str) -> Option<GlesTexProgram> {
    if !renderer.capabilities().contains(&Capability::Blit) {
        tracing::warn!("liquid glass: fallback (no blit)");
        return None;
    }
    renderer
        .compile_custom_texture_shader(
            [fragment, include_str!("../corner/coverage.glsl")].concat(),
            &UNIFORMS.map(|(name, kind)| UniformName::new(name, kind)),
        )
        .inspect(|_| tracing::info!("liquid glass: shader"))
        .inspect_err(|error| tracing::warn!("liquid glass: fallback ({error})"))
        .ok()
}

fn set(style: Style, dark: bool) -> GlassSet {
    match (style, dark) {
        (Style::Clear, false) => ctdesign::LIQUID_GLASS_CLEAR_LIGHT,
        (Style::Clear, true) => ctdesign::LIQUID_GLASS_CLEAR_DARK,
        (_, false) => ctdesign::LIQUID_GLASS_REGULAR_LIGHT,
        (_, true) => ctdesign::LIQUID_GLASS_REGULAR_DARK,
    }
}

pub fn blur_growth(dark: bool, tint_amount: f32) -> f32 {
    let set = set(Style::Regular, dark);
    let tinted = tint(Style::Regular, dark).applied(&set.active, &set.scale, tint_amount, 0.0);
    tinted.blur / set.active.blur
}

pub fn tint(style: Style, dark: bool) -> GlassTint {
    match (style, dark) {
        (Style::Clear, false) => ctdesign::LIQUID_GLASS_TINT_CLEAR_LIGHT,
        (Style::Clear, true) => ctdesign::LIQUID_GLASS_TINT_CLEAR_DARK,
        (_, false) => ctdesign::LIQUID_GLASS_TINT_REGULAR_LIGHT,
        (_, true) => ctdesign::LIQUID_GLASS_TINT_REGULAR_DARK,
    }
}

pub fn unblurred(shorter: f32) -> bool {
    let set = ctdesign::LIQUID_GLASS_REGULAR_LIGHT;
    set.active.adapted(&set.scale, shorter).blur_opacity[0] <= 0.0
}

fn halvings_for(sigma: f32) -> usize {
    (sigma.log2().floor() as i32).clamp(1, 3) as usize
}

fn reduced_fill(set: &GlassSet, dark: bool) -> Rgba {
    let look = set.reduced;
    let background = [design::SHELL_BG_LIGHT, design::SHELL_BG_DARK][usize::from(dark)];
    let luma = background.luma();
    let faced = |channel: f32| {
        let saturated = (luma + look.saturation * (channel - luma)).clamp(0.0, 1.0);
        look.black + (look.white - look.black) * saturated * (1.0 - (1.0 - look.max_luma) * luma)
    };
    Rgba {
        r: faced(background.r),
        g: faced(background.g),
        b: faced(background.b),
        a: 1.0,
    }
    .mix(look.fill, look.fill.a)
}

pub fn solid_fill(style: Style, dark: bool, place: Option<Place>) -> Rgba {
    match place {
        Some(Place::ToolbarGroup) => REDUCED_TOOLBAR_GROUP[usize::from(dark)].0,
        _ => reduced_fill(&set(style, dark), dark),
    }
}

pub fn outset(scale: f64) -> i32 {
    let pixels = (f64::from(RIM_SHADOW_FROM) * scale).ceil() as i32;
    pixels + pixels % 2
}

fn rim(rim: &GlassRim) -> impl Iterator<Item = &f32> {
    let unsent = || std::iter::repeat_n(&0.0, SENT_BINS - PACKED_BINS);
    rim.angle_1
        .iter()
        .chain(&rim.angle_2)
        .chain(&rim.distance_1[..PACKED_BINS])
        .chain(unsent())
        .chain(&rim.distance_2[..PACKED_BINS])
        .chain(unsent())
}

pub fn look(
    style: Style,
    dark: bool,
    solid: bool,
    main: bool,
    shorter: f32,
    place: Option<Place>,
    tint_amount: f32,
) -> Look {
    let set = set(style, dark);
    let placed = place == Some(Place::ToolbarGroup) && dark && !solid;
    let reduced_group = place == Some(Place::ToolbarGroup) && solid;
    let (_, reduced_outline) = REDUCED_TOOLBAR_GROUP[usize::from(dark)];
    let ([gain, offset], outline) = TOOLBAR_GROUP[usize::from(main)];
    let adapted = match main {
        true => tint(style, dark).applied(
            &set.active.adapted(&set.scale, shorter),
            &set.scale,
            tint_amount,
            shorter,
        ),
        false => set.inactive.adapted(&set.scale, shorter),
    };
    let [amount, height] = adapted.refraction;
    let lens = ctdesign::LIQUID_GLASS_LENS;
    let decayed = (-lens.decay).exp();
    let lens = if solid || height <= 0.0 || (placed && !main) {
        [0.0, 1.0, 0.0, 0.0]
    } else {
        [
            amount.abs() * lens.scale / (1.0 - decayed),
            height,
            lens.decay,
            decayed,
        ]
    };
    let (face, fill) = if solid {
        ([0.0, 0.0, 1.0, 1.0], solid_fill(style, dark, place))
    } else if placed {
        ([offset + gain, offset, 1.0, 1.0], Rgba::TRANSPARENT)
    } else {
        (
            [
                adapted.white,
                adapted.black,
                adapted.saturation,
                adapted.max_luma,
            ],
            adapted.fill,
        )
    };
    let fill = [fill.r, fill.g, fill.b, fill.a];
    let [deep_opacity, inner_opacity, ..] = adapted.blur_opacity;
    let spread = 2.0 * adapted.blur;
    let blur = if solid {
        [0.0; 4]
    } else {
        [
            spread * inner_opacity,
            (spread * deep_opacity).min(ctdesign::LIQUID_GLASS_BLUR_CAP),
            adapted.blur_distance[0],
            0.0,
        ]
    };
    let tone = if solid || placed {
        [0.0; TONE_KNOTS]
    } else {
        adapted.tone_delta
    };
    let rim_levels = match (placed, main) {
        _ if reduced_group && dark => &REDUCED_TOOLBAR_GROUP_RIM,
        _ if reduced_group => &UNLIT_RIM,
        (false, _) => &set.rim,
        (true, true) => &TOOLBAR_GROUP_RIM,
        (true, false) => &UNLIT_RIM,
    };
    let outline = if reduced_group {
        [-1.0, reduced_outline.r, -1.0, reduced_outline.r]
    } else if placed {
        [outline[0] - 1.0, outline[1], outline[2] - 1.0, outline[3]]
    } else {
        [0.0; 4]
    };
    let mut values = [0.0; 4 * LOOK_VECTORS];
    let sources = lens
        .iter()
        .chain(&face)
        .chain(&fill)
        .chain(rim(rim_levels))
        .chain(&blur)
        .chain(&outline)
        .chain(&tone);
    for (value, source) in values.iter_mut().zip(sources) {
        *value = *source;
    }
    std::array::from_fn(|vector| std::array::from_fn(|lane| values[4 * vector + lane]))
}

pub fn keep_whole_blur_fill(look: &mut Look, dark: bool, shorter: f32, tint_amount: f32) {
    let set = set(Style::Regular, dark);
    let [deep, inner, ..] = set.active.adapted(&set.scale, shorter).blur_opacity;
    let fill = 2.0 * tint(Style::Regular, dark).blur_fill_radius * tint_amount.clamp(0.0, 1.0);
    for (sigma, opacity) in look[BLUR].iter_mut().zip([inner, deep]) {
        *sigma += fill * (1.0 - opacity);
    }
}

pub fn keep_module_tone(look: &mut Look) {
    let [own, luma, lift] = design::CONTROL_CENTER_MODULE_MIX;
    look[FACE] = [lift + own, lift, 1.0, 1.0];
    let knots = look[TONE..].as_flattened_mut()[..TONE_KNOTS].iter_mut();
    for (knot, delta) in knots.enumerate() {
        *delta = 255.0 * luma * knot as f32 / (TONE_KNOTS - 1) as f32;
    }
}

pub fn take_tint(look: &mut Look, tint: impl Fn(Rgba) -> Rgba) {
    let [white, black, saturation, max_luma] = look[FACE];
    let [r, g, b, a] = look[FILL];
    let only_scales = [saturation, max_luma, a] == [1.0, 1.0, 0.0];
    let (face, veil) = match only_scales {
        true => ([1.0, 0.0, 1.0, 1.0], toned(white - black, black)),
        false => (look[FACE], Rgba { r, g, b, a }),
    };
    let tinted = tint(veil);
    if tinted != veil {
        look[FACE] = face;
        look[FILL] = [tinted.r, tinted.g, tinted.b, tinted.a];
    }
}

pub fn keep_rim_inside(look: &mut Look) {
    let first_outside = (-RIM_START / RIM_FINE_STEP) as usize;
    let (profiles, _) = look[FILL + 1..BLUR].as_flattened_mut()[24..].as_chunks_mut::<SENT_BINS>();
    for profile in profiles {
        profile[first_outside..].fill(0.0);
    }
}

pub fn haibara(dark: bool, tint_amount: f32) -> Look {
    let mut look = look(
        Style::Regular,
        dark,
        false,
        true,
        f32::MAX,
        None,
        tint_amount,
    );
    let clear = design::HAIBARA_GLASS_BLUR_CLEAR;
    let tinted = [
        design::HAIBARA_GLASS_BLUR_LIGHT,
        design::HAIBARA_GLASS_BLUR_DARK,
    ][usize::from(dark)];
    let sigma = clear + (tinted - clear) * tint_amount;
    look[0] = [0.0, 1.0, 0.0, 0.0];
    look[FILL + 1..BLUR].fill([0.0; 4]);
    look[BLUR] = [sigma, sigma, 0.0, 0.0];
    look
}

pub fn letters(radius: u32) -> Look {
    let is_flat = radius <= design::LOCK_DATE_RADIUS;
    let [white, black, saturation] = if is_flat {
        design::LOCK_DATE_FACE
    } else {
        design::LOCK_CLOCK_FACE
    };
    let sigma = design::LOCK_CLOCK_BLUR;
    let mut letters = [[0.0; 4]; LOOK_VECTORS];
    letters[0] = [0.0, 1.0, 0.0, 0.0];
    letters[FACE] = [white, black, saturation, 1.0];
    letters[BLUR] = [sigma, sigma, 0.0, 0.0];
    if is_flat {
        return letters;
    }
    let [bend, depth, decay] = design::LOCK_CLOCK_LENS;
    let [level, upright] = design::LOCK_CLOCK_OUTLINE;
    letters[0] = [bend, depth, decay, (-decay).exp()];
    letters[BLUR + 1] = [level - 1.0, 0.0, upright - 1.0, 0.0];
    for (value, source) in letters[FILL + 1..BLUR]
        .as_flattened_mut()
        .iter_mut()
        .zip(rim(&LETTERS_RIM))
    {
        *value = *source;
    }
    letters
}

pub fn knob(lens: [f32; 2], tint: [f32; 4]) -> Look {
    let mut knob = [[0.0; 4]; LOOK_VECTORS];
    knob[0] = [lens[0], lens[1], 0.0, 0.0];
    knob[FILL] = tint;
    knob
}

impl Glass {
    fn field_sigma(&self) -> f32 {
        (self.shape.radius / 4.0).min(WIDEST_SIGMA)
    }

    fn halvings(&self) -> Option<usize> {
        let [inner, deep, ..] = self.look[BLUR];
        (deep > 0.0).then(|| halvings_for(inner * self.scale as f32))
    }
}

impl Element for Glass {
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
}

impl RenderElement<GlesRenderer> for Glass {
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
        let (bounds, output) = (self.shape.bounds.size, frame.output_size());
        if let Some(mask) = &self.mask
            && bounds.w.max(bounds.h) <= output.w.max(output.h)
        {
            field(
                frame.renderer().as_mut(),
                mask,
                self.shape.bounds.size,
                self.field_sigma(),
                &self.blur,
                cache,
            )?;
        }
        let halvings = self.halvings();
        let level = halvings.map_or(Size::default(), |halvings| reduced(visible.size, halvings));
        let mut slot = cache
            .get_or_insert(|| RefCell::new(None::<Atlas>))
            .borrow_mut();
        let holds = |kept: &Atlas| {
            let size = kept.0.size();
            size.w >= visible.size.w.max(2 * level.w) && size.h >= visible.size.h + level.h
        };
        let roomy = roomy(visible.size);
        let atlas = halvings.map_or(roomy, |halvings| {
            Size::from((roomy.w, roomy.h + reduced(roomy, halvings).h))
        });
        let captured = match slot.take().filter(holds) {
            Some(kept) => kept,
            None => Atlas(texture(frame.renderer().as_mut(), atlas)?),
        };
        let captured = &slot.insert(captured).0;
        let blur = &self.blur;
        let capture = |gl: &ffi::Gles2| {
            copy(
                gl,
                blur.framebuffers[0],
                visible,
                captured,
                Rectangle::from_size(visible.size),
                ffi::NEAREST,
            )
        };
        let Some(halvings) = halvings else {
            frame.with_context(|gl| blur.within(gl, || capture(gl)))?;
            if let Some(probe) = &self.probe {
                probe.sample(frame.renderer().as_mut(), captured, visible.size);
            }
            return Ok(());
        };
        let mut chain = cache
            .get_or_insert(|| RefCell::new(None::<Textures>))
            .borrow_mut();
        let Some(textures) = levels(frame, visible, &mut chain, halvings)? else {
            return Ok(());
        };
        let [inner, deep, ..] = self.look[BLUR];
        frame.with_context(|gl| {
            blur.within(gl, || {
                capture(gl);
                halve(gl, blur, visible, &textures.levels);
                for (sigma, column) in [(inner, 0), (deep, level.w)] {
                    let sigma = sigma * self.scale as f32 / (1 << halvings) as f32;
                    blur_pass(
                        gl,
                        &textures.levels[halvings - 1],
                        &textures.across,
                        Rectangle::from_size(level),
                        [1.0, 0.0],
                        sigma,
                        blur,
                    );
                    blur_pass(
                        gl,
                        &textures.across,
                        captured,
                        Rectangle::new((column, visible.size.h).into(), level),
                        [0.0, 1.0],
                        sigma,
                        blur,
                    );
                }
            })
        })?;
        if let Some(probe) = &self.probe {
            probe.sample(
                frame.renderer().as_mut(),
                &textures.levels[halvings - 1],
                level,
            );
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
        let Some(slot) = cache.and_then(|cache| cache.get::<RefCell<Option<Atlas>>>()) else {
            return Ok(());
        };
        let slot = slot.borrow();
        let (Some(captured), Some((visible, whole))) = (
            slot.as_ref().map(|atlas| &atlas.0),
            on_framebuffer(frame, dst),
        ) else {
            return Ok(());
        };
        let (src, [origin, across, down]) = sampled(
            frame,
            visible,
            whole,
            captured.size(),
            (1.0, 1.0),
            self.shape.bounds.loc,
        );
        let size = self.shape.bounds.size;
        let fields = cache.and_then(|cache| cache.get::<RefCell<Option<Field>>>());
        let field = self.mask.as_ref().and(fields).and_then(|slot| {
            let slot = slot.borrow();
            let field = slot.as_ref()?;
            let ([x, y], [z, w]) = (texel(&field.texture), texel(&field.across));
            let textures = [field.texture.tex_id(), field.across.tex_id()];
            Some((textures, [x, y, z, w]))
        });
        let level = self
            .halvings()
            .map_or(Size::default(), |halvings| reduced(visible.size, halvings));
        let frame_values: [UniformValue; FRAME_UNIFORMS] = [
            texel(captured).into(),
            [visible.size.w as f32, visible.size.h as f32].into(),
            origin.into(),
            across.into(),
            down.into(),
            [size.w as f32, size.h as f32].into(),
            self.shape.radius.into(),
            self.shape.curve.bezier.into(),
            self.shape.curve.rise.into(),
            (self.scale as f32).into(),
            [level.w as f32, level.h as f32].into(),
            RIM_LAYOUT.into(),
            UniformValue::_1i(1),
            UniformValue::_1i(2),
            field.map_or(0.0, |_| self.field_sigma()).into(),
            field.map_or([0.0; 4], |(_, texels)| texels).into(),
            field
                .filter(|_| self.mask.as_ref().is_some_and(|mask| mask.tube))
                .map_or([0.0; 4], |_| {
                    [
                        self.shape.radius,
                        design::GREETINGS_TUBE_GLOW,
                        design::GREETINGS_TUBE_SHADE,
                        design::GREETINGS_TUBE_REACH,
                    ]
                })
                .into(),
            {
                let [x, y] = design::GREETINGS_TUBE_LIGHT;
                let line = design::GREETINGS_TUBE_LINE;
                [x, y, line, design::GREETINGS_TUBE_BEND].into()
            },
            [design::GREETINGS_TUBE_GAIN, design::GREETINGS_TUBE_LIFT].into(),
        ];
        let uniforms: [Uniform<'_>; FRAME_UNIFORMS + LOOK_VECTORS] = std::array::from_fn(|index| {
            let value = match frame_values.get(index) {
                Some(value) => value.clone(),
                None => self.look[index - FRAME_UNIFORMS].into(),
            };
            Uniform::new(UNIFORMS[index].0, value)
        });
        let transform = frame.transformation().invert();
        let textures = field.map_or([captured.tex_id(); 2], |(textures, _)| textures);
        bound(frame, textures)?;
        let drawn = frame.render_texture_from_to(
            captured,
            src,
            dst,
            damage,
            &[],
            transform,
            self.opacity,
            Some(&self.program),
            &uniforms,
        );
        bound(frame, [0; 2])?;
        drawn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slider_widens_the_blur_of_menus_as_it_does_the_glass() {
        for dark in [false, true] {
            let growth = [0.0, 0.5, 1.0].map(|amount| blur_growth(dark, amount));
            assert_eq!(growth[0], 1.0);
            assert!(growth[0] < growth[1] && growth[1] < growth[2]);
        }
    }

    #[test]
    fn a_whole_blur_fill_is_the_same_at_every_size_and_nothing_at_the_clear_end() {
        for dark in [false, true] {
            for shorter in [100.0, 120.0, 400.0] {
                for amount in [0.0, 1.0] {
                    let sized = look(Style::Regular, dark, false, true, shorter, None, amount);
                    let mut whole = sized;
                    keep_whole_blur_fill(&mut whole, dark, shorter, amount);
                    let [inner, deep, ..] = whole[BLUR];
                    if amount == 0.0 {
                        assert_eq!(whole, sized);
                    } else {
                        assert!((inner - 16.0).abs() < 0.01 && (deep - 16.0).abs() < 0.01);
                    }
                }
            }
        }
    }

    fn tent(at: f32, values: &[f32]) -> f32 {
        values
            .iter()
            .enumerate()
            .map(|(knot, value)| (1.0 - (at - knot as f32).abs()).max(0.0) * value)
            .sum()
    }

    fn faced(look: &Look, color: [f32; 3], is_masked: bool) -> [f32; 3] {
        let [white, black, saturation, max_luma] = look[1];
        let fill = look[2];
        let luma = 0.2126 * color[0] + 0.7152 * color[1] + 0.0722 * color[2];
        let delta = tent(luma * 8.0, look[BLUR + 2..].as_flattened()) / 255.0;
        std::array::from_fn(|channel| {
            let mut saturated = luma + saturation * (color[channel] - luma);
            if !is_masked {
                saturated = saturated.clamp(0.0, 1.0);
            }
            let tone = black + (white - black) * saturated * (1.0 - (1.0 - max_luma) * luma);
            (tone + (fill[channel] - tone) * fill[3] + delta).clamp(0.0, 1.0)
        })
    }

    #[test]
    fn a_control_center_module_takes_the_tone_of_what_lies_behind_as_measured_on_macos() {
        let mut module = look(Style::Clear, false, false, true, 64.0, None, 0.5);
        keep_module_tone(&mut module);
        for (behind, expected) in [
            ([0.0; 3], [32.0; 3]),
            ([64.0; 3], [71.0; 3]),
            ([128.0; 3], [110.0; 3]),
            ([192.0; 3], [149.0; 3]),
            ([255.0; 3], [186.0; 3]),
            ([70.0, 83.0, 120.0], [70.0, 83.0, 124.0]),
            ([109.0, 65.0, 37.0], [116.0, 68.0, 40.0]),
            ([212.0, 208.0, 198.0], [160.0, 157.0, 146.0]),
        ] {
            let shown = faced(&module, behind.map(|channel| channel / 255.0), false);
            for (channel, wanted) in shown.iter().zip(expected) {
                assert!(
                    (channel * 255.0 - wanted).abs() < 3.0,
                    "{behind:?}: {shown:?}"
                );
            }
        }
    }

    #[test]
    fn the_lock_clock_and_date_take_the_color_of_what_lies_behind_as_measured_on_macos() {
        let (clock, date) = (design::LOCK_CLOCK_RADIUS, design::LOCK_DATE_RADIUS);
        for (radius, behind, expected) in [
            (clock, [144.2, 138.7, 148.8], [231.1, 222.7, 237.8]),
            (clock, [10.0, 116.0, 178.0], [52.0, 213.0, 255.0]),
            (date, [142.0, 185.0, 132.0], [221.0, 255.0, 215.0]),
            (date, [68.0, 157.0, 152.0], [157.0, 255.0, 253.0]),
        ] {
            let behind = behind.map(|level| level / 255.0);
            for (shown, expected) in faced(&letters(radius), behind, true)
                .into_iter()
                .zip(expected)
            {
                let shown = shown * 255.0;
                assert!((shown - expected).abs() < 5.0, "{shown} against {expected}");
            }
        }
    }

    #[test]
    fn a_dark_toolbar_group_face_read_by_the_shader_is_its_gain_times_the_capture_plus_its_offset()
    {
        let tones = [
            (true, ctdesign::GLASS_TOOLGROUP_TONE_DARK),
            (false, ctdesign::GLASS_TOOLGROUP_INACTIVE_DARK),
        ];
        for style in [Style::Regular, Style::Clear] {
            for (main, [gain, offset]) in tones {
                let packed = look(
                    style,
                    true,
                    false,
                    main,
                    36.0,
                    Some(Place::ToolbarGroup),
                    0.0,
                );
                for level in 0..=255 {
                    let capture = [level, 255 - level, level / 2].map(|value| value as f32 / 255.0);
                    for (shown, channel) in faced(&packed, capture, false).into_iter().zip(capture)
                    {
                        let expected = gain * channel + offset;
                        assert!(
                            (shown - expected).abs() < 1e-4,
                            "{shown} against {expected}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_tint_colors_what_a_dark_toolbar_group_adds_to_the_capture_and_no_tint_leaves_it_as_is() {
        let tones = [
            (true, ctdesign::GLASS_TOOLGROUP_TONE_DARK),
            (false, ctdesign::GLASS_TOOLGROUP_INACTIVE_DARK),
        ];
        for (main, [gain, offset]) in tones {
            let place = Some(Place::ToolbarGroup);
            let measured = look(Style::Regular, true, false, main, 36.0, place, 0.5);
            let mut untinted = measured;
            take_tint(&mut untinted, |veil| veil);
            assert_eq!(untinted, measured);
            let mut tinted = measured;
            take_tint(&mut tinted, |veil| Rgba {
                b: veil.b + 0.1,
                ..veil
            });
            let [red, _, blue] = faced(&tinted, [0.2; 3], false);
            let neutral = gain * 0.2 + offset;
            assert!((red - neutral).abs() < 1e-4);
            assert!((blue - neutral - 0.1 * (1.0 - gain)).abs() < 1e-4);
        }
    }

    #[test]
    fn the_packed_rim_read_by_the_shader_tent_equals_the_rim_levels_from_minus_8_to_1_25_points() {
        for style in [Style::Regular, Style::Clear] {
            for dark in [false, true] {
                let packed = look(style, dark, false, true, 36.0, None, 0.0);
                let (angles, distances) = packed[3..].as_flattened().split_at(24);
                let (first, second) = distances.split_at(SENT_BINS);
                let rim = set(style, dark).rim;
                for step in 0..=185 {
                    let distance = RIM_START + step as f32 * 0.05;
                    let distance_bin = ((distance - RIM_START) / RIM_FINE_STEP - 0.5).max(0.0);
                    for angle in (0..=360).map(|degrees| degrees as f32) {
                        let folded = 90.0 - (angle.rem_euclid(180.0) - 90.0).abs();
                        let angle_bin = (folded / RIM_ANGLE_BIN - 0.5).clamp(0.0, 11.0);
                        let shaded = tent(angle_bin, &angles[..12]) * tent(distance_bin, first)
                            + tent(angle_bin, &angles[12..]) * tent(distance_bin, second);
                        let expected = rim.levels(distance, angle);
                        assert!(
                            (shaded - expected).abs() < 0.01,
                            "{distance} pt {angle}°: {shaded} against {expected}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_rim_kept_inside_is_whole_to_a_quarter_point_inside_and_nothing_from_a_quarter_outside() {
        let whole = look(Style::Regular, false, false, true, 36.0, None, 0.0);
        let mut inside = whole;
        keep_rim_inside(&mut inside);
        let (whole, inside) = (
            whole[3..BLUR].as_flattened(),
            inside[3..BLUR].as_flattened(),
        );
        assert_eq!(whole[..24], inside[..24]);
        for profile in [24, 24 + SENT_BINS] {
            let (whole, inside) = (
                &whole[profile..][..SENT_BINS],
                &inside[profile..][..SENT_BINS],
            );
            let bin = |distance: f32| (distance - RIM_START) / RIM_FINE_STEP - 0.5;
            for step in 0..=31 {
                let at = bin(-0.25 - step as f32 * 0.25);
                assert_eq!(tent(at, whole), tent(at, inside));
            }
            assert_ne!(tent(bin(-0.25), inside), 0.0);
            for distance in [0.25, 0.75, 1.25] {
                assert_eq!(tent(bin(distance), inside), 0.0);
            }
        }
    }

    #[test]
    fn the_reduced_fill_is_255_light_and_51_dark_for_regular_and_64_light_and_21_dark_for_clear() {
        let expected = [
            (Style::Regular, false, 255.0),
            (Style::Regular, true, 51.0),
            (Style::Clear, false, 64.0),
            (Style::Clear, true, 21.0),
        ];
        for (style, dark, level) in expected {
            let fill = reduced_fill(&set(style, dark), dark);
            for channel in [fill.r, fill.g, fill.b] {
                let shown = channel.clamp(0.0, 1.0) * 255.0;
                assert!((shown - level).abs() <= 1.0, "{shown} against {level}");
            }
        }
    }

    #[test]
    fn a_regular_glass_of_160_points_and_more_blurs_at_least_a_level_texel_within_the_blur_taps() {
        for dark in [false, true] {
            for shorter in [160.0, 400.0] {
                let [inner, deep, ..] =
                    look(Style::Regular, dark, false, true, shorter, None, 0.0)[BLUR];
                for scale in [1.0, 2.0] {
                    let level = (1 << halvings_for(inner * scale)) as f32;
                    assert!(inner * scale / level >= 1.0, "{inner} pt at {scale}");
                    assert!(deep * scale / level <= 32.0 / 3.0, "{deep} pt at {scale}");
                }
            }
        }
    }
}
