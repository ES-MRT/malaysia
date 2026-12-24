use limitless::server::effects::limitless_effects_v1::limitless_effects_v1::{
    self, LimitlessEffectsV1,
};
use limitless::server::effects::limitless_effects_v1::limitless_glass_effect_v1::{
    self, LimitlessGlassEffectV1, Place, Style,
};
use limitless::server::effects::limitless_effects_v1::limitless_scroll_edge_effect_v1::{
    self, Edge, LimitlessScrollEdgeEffectV1,
};
use limitless::server::effects::limitless_effects_v1::limitless_visual_effect_v1::{
    self, LimitlessVisualEffectV1, Material,
};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, DataInit, DisplayHandle, New, Resource, Weak};
use smithay::utils::{Logical, Rectangle};
use smithay::wayland::compositor::{Cacheable, SurfaceData, with_states};
use smithay::wayland::{Dispatch2, GlobalDispatch2};

use crate::state::State;

pub const VERSION: u32 = 9;
pub const MAX_RECTS: usize = 32;

pub type Rects = [Rectangle<i32, Logical>; MAX_RECTS];

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Material(Material),
    Glass(Style),
}

#[derive(Clone, Copy, Default)]
pub struct EffectState {
    pub kind: Option<Kind>,
    pub place: Option<Place>,
    pub radius: u32,
    pub rects: Rects,
    pub radii: [u32; MAX_RECTS],
    pub clips: Rects,
    pub opacity: Option<f32>,
    pub turn: f32,
    pub masked: bool,
    pub tint: Option<f32>,
    pub styles: [Option<Style>; MAX_RECTS],
    pub commit: CommitCounter,
}

impl Cacheable for EffectState {
    fn commit(&mut self, _dh: &DisplayHandle) -> Self {
        *self
    }

    fn merge_into(self, into: &mut Self, _dh: &DisplayHandle) {
        if (
            self.kind,
            self.place,
            self.radius,
            self.rects,
            self.radii,
            self.clips,
            self.opacity,
            self.turn,
            self.masked,
            self.tint,
            self.styles,
        ) != (
            into.kind,
            into.place,
            into.radius,
            into.rects,
            into.radii,
            into.clips,
            into.opacity,
            into.turn,
            into.masked,
            into.tint,
            into.styles,
        ) {
            *into = EffectState {
                commit: into.commit,
                ..self
            };
            into.commit.increment();
        }
    }
}

pub fn committed(states: &SurfaceData) -> EffectState {
    *states.cached_state.get::<EffectState>().current()
}

#[derive(Clone, Copy, Default)]
pub struct ScrollEdgeState {
    pub edge: Option<Edge>,
    pub depth: i32,
    pub soft: bool,
    pub commit: CommitCounter,
}

impl Cacheable for ScrollEdgeState {
    fn commit(&mut self, _dh: &DisplayHandle) -> Self {
        *self
    }

    fn merge_into(self, into: &mut Self, _dh: &DisplayHandle) {
        if (self.edge, self.depth, self.soft) != (into.edge, into.depth, into.soft) {
            *into = ScrollEdgeState {
                commit: into.commit,
                ..self
            };
            into.commit.increment();
        }
    }
}

pub fn committed_scroll_edge(states: &SurfaceData) -> ScrollEdgeState {
    *states.cached_state.get::<ScrollEdgeState>().current()
}

const FARTHEST: i32 = i16::MAX as i32;

pub fn parsed(bytes: &[u8]) -> Rects {
    let mut rects = Rects::default();
    let (words, _) = bytes.as_chunks::<4>();
    let (quads, _) = words.as_chunks::<4>();
    for (rect, quad) in rects.iter_mut().zip(quads) {
        let [x, y, width, height] =
            quad.map(|word| i32::from_ne_bytes(word).clamp(-FARTHEST, FARTHEST));
        if width > 0 && height > 0 {
            *rect = Rectangle::new((x, y).into(), (width, height).into());
        }
    }
    rects
}

pub struct EffectsManager;

struct EffectSurface(Weak<WlSurface>);

impl EffectSurface {
    fn edit<T: Cacheable + Send + 'static>(&self, edit: impl FnOnce(&mut T)) {
        if let Ok(surface) = self.0.upgrade() {
            with_states(&surface, |states| {
                edit(states.cached_state.get::<T>().pending());
            });
        }
    }
}

struct Ignored;

impl GlobalDispatch2<LimitlessEffectsV1, State> for EffectsManager {
    fn bind(
        &self,
        _state: &mut State,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<LimitlessEffectsV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        data_init.init(resource, EffectsManager);
    }
}

