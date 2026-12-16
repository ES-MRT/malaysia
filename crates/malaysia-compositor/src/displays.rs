use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::surface::render_elements_from_surface_tree;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::desktop::{Space, WindowSurfaceType, layer_map_for_output};
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, Rectangle, Size};

use crate::effects::{Effects, Placement};
use crate::frames::Frames;
use crate::layers::{push_desktop, push_shell};
use crate::state::{Element, Row, State};
use crate::wallpaper::wallpapers;
use crate::windows::frame::Window;
use crate::windows::sheet::main_window;
use crate::workspaces::full_screen::{is_full_screen, roundness};

pub fn output_geometry(output: &Output) -> Rectangle<i32, Logical> {
    let scale = output.current_scale().fractional_scale();
    let size = output
        .current_mode()
        .map_or_else(Size::default, |mode| {
            output.current_transform().transform_size(mode.size)
        })
        .to_f64()
        .to_logical(scale)
        .to_i32_round();
    Rectangle::new(output.current_location(), size)
}

pub fn map_outputs(desktop: &mut Space<Window>, frames: &[Frames]) {
    for frames in frames {
        desktop.map_output(&frames.output, frames.output.current_location());
    }
}

pub fn unmap_outputs(desktop: &mut Space<Window>, frames: &[Frames]) {
    for frames in frames {
        desktop.unmap_output(&frames.output);
    }
}

pub fn secondary_elements(
    renderer: &mut GlesRenderer,
    effects: &Effects,
    row: Row,
    output: &Output,
    frame: &mut Vec<Element>,
) {
    let Row {
        desktops,
        current,
        expansion,
        layers,
        shell_shown,
        focused,
        ..
    } = row;
    let scale = output.current_scale().fractional_scale();
    push_shell(
        renderer,
        effects,
        layers,
        expansion,
        shell_shown,
        scale,
        frame,
    );
    let desktop = &desktops[current];
    if let Some(screen) = desktop
        .output_geometry(output)
        .filter(|_| expansion.progress.value <= 0.0)
    {
        let top = desktop.elements().next_back().filter(|_| focused);
        let sheeted_main = main_window(desktop).filter(|_| focused);
        for window in desktop.elements().rev() {
            let Some(geometry) = desktop
                .element_geometry(window)
                .filter(|geometry| geometry.overlaps(screen))
            else {
                continue;
            };
            effects.push_window(
                renderer,
                window,
                Placement {
                    geometry: Rectangle::new(geometry.loc - screen.loc, geometry.size),
                    desktop_offset: Point::default(),
                    expansion: 1.0,
                    ringed: false,
                    title: None,
                    roundness: roundness(is_full_screen(window), None),
                },
                scale,
                Some(window) == top || Some(window) == sheeted_main,
                frame,
            );
        }
    }
    push_desktop(renderer, layers, expansion, shell_shown, scale, frame);
    for (surface, geometry) in wallpapers(layers) {
        frame.extend(render_elements_from_surface_tree::<_, Element>(
            renderer,
            surface,
            geometry.loc.to_physical_precise_round(scale),
            scale,
            1.0,
            Kind::Unspecified,
        ));
    }
}

impl State {
    pub fn outputs(&self) -> impl Iterator<Item = &Output> {
        self.frames.iter().map(|frames| &frames.output)
    }

    pub fn output_at(&self, location: Point<f64, Logical>) -> Option<&Output> {
        self.outputs()
            .find(|output| output_geometry(output).to_f64().contains(location))
    }

    pub fn layer_output(&self, surface: &WlSurface) -> Option<Output> {
        self.outputs()
            .find(|output| {
                layer_map_for_output(output)
                    .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                    .is_some()
            })
            .cloned()
    }

    pub fn arrange_outputs(&mut self) {
        let mut x = 0;
        for output in self.outputs() {
            let location = Point::from((x, 0));
            if output.current_location() != location {
                output.change_current_state(None, None, None, Some(location));
            }
            x += output_geometry(output).size.w;
        }
        for desktop in &mut self.desktops {
            if desktop.outputs().next().is_some() {
                map_outputs(desktop, &self.frames);
            }
        }
    }

    pub fn pointer_target(
        &self,
        from: Point<f64, Logical>,
        to: Point<f64, Logical>,
    ) -> Point<f64, Logical> {
        if self.output_at(to).is_some() {
            return to;
        }
        let geometry = output_geometry(self.output_at(from).unwrap_or(&self.output));
        to.constrain(Rectangle::new(geometry.loc, geometry.size - Size::from((1, 1))).to_f64())
    }
}
