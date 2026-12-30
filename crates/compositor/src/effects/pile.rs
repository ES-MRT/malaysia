use std::cell::RefCell;

use design::{SNOW_SHADE, SNOW_WHITE};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::{Element, Id, RenderElement};
use smithay::backend::renderer::gles::{
    GlesError, GlesFrame, GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName,
    UniformType,
};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::backend::renderer::{ImportMem, Texture};
use smithay::output::Output;
use smithay::reexports::wayland_server::backend::ObjectId;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::user_data::UserDataMap;
use smithay::utils::{Buffer, Physical, Point, Rectangle, Scale, Size, Transform};
use smithay::wayland::compositor::with_states;

const TALLEST: f64 = 32.0;

pub fn compile(renderer: &mut GlesRenderer) -> Result<GlesTexProgram, GlesError> {
    renderer.compile_custom_texture_shader(
        include_str!("pile.frag"),
        &[
            UniformName::new("tallest", UniformType::_1f),
            UniformName::new("white", UniformType::_3f),
            UniformName::new("shade", UniformType::_3f),
        ],
    )
}

struct Kept {
    teller: ObjectId,
    output: Output,
    id: Id,
    commit: CommitCounter,
    texture: GlesTexture,
    cell: u32,
    depth: u32,
}

type Slot = RefCell<Vec<Kept>>;

pub fn keep_pile(
    renderer: &mut GlesRenderer,
    surface: &WlSurface,
    (teller, output): (ObjectId, Output),
    (cell, depth): (u32, u32),
    cells: &[u8],
) -> Result<(), GlesError> {
    let (cells, _) = cells.as_chunks::<2>();
    let texels: Vec<[u8; 4]> = cells
        .iter()
        .map(|[reach, solid]| [*reach, *solid, 0, u8::MAX])
        .collect();
    let size = Size::from((texels.len() as i32, 1));
    with_states(surface, |states| {
        let slot = states.data_map.get_or_insert(Slot::default);
        let mut kept = slot.borrow_mut();
        let before = kept.iter().position(|kept| kept.output == output);
        let before = before.map(|at| kept.swap_remove(at));
        if texels.is_empty() {
            return Ok(());
        }
        let (id, mut commit, texture) = match before {
            Some(kept) => (kept.id, kept.commit, Some(kept.texture)),
            None => (Id::new(), CommitCounter::default(), None),
        };
        let texels = texels.as_flattened();
        let texture = match texture.filter(|texture| texture.size() == size) {
            Some(texture) => {
                renderer.update_memory(&texture, texels, Rectangle::from_size(size))?;
                texture
            }
            None => renderer.import_memory(texels, Fourcc::Abgr8888, size, false)?,
        };
        commit.increment();
        kept.push(Kept {
            teller,
            output,
            id,
            commit,
            texture,
            cell,
            depth,
        });
        Ok(())
    })
}

pub fn drop_pile(surface: &WlSurface, teller: &ObjectId) {
    with_states(surface, |states| {
        if let Some(slot) = states.data_map.get::<Slot>() {
            slot.borrow_mut().retain(|kept| kept.teller != *teller);
        }
    });
}

pub fn shed_piles(surface: &WlSurface) {
    with_states(surface, |states| {
        if let Some(slot) = states.data_map.get::<Slot>() {
            slot.borrow_mut().clear();
        }
    });
}

pub struct Pile {
    id: Id,
    commit: CommitCounter,
    texture: GlesTexture,
    area: Rectangle<i32, Physical>,
    opacity: f32,
    program: GlesTexProgram,
}

impl Pile {
    pub fn each_on(
        surface: &WlSurface,
        corner: Point<i32, Physical>,
        scale: f64,
        opacity: f32,
        program: &GlesTexProgram,
        mut push: impl FnMut(Pile),
    ) {
        with_states(surface, |states| {
            let Some(slot) = states.data_map.get::<Slot>().map(RefCell::borrow) else {
                return;
            };
            for kept in slot.iter() {
                let width = f64::from(kept.texture.width() * kept.cell);
                let area = Rectangle::new(
                    Point::from((0.0, f64::from(kept.depth) - TALLEST)),
                    Size::from((width, TALLEST)),
                );
                let mut area: Rectangle<i32, Physical> = area.to_physical_precise_round(scale);
                area.loc += corner;
                push(Pile {
                    id: kept.id.clone(),
                    commit: kept.commit,
                    texture: kept.texture.clone(),
                    area,
                    opacity,
                    program: program.clone(),
                });
            }
        });
    }
}

impl Element for Pile {
    fn id(&self) -> &Id {
        &self.id
    }

    fn current_commit(&self) -> CommitCounter {
        self.commit
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        Rectangle::from_size(self.texture.size().to_f64())
    }

    fn geometry(&self, _scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.area
    }

    fn alpha(&self) -> f32 {
        self.opacity
    }
}

impl RenderElement<GlesRenderer> for Pile {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
        _cache: Option<&UserDataMap>,
    ) -> Result<(), GlesError> {
        frame.render_texture_from_to(
            &self.texture,
            src,
            dst,
            damage,
            &[],
            Transform::Normal,
            self.opacity,
            Some(&self.program),
            &[
                Uniform::new("tallest", TALLEST as f32),
                Uniform::new("white", SNOW_WHITE),
                Uniform::new("shade", SNOW_SHADE),
            ],
        )
    }
}