impl Dispatch2<LimitlessEffectsV1, State> for EffectsManager {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        _resource: &LimitlessEffectsV1,
        request: limitless_effects_v1::Request,
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        match request {
            limitless_effects_v1::Request::CreateVisualEffect { id, surface } => {
                data_init.init(id, EffectSurface(surface.downgrade()));
            }
            limitless_effects_v1::Request::CreateGlassEffect { id, surface } => {
                data_init.init(id, EffectSurface(surface.downgrade()));
            }
            limitless_effects_v1::Request::CreateGlassContainer { id } => {
                data_init.init(id, Ignored);
            }
            limitless_effects_v1::Request::CreateScrollEdgeEffect { id, surface } => {
                data_init.init(id, EffectSurface(surface.downgrade()));
            }
            _ => {}
        }
    }
}

impl Dispatch2<LimitlessVisualEffectV1, State> for EffectSurface {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        _resource: &LimitlessVisualEffectV1,
        request: limitless_visual_effect_v1::Request,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        self.edit(|pending: &mut EffectState| match request {
            limitless_visual_effect_v1::Request::SetMaterial { material } => {
                pending.kind = material.into_result().ok().map(Kind::Material);
            }
            limitless_visual_effect_v1::Request::SetShape { radius, rects } => {
                pending.radius = radius;
                pending.rects = parsed(&rects);
                pending.radii = [radius; MAX_RECTS];
                pending.clips = Rects::default();
            }
            limitless_visual_effect_v1::Request::SetOpacity { opacity } => {
                pending.opacity = Some(opacity.clamp(0.0, 1.0) as f32);
            }
            limitless_visual_effect_v1::Request::SetRotation { degrees } => {
                pending.turn = degrees as f32;
            }
            limitless_visual_effect_v1::Request::Destroy => {
                *pending = EffectState::default();
            }
            _ => {}
        });
    }
}

impl Dispatch2<LimitlessGlassEffectV1, State> for EffectSurface {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        _resource: &LimitlessGlassEffectV1,
        request: limitless_glass_effect_v1::Request,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        self.edit(|pending: &mut EffectState| match request {
            limitless_glass_effect_v1::Request::SetStyle { style } => {
                pending.kind = style.into_result().ok().map(Kind::Glass);
            }
            limitless_glass_effect_v1::Request::SetPlace { place } => {
                pending.place = place.into_result().ok();
            }
            limitless_glass_effect_v1::Request::SetShape { radius, rects } => {
                pending.radius = radius;
                pending.rects = parsed(&rects);
                pending.radii = [radius; MAX_RECTS];
                pending.clips = Rects::default();
                pending.styles = [None; MAX_RECTS];
            }
            limitless_glass_effect_v1::Request::SetRadii { radii } => {
                let (words, _) = radii.as_chunks::<4>();
                for (radius, word) in pending.radii.iter_mut().zip(words) {
                    *radius = u32::from_ne_bytes(*word);
                }
            }
            limitless_glass_effect_v1::Request::SetClips { clips } => {
                pending.clips = parsed(&clips);
            }
            limitless_glass_effect_v1::Request::SetMask { masked } => {
                pending.masked = masked != 0;
            }
            limitless_glass_effect_v1::Request::SetTint { amount } => {
                pending.tint = (amount >= 0.0).then_some(amount.min(1.0) as f32);
            }
            limitless_glass_effect_v1::Request::SetStyles { styles } => {
                let (words, _) = styles.as_chunks::<4>();
                for (style, word) in pending.styles.iter_mut().zip(words) {
                    *style = Style::try_from(u32::from_ne_bytes(*word)).ok();
                }
            }
            limitless_glass_effect_v1::Request::Destroy => {
                *pending = EffectState::default();
            }
            _ => {}
        });
    }
}

impl Dispatch2<LimitlessScrollEdgeEffectV1, State> for EffectSurface {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        _resource: &LimitlessScrollEdgeEffectV1,
        request: limitless_scroll_edge_effect_v1::Request,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        self.edit(|pending: &mut ScrollEdgeState| match request {
            limitless_scroll_edge_effect_v1::Request::SetEdge { edge } => {
                pending.edge = edge.into_result().ok();
            }
            limitless_scroll_edge_effect_v1::Request::SetStyle { style } => {
                pending.soft =
                    style.into_result().ok() == Some(limitless_scroll_edge_effect_v1::Style::Soft);
            }
            limitless_scroll_edge_effect_v1::Request::SetDepth { depth } => {
                pending.depth = i32::try_from(depth).map_or(FARTHEST, |depth| depth.min(FARTHEST));
            }
            limitless_scroll_edge_effect_v1::Request::Destroy => {
                *pending = ScrollEdgeState::default();
            }
            _ => {}
        });
    }
}

impl<I: Resource> Dispatch2<I, State> for Ignored {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        _resource: &I,
        _request: I::Request,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rect_from_a_client_stays_within_what_a_surface_can_measure() {
        let words = [i32::MIN, i32::MAX, i32::MAX, 7];
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_ne_bytes()).collect();
        let rect = parsed(&bytes)[0];
        assert_eq!(
            (rect.loc.x, rect.loc.y, rect.size.w, rect.size.h),
            (-FARTHEST, FARTHEST, FARTHEST, 7)
        );
    }
}
