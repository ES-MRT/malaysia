use malaysia_config::Orientation;
use smithay::backend::renderer::Texture;
use smithay::backend::renderer::element::{Element, Id, RenderElement};
use smithay::backend::renderer::gles::{
    GlesError, GlesFrame, GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName,
    UniformType,
};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::utils::user_data::UserDataMap;
use smithay::utils::{Buffer, Physical, Rectangle, Scale, Transform};

use super::clip::round_edges;

pub fn compile(renderer: &mut GlesRenderer) -> Result<GlesTexProgram, GlesError> {
    renderer.compile_custom_texture_shader(
        include_str!("genie.frag"),
        &[
            UniformName::new("area", UniformType::_2f),
            UniformName::new("window", UniformType::_4f),
            UniformName::new("slot", UniformType::_4f),
            UniformName::new("pinch", UniformType::_1f),
            UniformName::new("slide", UniformType::_1f),
            UniformName::new("funnel", UniformType::_1f),
            UniformName::new("mouth", UniformType::_1f),
            UniformName::new("turn", UniformType::_1f),
            UniformName::new("flip", UniformType::_1f),
        ],
    )
}

pub struct Genie {
    pub id: Id,
    pub commit: CommitCounter,
    pub texture: GlesTexture,
    pub window: Rectangle<f64, Physical>,
    pub slot: Rectangle<f64, Physical>,
    pub pinch: f32,
    pub slide: f32,
    pub funnel: f32,
    pub mouth: f32,
    pub edge: Orientation,
    pub program: GlesTexProgram,
}

impl Genie {
    fn area(&self) -> Rectangle<i32, Physical> {
        round_edges(self.window.merge(self.slot))
    }
}

fn relative(rectangle: Rectangle<f64, Physical>, area: Rectangle<i32, Physical>) -> [f32; 4] {
    let at = rectangle.loc - area.loc.to_f64();
    [
        at.x as f32,
        at.y as f32,
        rectangle.size.w as f32,
        rectangle.size.h as f32,
    ]
}

impl Element for Genie {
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
        self.area()
    }
}

impl RenderElement<GlesRenderer> for Genie {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
        _cache: Option<&UserDataMap>,
    ) -> Result<(), GlesError> {
        let area = self.area();
        let (turn, flip) = match self.edge {
            Orientation::Bottom => (0.0, 0.0),
            Orientation::Left => (1.0, 1.0),
            Orientation::Right => (1.0, 0.0),
        };
        frame.render_texture_from_to(
            &self.texture,
            src,
            dst,
            damage,
            &[],
            Transform::Normal,
            1.0,
            Some(&self.program),
            &[
                Uniform::new("area", [area.size.w as f32, area.size.h as f32]),
                Uniform::new("window", relative(self.window, area)),
                Uniform::new("slot", relative(self.slot, area)),
                Uniform::new("pinch", self.pinch),
                Uniform::new("slide", self.slide),
                Uniform::new("funnel", self.funnel),
                Uniform::new("mouth", self.mouth),
                Uniform::new("turn", turn),
                Uniform::new("flip", flip),
            ],
        )
    }
}
