use std::cell::{Cell, RefCell};
use std::time::Duration;

use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::surface::render_elements_from_surface_tree;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::desktop::{LayerSurface, Space, WindowSurfaceType, layer_map_for_output};
use smithay::output::Output;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::reexports::wayland_server::backend::GlobalId;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, Rectangle, Size, Transform};

use config::{ColorRange, Displays, joined, offers, publish_offers};

use crate::backend::signal::Carried;
use crate::capture::transformed_size;
use crate::effects::{Effects, Placement, Title};
use crate::frames::Frames;
use crate::layers::{Placed, push_desktop};
use crate::state::{Backend, Element, Row, State, hovered, push_shell_over_minimized};
use crate::wallpaper::wallpapers;
use crate::windows::frame::Window;
use crate::windows::mosaic::{concealed, front_to_back};
use crate::windows::sheet::main_window;
use crate::windows::stage::{Face, Layer};
use crate::workspaces::expansion::of_app;
use crate::workspaces::full_screen::{fills_screen, forget_display, is_full_screen, roundness};

const GLOBAL_REMOVAL_DELAY: Duration = Duration::from_secs(10);

pub fn publish(output: &Output, display_handle: &DisplayHandle) {
    let global = output.create_global::<State>(display_handle);
    output
        .user_data()
        .insert_if_missing(|| RefCell::new(None::<GlobalId>));
    output
        .user_data()
        .get::<RefCell<Option<GlobalId>>>()
        .unwrap()
        .replace(Some(global));
}

pub fn rescued(
    window: Rectangle<i32, Logical>,
    from: Rectangle<i32, Logical>,
    to: Rectangle<i32, Logical>,
) -> Point<i32, Logical> {
    let along =
        |position: i32, size: i32, from_start: i32, from_size: i32, to_start: i32, to_size: i32| {
            let from_room = from_size - size;
            let to_room = to_size - size;
            let placed = if from_room > 0
                && to_room >= 0
                && (from_start..=from_start + from_room).contains(&position)
            {
                to_start
                    + (i64::from(position - from_start) * i64::from(to_room) / i64::from(from_room))
                        as i32
            } else {
                let centre = f64::from(position + size / 2 - from_start) / f64::from(from_size);
                to_start + (centre.clamp(0.0, 1.0) * f64::from(to_size)) as i32 - size / 2
            };
            placed.clamp(to_start, to_start + to_room.max(0))
        };
    Point::from((
        along(
            window.loc.x,
            window.size.w,
            from.loc.x,
            from.size.w,
            to.loc.x,
            to.size.w,
        ),
        along(
            window.loc.y,
            window.size.h,
            from.loc.y,
            from.size.h,
            to.loc.y,
            to.size.h,
        ),
    ))
}

fn rescue(
    frame: Rectangle<i32, Logical>,
    gone: Rectangle<i32, Logical>,
    shown: &[Rectangle<i32, Logical>],
    area: Rectangle<i32, Logical>,
) -> Option<Point<i32, Logical>> {
    (frame.overlaps(gone) && !shown.iter().any(|screen| screen.overlaps(frame)))
        .then(|| rescued(frame, gone, area))
}

#[derive(Default)]
struct Twin(Cell<bool>);

pub fn tell_twins_apart(outputs: &[&Output]) {
    let printed = |output: &Output| {
        let physical = output.physical_properties();
        (physical.make, physical.model, physical.serial_number)
    };
    for output in outputs {
        let alike = outputs
            .iter()
            .filter(|other| printed(other) == printed(output))
            .count();
        output
            .user_data()
            .get_or_insert(Twin::default)
            .0
            .set(alike > 1);
    }
}

pub fn identity(output: &Output) -> String {
    let twin = output
        .user_data()
        .get::<Twin>()
        .is_some_and(|twin| twin.0.get());
    let physical = output.physical_properties();
    let named = [physical.make, physical.model]
        .into_iter()
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    match (named.is_empty(), physical.serial_number.is_empty()) {
        (true, _) => output.name(),
        (false, true) => format!("{named} @{}", output.name()),
        (false, false) if twin => {
            format!("{named} {} @{}", physical.serial_number, output.name())
        }
        (false, false) => format!("{named} {}", physical.serial_number),
    }
}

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

