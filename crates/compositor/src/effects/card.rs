use ctdesign::{BoxShadow, Rgba};
use design::{STAGE_DISTANCE, STAGE_SHADE, STAGE_SHADOW};
use smithay::backend::renderer::Texture;
use smithay::backend::renderer::element::{Element, Id, RenderElement};
use smithay::backend::renderer::gles::{
    GlesError, GlesFrame, GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName,
    UniformType,
};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::utils::user_data::UserDataMap;
use smithay::utils::{Buffer, Physical, Point, Rectangle, Scale, Size, Transform};

use super::Effects;
use super::shadow::scaled;
use crate::state as render;

pub fn compile(renderer: &mut GlesRenderer) -> Result<GlesTexProgram, GlesError> {
    renderer.compile_custom_texture_shader(
        include_str!("card.frag"),
        &[
            UniformName::new("area", UniformType::_2f),
            UniformName::new("centre", UniformType::_2f),
            UniformName::new("half_size", UniformType::_2f),
            UniformName::new("turn", UniformType::_2f),
            UniformName::new("distance", UniformType::_1f),
            UniformName::new("frame", UniformType::_4f),
            UniformName::new("texels", UniformType::_2f),
            UniformName::new("radius", UniformType::_1f),
            UniformName::new("base", UniformType::_4f),
            UniformName::new("shade", UniformType::_4f),
            UniformName::new("shadow", UniformType::_3f),
        ],
    )
}

pub struct Card {
    pub id: Id,
    pub commit: CommitCounter,
    pub texture: GlesTexture,
    pub frame: Rectangle<f64, Buffer>,
    pub centre: Point<f64, Physical>,
    pub size: Size<f64, Physical>,
    pub turn: f64,
    pub distance: f64,
    pub radius: f64,
    pub base: [f32; 4],
    pub shade: [f32; 4],
    pub shadow: BoxShadow,
    pub opacity: f32,
    pub program: GlesTexProgram,
}

pub fn turned(x: f64, turn: f64, distance: f64) -> (f64, f64) {
    let nearness = distance / (distance + x * turn.sin());
    (x * turn.cos() * nearness, nearness)
}

impl Card {
    fn area(&self) -> Rectangle<i32, Physical> {
        let reach = f64::from(3.0 * self.shadow.sigma + self.shadow.y_offset) + 1.0;
        let half = self.size.downscale(2.0);
        let (left, left_near) = turned(-half.w - reach, self.turn, self.distance);
        let (right, right_near) = turned(half.w + reach, self.turn, self.distance);
        let tall = (half.h + reach) * left_near.max(right_near);
        Rectangle::from_extremities(
            (self.centre + Point::from((left, -tall))).to_i32_floor(),
            (self.centre + Point::from((right, tall))).to_i32_ceil(),
        )
    }
}

impl Element for Card {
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

    fn alpha(&self) -> f32 {
        self.opacity
    }
}

impl RenderElement<GlesRenderer> for Card {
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
        let centre = self.centre - area.loc.to_f64();
        let texels = self.texture.size().to_f64();
        let BoxShadow {
            sigma,
            y_offset,
            opacity,
        } = self.shadow;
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
                Uniform::new("area", [area.size.w as f32, area.size.h as f32]),
                Uniform::new("centre", [centre.x as f32, centre.y as f32]),
                Uniform::new(
                    "half_size",
                    [self.size.w as f32 / 2.0, self.size.h as f32 / 2.0],
                ),
                Uniform::new("turn", [self.turn.cos() as f32, self.turn.sin() as f32]),
                Uniform::new("distance", self.distance as f32),
                Uniform::new(
                    "frame",
                    [
                        (self.frame.loc.x / texels.w) as f32,
                        (self.frame.loc.y / texels.h) as f32,
                        (self.frame.size.w / texels.w) as f32,
                        (self.frame.size.h / texels.h) as f32,
                    ],
                ),
                Uniform::new("texels", [texels.w as f32, texels.h as f32]),
                Uniform::new("radius", self.radius as f32),
                Uniform::new("base", self.base),
                Uniform::new("shade", self.shade),
                Uniform::new("shadow", [sigma.max(0.01), y_offset, opacity]),
            ],
        )
    }
}

pub struct CardLook {
    pub id: Id,
    pub commit: CommitCounter,
    pub texture: GlesTexture,
    pub frame: Rectangle<f64, Buffer>,
    pub centre: Point<f64, Physical>,
    pub size: Size<f64, Physical>,
    pub turn: f64,
    pub radius: f64,
    pub waiting: f64,
    pub opacity: f32,
    pub scale: f64,
}

impl Effects {
    pub fn card(&self, look: CardLook) -> render::Element {
        let waiting = look.waiting as f32;
        let (stage, strip) = (self.shadow_scheme.main, STAGE_SHADOW);
        let mixed = |stage: f32, strip: f32| stage + (strip - stage) * waiting;
        let shadow = BoxShadow {
            sigma: mixed(stage.sigma, strip.sigma),
            y_offset: mixed(stage.y_offset, strip.y_offset),
            opacity: mixed(stage.opacity, strip.opacity),
        };
        let Rgba { r, g, b, a } = STAGE_SHADE;
        render::Element::Card(Card {
            id: look.id,
            commit: look.commit,
            texture: look.texture,
            frame: look.frame,
            centre: look.centre,
            size: look.size,
            turn: look.turn,
            distance: STAGE_DISTANCE * look.scale,
            radius: look.radius,
            base: self.paper.premultiplied(),
            shade: [r, g, b, a * waiting],
            shadow: scaled(shadow, look.scale),
            opacity: look.opacity,
            program: self.card.clone(),
        })
    }

    pub fn flat_card(
        &self,
        texture: GlesTexture,
        frame: Rectangle<f64, Buffer>,
        size: Size<i32, Physical>,
    ) -> render::Element {
        let size = size.to_f64();
        render::Element::Card(Card {
            id: Id::new(),
            commit: CommitCounter::default(),
            texture,
            frame,
            centre: size.downscale(2.0).to_point(),
            size,
            turn: 0.0,
            distance: STAGE_DISTANCE,
            radius: 0.0,
            base: [0.0; 4],
            shade: [0.0; 4],
            shadow: BoxShadow {
                sigma: 0.0,
                y_offset: 0.0,
                opacity: 0.0,
            },
            opacity: 1.0,
            program: self.card.clone(),
        })
    }
}
