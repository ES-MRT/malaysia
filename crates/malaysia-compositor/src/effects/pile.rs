use std::cell::RefCell;

use malaysia_design::{SNOW_SHADE, SNOW_WHITE};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::{Element, Id, RenderElement};
use smithay::backend::renderer::gles::{
    GlesError, GlesFrame, GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName,
    UniformType,
};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::backend::renderer::{ImportMem, Texture};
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
    id: Id,
    commit: CommitCounter,
    texture: GlesTexture,
    cell: u32,
    depth: u32,
}

type Slot = RefCell<Option<Kept>>;

pub fn keep_pile(
    renderer: &mut GlesRenderer,
    surface: &WlSurface,
    teller: ObjectId,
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
        let slot = states.data_map.get_or_insert(|| Slot::new(None));
        let mut kept = slot.borrow_mut();
        if texels.is_empty() {
            *kept = None;
            return Ok(());
        }
        let (id, mut commit, texture) = match kept.take() {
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
        *kept = Some(Kept {
            teller,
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
            slot.borrow_mut().take_if(|kept| kept.teller == *teller);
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
    pub fn on(
        surface: &WlSurface,
        corner: Point<i32, Physical>,
        scale: f64,
        opacity: f32,
        program: &GlesTexProgram,
    ) -> Option<Pile> {
        with_states(surface, |states| {
            let slot = states.data_map.get::<Slot>()?.borrow();
            let kept = slot.as_ref()?;
            let width = f64::from(kept.texture.width() * kept.cell);
            let area = Rectangle::new(
                Point::from((0.0, f64::from(kept.depth) - TALLEST)),
                Size::from((width, TALLEST)),
            );
            let mut area: Rectangle<i32, Physical> = area.to_physical_precise_round(scale);
            area.loc += corner;
            Some(Pile {
                id: kept.id.clone(),
                commit: kept.commit,
                texture: kept.texture.clone(),
                area,
                opacity,
                program: program.clone(),
            })
        })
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