type Moved = (Rectangle<i32, Logical>, Point<i32, Logical>);

pub fn mirror_scale(mirror: &Output, source: &Output) -> f64 {
    let wanted = output_geometry(source).size.to_f64();
    let pixels = mirror.current_mode().map_or(wanted, |mode| {
        mirror
            .current_transform()
            .transform_size(mode.size)
            .to_f64()
            .to_logical(1.0)
    });
    ((pixels.w / wanted.w).min(pixels.h / wanted.h) * 120.0).floor() / 120.0
}

pub fn display_at<'a>(
    frames: &'a [Frames],
    mirrors: &[(Output, Output)],
    location: Point<f64, Logical>,
) -> Option<&'a Output> {
    frames.iter().map(|frames| &frames.output).find(|output| {
        !mirrors.iter().any(|(mirror, _)| mirror == *output)
            && output_geometry(output).to_f64().contains(location)
    })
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
    push_shell_over_minimized(renderer, effects, &row, output, frame);
    effects.push_tile_drag(&row, output, frame);
    let shown_desktop = row.shown_desktop();
    let Row {
        desktops,
        current,
        expansion,
        layers,
        shell_shown,
        focused,
        sight,
        scene,
        stage,
        now,
        ..
    } = row;
    let scale = output.current_scale().fractional_scale();
    let desktop = &desktops[current];
    if let Some(screen) = desktop.output_geometry(output) {
        let top = desktop.elements().next_back().filter(|_| focused);
        let sheeted_main = main_window(desktop).filter(|_| focused);
        let hovered = hovered(&row);
        let spreads = expansion.progress.value > 0.0;
        effects.push_seen_frame(expansion, desktop, screen, Point::default(), scale, frame);
        let face = (!spreads).then(|| Face {
            desktop,
            display: scene,
            origin: screen.loc,
            offset: Point::default(),
            revealed: expansion.desktop_revealed().into(),
            now,
            scale,
        });
        if let Some(face) = &face {
            stage.push(effects, face, Layer::OverWindows, frame);
        }
        for window in front_to_back(desktop).filter(|window| spreads || !concealed(window)) {
            let Some(geometry) = desktop
                .element_geometry(window)
                .filter(|frame| sight.shows_on(scene, window, *frame))
                .filter(|_| of_app(window, expansion.app.as_ref()))
            else {
                continue;
            };
            let (loc, factor) = expansion.drawn(window, geometry);
            if !Rectangle::new(loc, geometry.size.to_f64().upscale(factor))
                .overlaps(screen.to_f64())
            {
                continue;
            }
            let still = expansion.at_rest() && !expansion.preview_moving(window);
            effects.push_window(
                renderer,
                window,
                Placement {
                    geometry: Rectangle::new(loc.to_i32_round() - screen.loc, geometry.size),
                    desktop_offset: Point::default(),
                    expansion: factor,
                    ringed: Some(window) == hovered && still,
                    title: (Some(window) == hovered && still).then_some(Title::Centred),
                    roundness: roundness(is_full_screen(window), None),
                },
                scale,
                Some(window) == top || Some(window) == sheeted_main,
                frame,
            );
        }
        if let Some(face) = &face {
            stage.push(effects, face, Layer::UnderWindows, frame);
        }
    }
    push_desktop(
        renderer,
        effects,
        layers,
        expansion,
        shell_shown,
        (scale, None),
        frame,
    );
    effects.push_reveal_frame(
        Rectangle::from_size(transformed_size(output).unwrap_or_default()),
        layers.non_exclusive_zone().loc.y,
        expansion.desktop_revealed(),
        scale,
        frame,
    );
    for (surface, geometry) in wallpapers(layers, shown_desktop) {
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
        display_at(&self.frames, &self.mirrors, location)
    }

    pub fn mirror_source(&self, output: &Output) -> Option<&Output> {
        self.mirrors
            .iter()
            .find(|(mirror, _)| mirror == output)
            .map(|(_, source)| source)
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
        let identities: Vec<String> = self.outputs().map(identity).collect();
        let layout = Displays::load().layout_for(&identities);
        if let Some(index) = layout
            .main
            .as_ref()
            .or_else(|| layout.at.keys().next())
            .and_then(|main| identities.iter().position(|identity| identity == main))
        {
            self.make_main(self.frames[index].output.clone());
        }
        let by_identity = |wanted: &String| {
            self.outputs()
                .find(|output| identity(output) == *wanted)
                .cloned()
        };
        let mirrors = layout
            .mirror
            .iter()
            .filter(|(_, source)| !layout.mirror.contains_key(*source))
            .filter_map(|(mirror, source)| Some((by_identity(mirror)?, by_identity(source)?)))
            .filter(|(mirror, _)| *mirror != self.output)
            .collect();
        let ended: Vec<Output> = std::mem::replace(&mut self.mirrors, mirrors)
            .into_iter()
            .map(|(ended, _)| ended)
            .filter(|ended| self.mirror_source(ended).is_none())
            .collect();
        let placed = |output: &Output| {
            let anchor = layout.at.get(&identity(&self.output))?;
            let at = layout.at.get(&identity(output))?;
            Some(Point::from(*at) - Point::from(*anchor))
        };
        let others = self
            .outputs()
            .filter(|output| **output != self.output && self.mirror_source(output).is_none());
        let mut x = self
            .outputs()
            .filter(|output| self.mirror_source(output).is_none())
            .filter_map(|output| Some(placed(output)?.x + output_geometry(output).size.w))
            .max()
            .unwrap_or(0);
        let (arranged, wanted): (Vec<&Output>, Vec<_>) = std::iter::once(&self.output)
            .chain(others)
            .map(|output| {
                let size = output_geometry(output).size;
                let location: Point<i32, Logical> = placed(output).unwrap_or_else(|| {
                    let location = Point::from((x, 0));
                    x += size.w;
                    location
                });
                (output, (location.into(), size.into()))
            })
            .unzip();
        let mut moved = Vec::new();
        for (output, location) in arranged.into_iter().zip(joined(&wanted)) {
            let location: Point<i32, Logical> = location.into();
            if output.current_location() != location {
                if !ended.contains(output) {
                    moved.push((
                        output_geometry(output),
                        location - output.current_location(),
                    ));
                }
                output.change_current_state(None, None, None, Some(location));
            }
        }
        for (mirror, source) in self.mirrors.clone() {
            let location = source.current_location();
            if mirror.current_location() != location {
                moved.push((
                    output_geometry(&mirror),
                    location - mirror.current_location(),
                ));
            }
            mirror.change_current_state(None, None, None, Some(location));
        }
        self.follow_displays(&moved);
        for desktop in &mut self.desktops {
            if desktop.outputs().next().is_some() {
                map_outputs(desktop, &self.frames);
            }
        }
        self.wallpaper_changed = true;
        self.publish_places();
        for output in ended {
            self.rescale(&output, self.chosen_scale(&output));
        }
        for (mirror, source) in self.mirrors.clone() {
            let scale = mirror_scale(&mirror, &source);
            if mirror.current_scale().fractional_scale() != scale {
                self.rescale(&mirror, scale);
            }
        }
        self.settle_views();
    }

    pub fn follow_full_screen(&mut self, index: usize, output: &Output) {
        let current = self.current_on(output);
        let Backend::Drm(drm) = &mut self.backend else {
            return;
        };
        let desktop = &self.desktops[current];
        let window = desktop.elements().find(|window| {
            fills_screen(window)
                && desktop.element_geometry(window).is_some_and(|frame| {
                    output_geometry(output).contains(frame.loc + frame.size.downscale(2))
                })
        });
        if let Some(variable) = drm.follow_full_screen(output, window.is_some()) {
            self.frames[index].retune(variable);
        }
        if self.expansion.open {
            return;
        }
        let carried = window.map_or(Carried::DESKTOP, |window| self.game.carried(window));
        if drm.carry(output, carried) {
            self.needs_redraw = true;
            self.choose_color_profiles();
            self.publish_places();
        }
    }

    pub fn publish_places(&self) {
        let mut offered = offers();
        let mut changed = false;
        for output in self.outputs() {
            if let Some(offer) = offered.get_mut(&output.name()) {
                let rotation = match output.current_transform() {
                    Transform::_90 => 90,
                    Transform::_180 => 180,
                    Transform::_270 => 270,
                    _ => 0,
                };
                let place = (
                    output.current_location().into(),
                    rotation,
                    *output == self.output,
                );
                changed |= (offer.at, offer.rotation, offer.main) != place;
                (offer.at, offer.rotation, offer.main) = place;
                let refresh = output.current_mode().map_or(0, |mode| mode.refresh as u32);
                let (bits, range) = match &self.backend {
                    Backend::Drm(drm) => drm.sent(output),
                    Backend::Winit(_) => (None, ColorRange::Automatic),
                };
                let signal = (refresh, bits, range);
                changed |= (offer.refresh, offer.bits, offer.range) != signal;
                (offer.refresh, offer.bits, offer.range) = signal;
            }
        }
        if changed && let Err(error) = publish_offers(&offered) {
            tracing::warn!(%error, "display places not published");
        }
    }

    pub fn add_output(&mut self, output: Output, variable: bool) {
        tracing::info!(output = output.name(), "display plugged in");
        let mut frames = Frames::new(&output, variable);
        frames.view.current = self.current_on(&self.output);
        self.frames.push(frames);
        self.rotate(&output);
        let scale = self.chosen_scale(&output);
        self.rescale(&output, scale);
    }

    pub fn remove_output(&mut self, output: &Output) {
        let Some(index) = self.frames_index(output) else {
            return;
        };
        if self.frames.len() == 1 {
            return tracing::warn!(output = output.name(), "the last display is gone");
        }
        tracing::info!(output = output.name(), "display unplugged");
        let gone = output_geometry(output);
        self.frames.remove(index);
        self.shots.retain(|shot| shot.output != *output);
        self.stop_captures_of(output);
        self.withdraw(output);
        if *output == self.output {
            self.output = self.frames[0].output.clone();
        }
        let mut layers = layer_map_for_output(output);
        let surfaces: Vec<LayerSurface> = layers.layers().cloned().collect();
        for layer in &surfaces {
            layers.unmap_layer(layer);
        }
        drop(layers);
        for layer in surfaces {
            self.rehome_layer(layer);
        }
        for desktop in &mut self.desktops {
            desktop.unmap_output(output);
        }
        forget_display(&self.desktops, output);
        self.arrange_outputs();
        self.rescue_windows(gone);
        self.needs_redraw = true;
    }

    fn make_main(&mut self, output: Output) {
        if output == self.output {
            return;
        }
        tracing::info!(output = output.name(), "main display");
        let former = std::mem::replace(&mut self.output, output);
        let mut layers = layer_map_for_output(&former);
        let placed: Vec<LayerSurface> = layers
            .layers()
            .filter(|layer| layer.user_data().get::<Placed>().is_some())
            .cloned()
            .collect();
        for layer in &placed {
            layers.unmap_layer(layer);
        }
        drop(layers);
        for layer in placed {
            self.rehome_layer(layer);
        }
        self.fit_to_work_area();
        self.needs_redraw = true;
    }

    fn rehome_layer(&mut self, layer: LayerSurface) {
        if layer.user_data().get::<Placed>().is_none() {
            return layer.layer_surface().send_close();
        }
        let mapped = layer_map_for_output(&self.output).map_layer(&layer);
        match mapped {
            Ok(()) => self.arrive(&layer),
            Err(error) => tracing::warn!(%error, "layer map failed"),
        }
    }

    fn withdraw(&self, output: &Output) {
        let Some(global) = output
            .user_data()
            .get::<RefCell<Option<GlobalId>>>()
            .and_then(RefCell::take)
        else {
            return;
        };
        self.display_handle.disable_global::<State>(global.clone());
        let timer = Timer::from_duration(GLOBAL_REMOVAL_DELAY);
        if let Err(error) = self.loop_handle.insert_source(timer, move |_, _, state| {
            state.display_handle.remove_global::<State>(global.clone());
            TimeoutAction::Drop
        }) {
            tracing::warn!(%error, "the display's global stays");
        }
    }

    fn follow_displays(&mut self, moved: &[Moved]) {
        for desktop in &mut self.desktops {
            let following: Vec<_> = desktop
                .elements()
                .filter_map(|window| {
                    let frame = desktop.element_geometry(window)?;
                    let centre = frame.loc + frame.size.downscale(2).to_point();
                    let (_, shift) = moved.iter().find(|(screen, _)| screen.contains(centre))?;
                    Some((window.clone(), frame.loc + *shift))
                })
                .collect();
            for (window, location) in following {
                desktop.relocate_element(&window, location);
            }
        }
    }

    fn rescue_windows(&mut self, gone: Rectangle<i32, Logical>) {
        let Some(area) = self.work_area() else {
            return;
        };
        let shown: Vec<_> = self.outputs().map(output_geometry).collect();
        for desktop in &mut self.desktops {
            let lost: Vec<_> = desktop
                .elements()
                .filter_map(|window| {
                    let geometry = desktop.element_geometry(window)?;
                    Some((window.clone(), rescue(geometry, gone, &shown, area)?))
                })
                .collect();
            for (window, location) in lost {
                desktop.relocate_element(&window, location);
            }
        }
        let stored = |window: &Window, location: Point<i32, Logical>| {
            let frame = Rectangle::new(location, window.geometry().size);
            rescue(frame, gone, &shown, area)
        };
        for minimized in &mut self.minimized {
            minimized.rescue(stored);
        }
        for hidden in &mut self.hidden {
            hidden.rescue(stored);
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

#[cfg(test)]
mod tests {
    use smithay::output::{PhysicalProperties, Subpixel};

    use super::*;

    fn rectangle(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn a_window_on_a_lost_display_keeps_its_relative_place_on_the_main_one() {
        let lost = rectangle(1920, 0, 2560, 1440);
        let work_area = rectangle(0, 30, 1920, 1050);
        let centred = rectangle(1920 + 1080, 570, 400, 300);
        assert_eq!(rescued(centred, lost, work_area), Point::from((760, 405)));
        let top_left = rectangle(1920, 0, 400, 300);
        assert_eq!(rescued(top_left, lost, work_area), Point::from((0, 30)));
    }

    #[test]
    fn two_displays_with_the_same_serial_are_told_apart_by_their_connector_while_both_are_lit() {
        let display = |connector: &str, serial: &str| {
            let physical = PhysicalProperties {
                size: (590, 330).into(),
                subpixel: Subpixel::Unknown,
                make: "HIK".to_owned(),
                model: "27 Monitor".to_owned(),
                serial_number: serial.to_owned(),
            };
            Output::new(connector.to_owned(), physical)
        };
        let (left, right, other) = (
            display("DP-1", "1"),
            display("HDMI-A-1", "1"),
            display("DP-2", "2"),
        );
        tell_twins_apart(&[&left, &right, &other]);
        assert_eq!(identity(&left), "HIK 27 Monitor 1 @DP-1");
        assert_eq!(identity(&right), "HIK 27 Monitor 1 @HDMI-A-1");
        assert_eq!(identity(&other), "HIK 27 Monitor 2");
        tell_twins_apart(&[&left, &other]);
        assert_eq!(identity(&left), "HIK 27 Monitor 1");
    }

    #[test]
    fn a_frame_is_rescued_only_when_it_was_on_the_lost_display_and_no_display_left_shows_it() {
        let lost = rectangle(1920, 0, 2560, 1440);
        let shown = [rectangle(0, 0, 1920, 1080)];
        let work_area = rectangle(0, 30, 1920, 1050);
        let stranded = rectangle(1920 + 1080, 570, 400, 300);
        assert_eq!(
            rescue(stranded, lost, &shown, work_area),
            Some(Point::from((760, 405)))
        );
        let straddling = rectangle(1800, 100, 400, 300);
        assert_eq!(rescue(straddling, lost, &shown, work_area), None);
        let elsewhere = rectangle(100, 100, 400, 300);
        assert_eq!(rescue(elsewhere, lost, &shown, work_area), None);
    }

    #[test]
    fn a_window_larger_than_the_main_display_lands_with_its_top_left_corner_inside() {
        let lost = rectangle(1920, 0, 2560, 1440);
        let work_area = rectangle(0, 30, 1920, 1050);
        let wide = rectangle(2000, 20, 2400, 1400);
        assert_eq!(rescued(wide, lost, work_area), Point::from((0, 30)));
    }
}
