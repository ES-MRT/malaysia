use std::collections::HashMap;
use std::time::Duration;

use smithay::backend::renderer::element::{RenderElementState, RenderElementStates};
use smithay::desktop::utils::{
    surface_primary_scanout_output, update_surface_primary_scanout_output,
};
use smithay::desktop::{LayerMap, LayerSurface, layer_map_for_output};
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Rectangle};
use smithay::wayland::shell::wlr_layer::Layer;

use config::LOCK_DESKTOP;

use crate::layers::{SCREENSHOT, is_haibara};
use crate::pacing::Pacing;
use crate::protocols::window_style::wallpaper_desktop;

pub mod tint;

pub const HIDDEN_FRAME_INTERVAL: Duration = Duration::from_secs(1);
const BARELY_SHOWN_PARTS: usize = 5;

fn backgrounds(layers: &LayerMap) -> impl Iterator<Item = (&WlSurface, Rectangle<i32, Logical>)> {
    layers
        .layers_on(Layer::Background)
        .rev()
        .filter_map(|layer| Some((layer.wl_surface(), layers.layer_geometry(layer)?)))
}

fn has_own(layers: &LayerMap, desktop: u32) -> bool {
    backgrounds(layers)
        .any(|(surface, area)| wallpaper_desktop(surface) == desktop && !area.is_empty())
}

pub fn wallpapers(
    layers: &LayerMap,
    desktop: Option<u32>,
) -> impl Iterator<Item = (&WlSurface, Rectangle<i32, Logical>)> {
    let shown = desktop
        .filter(|&desktop| has_own(layers, desktop))
        .unwrap_or(0);
    backgrounds(layers).filter(move |(surface, _)| wallpaper_desktop(surface) == shown)
}

pub fn lock_desktop(layers: &LayerMap) -> Option<u32> {
    has_own(layers, LOCK_DESKTOP).then_some(LOCK_DESKTOP)
}

pub fn is_on_lock(layer: &LayerSurface) -> bool {
    layer.layer() == Layer::Background && wallpaper_desktop(layer.wl_surface()) == LOCK_DESKTOP
}

pub fn update_wallpaper_scanout(layers: &LayerMap, output: &Output, states: &RenderElementStates) {
    let smallest_shown_area = output.current_mode().map_or(0, |mode| {
        (mode.size.w * mode.size.h) as usize / BARELY_SHOWN_PARTS
    });
    let hidden = RenderElementStates {
        states: HashMap::new(),
    };
    for layer in layers.layers() {
        let wallpaper = layer.layer() == Layer::Background;
        layer.with_surfaces(|surface, data| {
            let barely_shown = wallpaper
                && states
                    .element_render_state(surface)
                    .is_some_and(|state| state.visible_area < smallest_shown_area);
            update_surface_primary_scanout_output(
                surface,
                output,
                data,
                None,
                if barely_shown { &hidden } else { states },
                the_output_it_is_drawn_on,
            );
        });
    }
}

fn the_output_it_is_drawn_on<'a>(
    _: &'a Output,
    _: &'a RenderElementState,
    drawn_on: &'a Output,
    _: &'a RenderElementState,
) -> &'a Output {
    drawn_on
}

pub fn send_wallpaper_frames(
    drawn: (&Output, Duration),
    pacing: &Pacing,
    rained_on: bool,
    lock_shown: bool,
    time: Duration,
) {
    let (output, _) = drawn;
    let layers = layer_map_for_output(output);
    for layer in layers
        .layers()
        .filter(|layer| lock_shown || !is_on_lock(layer))
    {
        let always_due = is_haibara(layer)
            || layer.namespace() == SCREENSHOT
            || rained_on && layer.layer() == Layer::Background;
        layer.send_frame(
            output,
            time,
            Some(HIDDEN_FRAME_INTERVAL),
            |surface, states| {
                let shown_on = match always_due {
                    true => Some(output.clone()),
                    false => surface_primary_scanout_output(surface, states),
                };
                pacing.let_next_through(drawn, shown_on, states)
            },
        );
    }
}
