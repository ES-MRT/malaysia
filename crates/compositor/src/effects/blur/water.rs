use std::cell::RefCell;

use smithay::backend::renderer::element::{Element, Id, RenderElement};
use smithay::backend::renderer::gles::{
    Capability, GlesError, GlesFrame, GlesRenderer, GlesTexProgram, Uniform, UniformName,
    UniformType, ffi,
};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::backend::renderer::{Frame, FrameContext, Texture};
use smithay::output::Output;
use smithay::reexports::wayland_server::backend::ObjectId;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::user_data::UserDataMap;
use smithay::utils::{Buffer, Physical, Point, Rectangle, Scale, Size};
use smithay::wayland::compositor::with_states;

use super::{Atlas, Pass, copy, on_framebuffer, roomy, sampled, texel, texture};

const MOST_DROPS: usize = 96;
const PARTS: f32 = 256.0;
const ROOM: f64 = 1.25;
const SHADE: f64 = 3.0;

type Shaped = [i32; 6];

const UNIFORMS: [(&str, UniformType); 8] = [
    ("texel", UniformType::_2f),
    ("valid", UniformType::_2f),
    ("frame_origin", UniformType::_2f),
    ("frame_across", UniformType::_2f),
    ("frame_down", UniformType::_2f),
    ("centre", UniformType::_2f),
    ("look", UniformType::_4f),
    ("points", UniformType::_1f),
];

pub fn compile(renderer: &mut GlesRenderer) -> Result<Option<GlesTexProgram>, GlesError> {
    if !renderer.capabilities().contains(&Capability::Blit) {
        return Ok(None);
    }
    let uniforms = UNIFORMS.map(|(name, kind)| UniformName::new(name, kind));
    renderer
        .compile_custom_texture_shader(include_str!("water.frag"), &uniforms)
        .map(Some)
}

struct Kept {
    id: Id,
    commit: CommitCounter,
    shaped: Shaped,
}

struct Wet {
    teller: ObjectId,
    output: Output,
    drops: Vec<Kept>,
}

type Slot = RefCell<Vec<Wet>>;

pub fn keep_drops(
    surface: &WlSurface,
    (teller, output): (ObjectId, Output),
    rained_on: bool,
    bytes: &[u8],
) {
    let (words, _) = bytes.as_chunks::<4>();
    let (drops, _) = words.as_chunks::<6>();
    let drops = &drops[..drops.len().min(MOST_DROPS)];
    with_states(surface, |states| {
        let slot = states.data_map.get_or_insert(Slot::default);
        let mut wet = slot.borrow_mut();
        let before = wet.iter().position(|wet| wet.output == output);
        if !rained_on {
            if let Some(at) = before {
                wet.swap_remove(at);
            }
            return;
        }
        let at = before.unwrap_or_else(|| {
            wet.push(Wet {
                teller: teller.clone(),
                output,
                drops: Vec::new(),
            });
            wet.len() - 1
        });
        let wet = &mut wet[at];
        wet.teller = teller;
        wet.drops.resize_with(drops.len(), || Kept {
            id: Id::new(),
            commit: CommitCounter::default(),
            shaped: Shaped::default(),
        });
        for (kept, drop) in wet.drops.iter_mut().zip(drops) {
            let shaped = drop.map(i32::from_ne_bytes);
            if std::mem::replace(&mut kept.shaped, shaped) != shaped {
                kept.commit.increment();
            }
        }
    });
}

pub fn drop_drops(surface: &WlSurface, teller: &ObjectId) {
    with_states(surface, |states| {
        if let Some(slot) = states.data_map.get::<Slot>() {
            slot.borrow_mut().retain(|wet| wet.teller != *teller);
        }
    });
}

pub fn wet(surface: &WlSurface) -> bool {
    with_states(surface, |states| {
        let slot = states.data_map.get::<Slot>();
        slot.is_some_and(|slot| !slot.borrow().is_empty())
    })
}

pub struct Water {
    id: Id,
    commit: CommitCounter,
    area: Rectangle<i32, Physical>,
    centre: [f32; 2],
    look: [f32; 4],
    scale: f64,
    program: GlesTexProgram,
    pass: Pass,
}

impl Water {
    pub fn each_on(
        surface: &WlSurface,
        corner: Point<i32, Physical>,
        scale: f64,
        (program, pass): (&GlesTexProgram, &Pass),
        mut push: impl FnMut(Water),
    ) {
        with_states(surface, |states| {
            let Some(slot) = states.data_map.get::<Slot>().map(RefCell::borrow) else {
                return;
            };
            for kept in slot.iter().flat_map(|wet| &wet.drops) {
                let [x, y, radius, stretch, seed, lean] =
                    kept.shaped.map(|part| part as f32 / PARTS);
                let reach =
                    (f64::from(radius) * f64::from(stretch.clamp(1.0, 3.0)) * ROOM + SHADE) * scale;
                let middle = Point::<f64, Physical>::from((
                    f64::from(x) * scale + f64::from(corner.x),
                    f64::from(y) * scale + f64::from(corner.y),
                ));
                let low: Point<i32, Physical> =
                    (middle - Point::from((reach, reach))).to_i32_floor();
                let side = (2.0 * reach).ceil() as i32 + 1;
                if radius <= 0.0 || side > i32::from(i16::MAX) {
                    continue;
                }
                let centre = middle - low.to_f64();
                push(Water {
                    id: kept.id.clone(),
                    commit: kept.commit,
                    area: Rectangle::new(low, Size::from((side, side))),
                    centre: [centre.x as f32, centre.y as f32],
                    look: [radius * scale as f32, stretch.max(0.1), seed, lean],
                    scale,
                    program: program.clone(),
                    pass: pass.clone(),
                });
            }
        });
    }
}

impl Element for Water {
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

impl RenderElement<GlesRenderer> for Water {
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
            .get_or_insert(|| RefCell::new(None::<Atlas>))
            .borrow_mut();
        let holds = |kept: &Atlas| {
            let size = kept.0.size();
            size.w >= visible.size.w && size.h >= visible.size.h
        };
        let captured = match slot.take().filter(holds) {
            Some(kept) => kept,
            None => Atlas(texture(frame.renderer().as_mut(), roomy(visible.size))?),
        };
        let captured = &slot.insert(captured).0;
        let pass = &self.pass;
        frame.with_context(|gl| {
            pass.within(gl, || {
                copy(
                    gl,
                    pass.framebuffers[0],
                    visible,
                    captured,
                    Rectangle::from_size(visible.size),
                    ffi::NEAREST,
                );
            })
        })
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
        let (Some(Atlas(captured)), Some((visible, whole))) =
            (slot.as_ref(), on_framebuffer(frame, dst))
        else {
            return Ok(());
        };
        let (src, [origin, across, down]) =
            sampled(frame, visible, whole, captured.size(), (1.0, 1.0), dst.loc);
        let transform = frame.transformation().invert();
        frame.render_texture_from_to(
            captured,
            src,
            dst,
            damage,
            &[],
            transform,
            1.0,
            Some(&self.program),
            &[
                Uniform::new("texel", texel(captured)),
                Uniform::new("valid", [visible.size.w as f32, visible.size.h as f32]),
                Uniform::new("frame_origin", origin),
                Uniform::new("frame_across", across),
                Uniform::new("frame_down", down),
                Uniform::new("centre", self.centre),
                Uniform::new("look", self.look),
                Uniform::new("points", self.scale as f32),
            ],
        )
    }
}
