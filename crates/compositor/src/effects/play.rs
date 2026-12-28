use config::{GameScaling, Sharpness};
use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, WaylandSurfaceTexture,
};
use smithay::backend::renderer::element::{Element as Drawn, Id, Kind, RenderElement};
use smithay::backend::renderer::gles::{
    GlesError, GlesFrame, GlesRenderer, GlesTexProgram, Uniform, UniformName, UniformType,
};
use smithay::backend::renderer::utils::{CommitCounter, DamageSet, OpaqueRegions};
use smithay::backend::renderer::{FrameContext, Renderer, Texture, TextureFilter};
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::user_data::UserDataMap;
use smithay::utils::{Buffer, Physical, Rectangle, Scale, Transform};

use super::label::centred;
use super::{Badge, Effects, pixels, solid};
use crate::displays::output_geometry;
use crate::game::{fits, whole_area};
use crate::state::Element;

pub fn compile(renderer: &mut GlesRenderer) -> Result<GlesTexProgram, GlesError> {
    renderer.compile_custom_texture_shader(
        include_str!("play.frag"),
        &[
            UniformName::new("texel", UniformType::_2f),
            UniformName::new("smoothed", UniformType::_1f),
            UniformName::new("sharpness", UniformType::_1f),
        ],
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct GameLook {
    pub surface: WlSurface,
    pub scaling: GameScaling,
    pub sharpness: Sharpness,
}

const PLAYED: usize = 1 << (usize::BITS - 1);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sampling {
    Whole,
    Sharpened { smoothed: bool, sharpness: f32 },
}

pub struct Played {
    surface: WaylandSurfaceRenderElement<GlesRenderer>,
    area: Rectangle<i32, Physical>,
    sampling: Sampling,
    program: GlesTexProgram,
}

fn sampling(look: &GameLook, enlarged: bool) -> Option<Sampling> {
    let chosen = match look.sharpness {
        Sharpness::None => 0.0,
        Sharpness::Medium => design::GAME_SHARPNESS_MEDIUM,
        Sharpness::High => design::GAME_SHARPNESS_HIGH,
    };
    match look.scaling {
        GameScaling::Whole if enlarged => Some(Sampling::Whole),
        GameScaling::Sharp if enlarged => Some(Sampling::Sharpened {
            smoothed: true,
            sharpness: chosen.max(design::GAME_SHARPNESS_MEDIUM),
        }),
        _ => (chosen > 0.0).then_some(Sampling::Sharpened {
            smoothed: false,
            sharpness: chosen,
        }),
    }
}

impl Effects {
    pub(super) fn push_played(
        &self,
        root: &WlSurface,
        screen: Rectangle<i32, Physical>,
        surface: WaylandSurfaceRenderElement<GlesRenderer>,
        scale: f64,
        frame: &mut Vec<Element>,
    ) -> Option<WaylandSurfaceRenderElement<GlesRenderer>> {
        let game = self.game.borrow();
        let Some(sampling) = game
            .as_ref()
            .filter(|look| look.surface == *root && surface.geometry(scale.into()) == screen)
            .and_then(|look| sampling(look, fits(surface.src().size, screen.size)))
        else {
            return Some(surface);
        };
        let area = match sampling {
            Sampling::Whole => whole_area(screen, surface.src().size),
            Sampling::Sharpened { .. } => screen,
        };
        frame.push(Element::Played(Played {
            surface,
            area,
            sampling,
            program: self.play.clone(),
        }));
        if area != screen {
            frame.push(solid(&self.game_bars, screen, design::GAME_BARS));
        }
        None
    }

    pub fn push_game_figures(
        &self,
        renderer: &mut GlesRenderer,
        output: &Output,
        figures: &str,
        frame: &mut Vec<Element>,
    ) {
        let scale = output.current_scale().fractional_scale();
        let mut labels = self.labels.borrow_mut();
        let width = (f64::from(output_geometry(output).size.w) * scale) as i32;
        let Some(text) = labels.game_figures(renderer, figures, width, scale) else {
            return;
        };
        let [across, down] = [design::STICKY_KEYS_MARGIN, design::STICKY_KEYS_GAP]
            .map(|inset| pixels(f64::from(inset), scale));
        let plate = Rectangle::new(
            (across, across).into(),
            (text.pixels.w + 2 * across, text.pixels.h + down).into(),
        );
        frame.extend(text.element(centred(text.pixels, plate), plate, 1.0, scale));
        frame.push(Element::Badge(Badge::new(
            self.game_figures.clone(),
            self.shape(plate, design::STICKY_KEYS_RADIUS * scale as f32),
            design::STICKY_KEYS_FILL.premultiplied(),
            ctdesign::Rgba::TRANSPARENT.premultiplied(),
            0.0,
            0.0,
            self.badge.clone(),
        )));
    }
}

impl Drawn for Played {
    fn id(&self) -> &Id {
        self.surface.id()
    }

    fn current_commit(&self) -> CommitCounter {
        let drawn = self.surface.current_commit();
        let commits = drawn.distance(Some(CommitCounter::default()));
        CommitCounter::from(commits.unwrap_or_default() ^ PLAYED)
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        self.surface.src()
    }

    fn transform(&self) -> Transform {
        self.surface.transform()
    }

    fn geometry(&self, _scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.area
    }

    fn damage_since(
        &self,
        _scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        match commit == Some(self.current_commit()) {
            true => DamageSet::default(),
            false => DamageSet::from_slice(&[Rectangle::from_size(self.area.size)]),
        }
    }

    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        let whole = Rectangle::from_size(self.surface.geometry(scale).size);
        let opaque = self
            .surface
            .opaque_regions(scale)
            .iter()
            .any(|region| region.contains_rect(whole));
        match opaque {
            true => OpaqueRegions::from_slice(&[Rectangle::from_size(self.area.size)]),
            false => OpaqueRegions::default(),
        }
    }

    fn alpha(&self) -> f32 {
        self.surface.alpha()
    }

    fn kind(&self) -> Kind {
        self.surface.kind()
    }
}

impl RenderElement<GlesRenderer> for Played {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&UserDataMap>,
    ) -> Result<(), GlesError> {
        let WaylandSurfaceTexture::Texture(texture) = self.surface.texture() else {
            return self
                .surface
                .draw(frame, src, dst, damage, opaque_regions, cache);
        };
        let Sampling::Sharpened {
            smoothed,
            sharpness,
        } = self.sampling
        else {
            frame
                .renderer()
                .as_mut()
                .upscale_filter(TextureFilter::Nearest)?;
            let drawn = self
                .surface
                .draw(frame, src, dst, damage, opaque_regions, cache);
            frame
                .renderer()
                .as_mut()
                .upscale_filter(TextureFilter::Linear)?;
            return drawn;
        };
        let size = texture.size().to_f64();
        frame.render_texture_from_to(
            texture,
            src,
            dst,
            damage,
            opaque_regions,
            self.surface.transform(),
            self.surface.alpha(),
            Some(&self.program),
            &[
                Uniform::new("texel", [1.0 / size.w as f32, 1.0 / size.h as f32]),
                Uniform::new("smoothed", f32::from(u8::from(smoothed))),
                Uniform::new("sharpness", sharpness),
            ],
        )
    }
}
