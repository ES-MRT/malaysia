use std::collections::HashMap;
use std::iter;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use config::{Dock, MAX_DESKTOPS};
use ctappearance::ColorScheme;
use ctappearance::traffic::ButtonLayout;
use ctdesign::Rgba;
use smithay::backend::input::InputTime;
use smithay::backend::renderer::element::memory::MemoryRenderBufferRenderElement;
use smithay::backend::renderer::element::solid::SolidColorRenderElement;
use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use smithay::backend::renderer::element::texture::TextureRenderElement;
use smithay::backend::renderer::element::utils::{CropRenderElement, RescaleRenderElement};
use smithay::backend::renderer::element::{Kind, RenderElementStates};
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::desktop::utils::{send_frames_surface_tree, surface_primary_scanout_output};
use smithay::desktop::{LayerMap, LayerSurface, PopupManager, Space, layer_map_for_output};
use smithay::input::keyboard::Keycode;
use smithay::input::pointer::CursorImageStatus;
use smithay::input::{Seat, SeatState};
use smithay::output::Output;
use smithay::reexports::calloop::{LoopHandle, LoopSignal};
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::reexports::wayland_server::backend::ClientData;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::render_elements;
use smithay::utils::{IsAlive, Logical, Physical, Point, Rectangle, Serial, Size};
use smithay::wayland::compositor::{CompositorClientState, CompositorState, SurfaceData};
use smithay::wayland::dmabuf::{DmabufFeedback, DmabufState};
use smithay::wayland::foreign_toplevel_list::{ForeignToplevelHandle, ForeignToplevelListState};
use smithay::wayland::image_capture_source::{
    OutputCaptureSourceState, ToplevelCaptureSourceState,
};
use smithay::wayland::image_copy_capture::{DmabufConstraints, ImageCopyCaptureState};
use smithay::wayland::selection::data_device::DataDeviceState;
use smithay::wayland::selection::primary_selection::PrimarySelectionState;
use smithay::wayland::shell::kde::decoration::KdeDecorationState;
use smithay::wayland::shell::wlr_layer::{Layer, WlrLayerShellState};
use smithay::wayland::shell::xdg::XdgShellState;
use smithay::wayland::shm::ShmState;
use smithay::wayland::xdg_activation::XdgActivationState;
use smithay::wayland::xdg_foreign::XdgForeignState;

use crate::assisted_keys::AssistedKeys;
use crate::backend::drm::Drm;
use crate::backend::winit::Winit;
use crate::capture::{Capture, Readback, transformed_size};
use crate::clamshell::Lid;
use crate::cursor::Cursors;
use crate::display_filter::{DisplayFilter, Filtered};
use crate::displays::{output_geometry, secondary_elements};
use crate::effects::{
    Backdrop, Badge, Card, Clipped, Effects, Genie, Glass, Ground, LayoutButton, Light, Lines,
    Magnified, Name, Pile, Placement, Played, Ring, Shadow, Title, Water, round_edges, wet,
};
use crate::frames::{Frames, mapped_windows, monotonic_now, scanout};
use crate::layers::{
    BarReveal, LOCK_EDITOR, ShellShown, layout_menu, push_desktop, push_shell, shell_layer,
    wallpaper_shaded,
};
use crate::mouse_keys::MouseKeys;
use crate::pacing::Pacing;
use crate::pick::Pick;
use crate::protocols::focus::GlobalMenu;
use crate::protocols::toplevels::Follower;
use crate::screenshot::{Destination, Selection, Shot};
use crate::shake::Shake;
use crate::spaces_bus::Spaces;
use crate::spring::Spring;
use crate::theme_fade::{Picture, ThemeFade, picture_element};
use crate::wallpaper::tint::{Reading, Sample};
use crate::wallpaper::{HIDDEN_FRAME_INTERVAL, lock_desktop, send_wallpaper_frames, wallpapers};
use crate::windows::closing::Closing;
use crate::windows::frame::Window;
use crate::windows::hide::Hidden;
use crate::windows::minimize::Minimized;
use crate::windows::mosaic::{Mosaic, concealed, front_to_back};
use crate::windows::sheet::{asks_the_person, main_window};
use crate::windows::stage::{Face, Layer as StageLayer, Stage};
use crate::windows::tile_drag::TileDrag;
use crate::workspaces::desktops::{Sight, Slide, desktop_start, gap, gap_start, stride};
use crate::workspaces::expansion::strip::{Hit, close_centre, split_shares};
use crate::workspaces::expansion::{Expansion, Lifted, of_app};
use crate::workspaces::full_screen::{
    Growth, Pace, cover, desktop_number, desktop_of, divider, full_screen_window, in_view,
    is_full_screen, roundness, split_windows,
};
use crate::workspaces::swipe::Swipe;
use crate::zoom::Zoom;

render_elements! {
    pub Element<=GlesRenderer>;
    Surface=WaylandSurfaceRenderElement<GlesRenderer>,
    Clipped=Clipped,
    Thumbnail=CropRenderElement<Clipped>,
    Lines=Lines,
    Light=CropRenderElement<Light>,
    Shadow=Shadow,
    Solid=SolidColorRenderElement,
    Cursor=MemoryRenderBufferRenderElement<GlesRenderer>,
    Badge=Badge,
    Veil=CropRenderElement<Badge>,
    Backdrop=Backdrop,
    Glass=Glass,
    Text=CropRenderElement<TextureRenderElement<GlesTexture>>,
    BarTitle=CropRenderElement<RescaleRenderElement<TextureRenderElement<GlesTexture>>>,
    Rescaled=RescaleRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>,
    Closing=RescaleRenderElement<TextureRenderElement<GlesTexture>>,
    Faded=TextureRenderElement<GlesTexture>,
    Genie=Genie,
    Card=Card,
    Pile=Pile,
    Water=Water,
    Loupe=Magnified,
    Filtered=Filtered,
    Played=Played,
    Ring=Ring,
    Ground=Ground,
}

impl Row<'_> {
    pub fn shown_desktop(&self) -> Option<u32> {
        desktop_of(self.desktops, self.current)
    }
}

pub struct Row<'a> {
    pub desktops: &'a [Space<Window>],
    pub current: usize,
    pub slide: Option<&'a Slide>,
    pub backdrop_pictures: &'a [(u32, Picture)],
    pub growth: &'a [Growth],
    pub expansion: &'a Expansion,
    pub tiling: &'a ::config::Tiling,
    pub tile_drag: &'a TileDrag,
    pub stage: &'a Stage,
    pub pointer: Point<f64, Logical>,
    pub layers: &'a LayerMap,
    pub shell_shown: ShellShown,
    pub focused: bool,
    pub active: Option<usize>,
    pub closing: &'a [Closing],
    pub minimized: &'a [Minimized],
    pub now: Duration,
    pub windows_shown: f32,
    pub pick: Option<&'a mut Pick>,
    pub lock: Option<(&'a WlSurface, f32)>,
    pub cover: Option<f32>,
    pub covered: bool,
    pub primary: bool,
    pub sight: Sight<'a>,
    pub scene: &'a Output,
    pub greetings_held: bool,
    pub edits_lock: bool,
    pub shade: f32,
}

fn laid_here(
    desktop: &Space<Window>,
    here: impl Fn(&Window, Rectangle<i32, Logical>) -> bool,
) -> bool {
    desktop.elements().any(|window| {
        desktop
            .element_geometry(window)
            .is_some_and(|frame| here(window, frame))
    })
}

pub fn hovered<'a>(row: &Row<'a>) -> Option<&'a Window> {
    let expansion = row.expansion;
    (expansion.open
        && expansion.progress.value >= 1.0
        && row.slide.is_none()
        && expansion.dragged.is_none()
        && !expansion.flying()
        && layout_menu(row.layers, expansion).is_none())
    .then(|| expansion.window_at(row.desktops, row.pointer))
    .flatten()
    .map(|(window, ..)| window)
}

pub fn push_shell_over_minimized(
    renderer: &mut GlesRenderer,
    effects: &Effects,
    row: &Row,
    output: &Output,
    frame: &mut Vec<Element>,
) {
    let scale = output.current_scale().fractional_scale();
    let screen = row.desktops[row.current].output_geometry(output);
    let pictures = |moving: bool| {
        row.minimized
            .iter()
            .filter(move |minimized| minimized.moving(row.now) == moving)
            .filter_map(move |minimized| {
                minimized.element(
                    &effects.genie,
                    row.layers,
                    row.shell_shown,
                    screen?,
                    scale,
                    row.now,
                )
            })
    };
    frame.extend(pictures(true));
    let axis = row.expansion.strip.axis;
    let length = transformed_size(output).map_or(0, |size| axis.length(size));
    let under_dock = push_shell(
        renderer,
        effects,
        row.layers,
        row.expansion,
        row.shell_shown,
        (scale, stride(length, scale)),
        frame,
    );
    if let Some(at) = under_dock {
        frame.splice(at..at, pictures(false));
    }
    effects.push_screen_frame(row, output, None, frame);
}

pub fn elements(
    renderer: &mut GlesRenderer,
    effects: &Effects,
    mut row: Row,
    output: &Output,
    frame: &mut Vec<Element>,
) {
    let scale = output.current_scale().fractional_scale();
    let on_lock = || lock_desktop(row.layers).or(row.shown_desktop());
    if let Some((surface, opacity)) = row.lock {
        effects.push_lock(renderer, surface, opacity, scale, frame);
    }
    if let Some(cover) = row.cover {
        let whole = Point::default();
        push_wallpapers(renderer, row.layers, on_lock(), whole, cover, scale, frame);
    }
    if row.covered {
        return;
    }
    let overlay = |namespace| shell_layer(row.layers, Layer::Overlay, namespace);
    let greetings = overlay("greetings").filter(|_| !row.edits_lock);
    if row.edits_lock || greetings.is_some() || row.greetings_held {
        let desktop = &row.desktops[row.current];
        let questions = desktop
            .elements()
            .rev()
            .filter(|window| greetings.is_some() && asks_the_person(window));
        for window in questions {
            let Some(geometry) = desktop.element_geometry(window) else {
                continue;
            };
            effects.push_window(
                renderer,
                window,
                Placement {
                    geometry,
                    desktop_offset: (0, 0).into(),
                    expansion: 1.0,
                    ringed: false,
                    title: None,
                    roundness: roundness(false, None),
                },
                scale,
                true,
                frame,
            );
        }
        let (shown, wallpaper) = match row.edits_lock {
            true => ([None, overlay(LOCK_EDITOR)], on_lock()),
            false => (
                [shell_layer(row.layers, Layer::Top, "menubar"), greetings],
                row.shown_desktop(),
            ),
        };
        for surface in shown.into_iter().flatten() {
            let location = row
                .layers
                .layer_geometry(surface)
                .unwrap_or_default()
                .loc
                .to_physical_precise_round(scale);
            effects.push_layer_popups(renderer, surface, location, 1.0, scale, frame);
            effects.push_layer(renderer, surface, location, 1.0, scale, frame);
        }
        let whole = Point::default();
        push_wallpapers(renderer, row.layers, wallpaper, whole, 1.0, scale, frame);
        return;
    }
    if !row.primary && !row.sight.separate {
        return secondary_elements(renderer, effects, row, output, frame);
    }
    push_shell_over_minimized(renderer, effects, &row, output, frame);
    effects.push_tile_drag(&row, output, frame);
    let pick = row.pick.take();
    let Row {
        desktops,
        current,
        slide,
        backdrop_pictures,
        growth,
        expansion,
        pointer,
        layers,
        shell_shown,
        focused,
        active,
        closing,
        now,
        windows_shown,
        shade,
        primary,
        sight,
        scene,
        stage,
        ..
    } = row;
    effects.windows_shown.set(windows_shown);
    let in_view = |index: &usize| in_view(&desktops[*index], scene, sight.main, sight.separate);
    let rank = |index: usize| (0..index).filter(in_view).count();
    let here =
        |window: &Window, frame: Rectangle<i32, Logical>| sight.shows_on(scene, window, frame);
    let spreads = expansion.progress.value > 0.0 || expansion.desktop_revealed() > 0.0;
    let position = slide.map_or(rank(current) as f64, |slide| slide.position.value);
    let carried = slide.and_then(|slide| slide.carried.as_ref());
    let vacated = slide.and_then(|slide| slide.vacated);
    frame.extend(
        closing
            .iter()
            .filter(|_| primary)
            .flat_map(|closing| closing.elements(scale, now)),
    );
    let size = transformed_size(output).unwrap_or_default();
    let axis = expansion.strip.axis;
    let length = axis.length(size);
    let stride = stride(length, scale);
    let start_of = |index: usize| {
        let rank = rank(index);
        let slot = rank + usize::from(vacated.is_some_and(|vacated| rank >= vacated));
        desktop_start(slot, position, stride)
    };
    let entering = |desktop: &Space<Window>| {
        growth.iter().any(|growth| {
            growth.pace == Pace::FullScreen && desktop.elements().any(|w| *w == growth.window)
        })
    };
    let shows_wallpaper = |index: &usize| full_screen_window(&desktops[*index]).is_none();
    let still_wallpaper = (vacated.is_some()
        || (0..desktops.len())
            .filter(in_view)
            .any(|index| entering(&desktops[index])))
    .then(|| (0..=current).rev().filter(in_view).find(shows_wallpaper))
    .flatten();
    let top = desktops[current].elements().next_back().filter(|_| focused);
    let sheeted_main = main_window(&desktops[current]).filter(|_| focused);
    let output_geometry = desktops[current].output_geometry(output);
    let origin = output_geometry.map_or_else(Point::default, |screen| screen.loc);
    let lifted = output_geometry
        .filter(|_| primary)
        .and_then(|geometry| expansion.lifted(desktops, geometry.size.to_f64(), pointer));
    if let Some(Lifted {
        window,
        entry,
        frame: geometry,
        drawn: (top_left, factor),
    }) = lifted
    {
        let main = Some(window) == top || Some(window) == sheeted_main;
        effects.push_window(
            renderer,
            window,
            Placement {
                geometry: Rectangle::new(top_left.to_i32_round(), geometry.size),
                desktop_offset: axis.point(
                    entry.map_or(0, |entry| desktop_start(rank(entry), position, stride)),
                    0,
                ),
                expansion: factor,
                ringed: false,
                title: None,
                roundness: roundness(is_full_screen(window), None),
            },
            scale,
            main,
            frame,
        );
    }
    if let (Some(shift), Some(geometry), None) = (
        expansion.strip_shift().filter(|_| primary),
        output_geometry,
        &expansion.app,
    ) {
        let bar = push_strip(
            renderer,
            effects,
            &row,
            shift,
            geometry.size.to_f64(),
            scale,
            frame,
        );
        if !effects.push_screen_frame(&row, output, Some(bar), frame) {
            effects.push_strip_bar(bar, axis, expansion.open, scale, frame);
        }
    }
    let lifted = lifted.map(|lifted| lifted.window);
    let hovered = hovered(&row);
    let previewed = expansion.previewed.as_ref();
    let mut no_windows_shown = false;
    for (entry, window, mut geometry) in sight.crossing(scene).filter(|_| !spreads) {
        geometry.loc -= origin;
        effects.push_window(
            renderer,
            window,
            Placement {
                geometry,
                desktop_offset: (0, 0).into(),
                expansion: 1.0,
                ringed: false,
                title: None,
                roundness: roundness(false, None),
            },
            scale,
            active.map_or(focused, |active| active == entry)
                && main_window(&desktops[entry]) == Some(window),
            frame,
        );
    }
    let others = desktops
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != current);
    for (index, desktop) in iter::once((current, &desktops[current])).chain(others) {
        if desktop.outputs().next().is_none() || !in_view(&index) {
            continue;
        }
        let spread = primary || index == expansion.desktop;
        let start = start_of(index);
        let offset = axis.point(start, 0);
        let in_sight = start.abs() < length;
        if !no_windows_shown
            && expansion.app.is_none()
            && expansion.open
            && in_sight
            && primary
            && !laid_here(desktop, here)
            && let Some(geometry) = desktop.output_geometry(output)
        {
            let mut area = round_edges(expansion.area(geometry).to_physical(scale));
            area.loc += offset;
            let opacity = expansion.progress.value.clamp(0.0, 1.0) as f32;
            effects.push_no_windows(renderer, area, opacity, scale, frame);
            no_windows_shown = true;
        }
        if let Some(screen) = desktop
            .output_geometry(output)
            .filter(|_| index == expansion.desktop && in_sight)
        {
            effects.push_seen_frame(expansion, desktop, screen, offset, scale, frame);
        }
        let face = (in_sight && expansion.progress.value <= 0.0).then(|| Face {
            desktop,
            display: scene,
            origin,
            offset,
            revealed: expansion.desktop_revealed().into(),
            now,
            scale,
        });
        if let Some(face) = &face {
            stage.push(effects, face, StageLayer::OverWindows, frame);
        }
        let in_front = previewed.filter(|_| index == expansion.desktop);
        let windows = in_front
            .into_iter()
            .chain(front_to_back(desktop).filter(|window| Some(*window) != in_front))
            .filter(|window| expansion.progress.value > 0.0 || !concealed(window));
        for window in windows {
            if Some(window) == lifted || !of_app(window, expansion.app.as_ref()) {
                continue;
            }
            let grown = growth.iter().find(|growth| growth.window == *window);
            let full_screen_growth = grown.filter(|growth| growth.pace == Pace::FullScreen);
            let Some(geometry) = desktop.element_geometry(window) else {
                continue;
            };
            let crosses =
                !spreads && index == current && sight.crosses_onto(scene, index, window, geometry);
            if !crosses && !here(window, geometry) {
                continue;
            }
            let still = crosses || Some(window) == carried || full_screen_growth.is_some();
            if !still && !in_sight {
                continue;
            }
            let desktop_offset = if still { Point::default() } else { offset };
            let main = index == current && (Some(window) == top || Some(window) == sheeted_main);
            let (mut geometry, factor) = match grown {
                Some(growth) => cover(growth.drawn(geometry.to_f64()), geometry.size),
                None if spread => {
                    let (loc, factor) = expansion.drawn(window, geometry);
                    (Rectangle::new(loc.to_i32_round(), geometry.size), factor)
                }
                None => (geometry, 1.0),
            };
            geometry.loc -= origin;
            let moving = expansion.preview_moving(window);
            let still = expansion.at_rest() && !moving;
            effects.push_window(
                renderer,
                window,
                Placement {
                    geometry,
                    desktop_offset,
                    expansion: factor,
                    ringed: Some(window) == hovered && !moving,
                    title: if expansion.app.is_some() {
                        (still && !expansion.attached(window)).then_some(Title::Below)
                    } else {
                        (Some(window) == hovered && still).then_some(Title::Centred)
                    },
                    roundness: roundness(
                        is_full_screen(window),
                        full_screen_growth.map(|growth| growth.progress.value),
                    ),
                },
                scale,
                main,
                frame,
            );
        }
        if let Some(face) = &face {
            stage.push(effects, face, StageLayer::UnderWindows, frame);
        }
        if expansion.progress.value <= 0.0 && in_sight && full_screen_window(desktop).is_some() {
            if let Some((left, tiles_apart)) = desktop
                .output_geometry(output)
                .and_then(|geometry| divider(desktop, geometry))
            {
                let mut tiles_apart = tiles_apart.to_f64().to_physical(scale);
                tiles_apart.loc += offset.to_f64();
                let active = main_window(desktop) == Some(left);
                effects.push_split_handle(tiles_apart, active, scale, frame);
            }
            if !entering(desktop) {
                let area = Rectangle::new(offset, size);
                effects.push_backdrop(index, area, true, frame);
            }
        }
    }
    push_desktop(
        renderer,
        effects,
        layers,
        expansion,
        shell_shown,
        (scale, still_wallpaper.is_none().then_some(stride)),
        frame,
    );
    for (index, desktop) in desktops
        .iter()
        .enumerate()
        .filter(|(index, _)| in_view(index))
    {
        let start = match still_wallpaper {
            Some(still) if still == index => 0,
            Some(_) => continue,
            None => start_of(index),
        };
        let offset = axis.point(start, 0);
        let behind = shows_wallpaper(&index) || expansion.progress.value > 0.0;
        if start.abs() >= length || desktop.outputs().next().is_none() || !behind {
            continue;
        }
        let shade = match index == current && primary {
            true => shade,
            false => f32::from(u8::from(wallpaper_shaded(
                expansion, desktop, output, layers,
            ))),
        };
        let area = Rectangle::new(offset, size);
        if index == current {
            let bar = layers.non_exclusive_zone().loc.y;
            effects.push_reveal_frame(area, bar, expansion.desktop_revealed(), scale, frame);
        }
        effects.push_shade(index, area, shade, frame);
        let number = desktop_of(desktops, index);
        match backdrop_pictures
            .iter()
            .find(|(kept, (shown, ..))| Some(*kept) == number && shown == output && slide.is_some())
        {
            Some((_, picture)) => frame.push(picture_element(picture, offset, 1.0)),
            None => push_wallpapers(renderer, layers, number, offset, 1.0, scale, frame),
        }
    }
    if let Some(vacated) = vacated
        && expansion.progress.value <= 0.0
    {
        let area = Rectangle::new(
            axis.point(desktop_start(vacated, position, stride), 0),
            size,
        );
        effects.push_backdrop(desktops.len(), area, true, frame);
    }
    if let Some(start) = gap_start(position, length, scale) {
        let gap = axis.size(gap(scale), axis.breadth(size));
        effects.push_gap(Rectangle::new(axis.point(start, 0), gap), frame);
    }
    if let Some(pick) = pick {
        pick.push_loupe(renderer, effects, pointer, output, frame);
    }
}

pub fn push_wallpapers(
    renderer: &mut GlesRenderer,
    layers: &LayerMap,
    desktop: Option<u32>,
    offset: Point<i32, Physical>,
    alpha: f32,
    scale: f64,
    frame: &mut Vec<Element>,
) {
    for (surface, geometry) in wallpapers(layers, desktop) {
        frame.extend(render_elements_from_surface_tree::<_, Element>(
            renderer,
            surface,
            geometry.loc.to_physical_precise_round(scale) + offset,
            scale,
            alpha,
            Kind::Unspecified,
        ));
    }
}

fn split_name<'a>(left: &'a Window, right: &'a Window) -> Name<'a> {
    Name::Split(
        left.toplevel().unwrap().wl_surface(),
        right.toplevel().unwrap().wl_surface(),
    )
}

fn push_strip(
    renderer: &mut GlesRenderer,
    effects: &Effects,
    row: &Row,
    shift: Point<f64, Logical>,
    output: Size<f64, Logical>,
    scale: f64,
    frame: &mut Vec<Element>,
) -> Rectangle<i32, Physical> {
    let strip = &row.expansion.strip;
    let count = row.desktops.len();
    let on_screen = |rectangle: Rectangle<f64, Logical>| {
        round_edges(Rectangle::new(rectangle.loc + shift, rectangle.size).to_physical(scale))
    };
    let bar = on_screen(strip.bar(output));
    let placed = |index: usize| strip.placed(index, count, output, row.pointer);
    let ring = (strip.grown && !strip.growth.moving()).then(|| on_screen(placed(row.current)));
    let close = strip.close().map(|index| {
        let pressed = row.expansion.pressed
            && strip.hit(row.pointer - shift, count, output) == Some(Hit::Close(index));
        let centre = close_centre(strip.thumbnail(index, count, output)) + shift;
        (centre.to_physical(scale), pressed)
    });
    effects.push_strip_controls(ring, close, scale, frame);
    let is_desktop = |index: usize| full_screen_window(&row.desktops[index]).is_none();
    let split_preview = row.expansion.split_preview(row.desktops);
    let split_at = |index: usize| split_preview.filter(|(at, ..)| *at == index);
    let cell = |index: usize| {
        on_screen(if strip.grown {
            placed(index)
        } else {
            strip.pill(index, count, output)
        })
    };
    let ghost = row.expansion.ghost.as_ref().and_then(|ghost| {
        let index = row
            .desktops
            .iter()
            .position(|entry| full_screen_window(entry) == Some(&ghost.app))?;
        let (left, right) = ghost.side.left_right(&ghost.window, &ghost.app);
        Some((
            MAX_DESKTOPS,
            cell(index),
            split_name(left, right),
            ghost.opacity as f32,
        ))
    });
    let slot = strip
        .gap(count, output)
        .zip(row.expansion.gap_window())
        .filter(|_| strip.grown);
    let slot_name = slot.map(|(tile, window)| {
        (
            MAX_DESKTOPS + 1,
            on_screen(tile),
            Name::App(window.toplevel().unwrap().wl_surface()),
            1.0,
        )
    });
    let cells = (0..count).map(|index| {
        let entry = &row.desktops[index];
        let joined = split_at(index).and_then(|(_, window, side, _)| {
            Some(side.left_right(window, full_screen_window(entry)?))
        });
        let name = joined
            .or_else(|| split_windows(entry))
            .map(|(left, right)| split_name(left, right))
            .or_else(|| {
                full_screen_window(entry)
                    .map(|window| Name::App(window.toplevel().unwrap().wl_surface()))
            })
            .unwrap_or_else(|| Name::Desktop(desktop_number(index, is_desktop)));
        (index, cell(index), name, 1.0)
    });
    let layouts = strip.shows_layouts(count, output);
    effects.push_desktop_names(
        renderer,
        ghost.into_iter().chain(slot_name).chain(cells),
        (strip.grown, layouts),
        bar,
        scale,
        frame,
    );
    if layouts {
        let buttons = (0..count).filter_map(|index| {
            let desktop = desktop_of(row.desktops, index)?;
            let display = &row.expansion.display;
            let own = row.tiling.own_layout(display, desktop);
            Some(LayoutButton {
                index,
                area: on_screen(strip.beside_the_name(index, placed(index))),
                layout: own.unwrap_or_else(|| row.tiling.general()),
                own: own.is_some(),
            })
        });
        effects.push_layout_buttons(renderer, buttons, bar, scale, frame);
    }
    if strip.grown {
        let moving = strip.moving.map(|(from, _)| from);
        let others = (0..count).filter(|&index| Some(index) != moving);
        for index in moving.into_iter().chain(others) {
            let desktop = &row.desktops[index];
            let thumbnail = placed(index);
            let factor = thumbnail.size.h / output.h;
            let whole = on_screen(thumbnail);
            let mut shown = whole;
            if let Some((_, _, side, left)) = split_at(index) {
                let (left_share, right_share) = split_shares(thumbnail, left);
                let (placeholder, rest) = side.left_right(left_share, right_share);
                shown = on_screen(rest);
                effects.push_placeholder(0, on_screen(placeholder), bar, scale, frame);
            }
            let Some(clip) = shown.intersection(bar) else {
                continue;
            };
            for window in front_to_back(desktop).filter(|window| !concealed(window)) {
                let Some(geometry) = desktop.element_geometry(window) else {
                    continue;
                };
                let surface = window.toplevel().unwrap().wl_surface();
                let geometry = Rectangle::new(geometry.loc - window.geometry().loc, geometry.size);
                let placement = miniature(geometry, whole.loc, factor);
                effects.push_thumbnail_bar(window, &placement, clip, scale, frame);
                effects.push_thumbnail(renderer, surface, placement, clip, scale, frame);
            }
            let wallpapers = wallpapers(row.layers, desktop_of(row.desktops, index))
                .filter(|_| is_desktop(index));
            for (surface, geometry) in wallpapers {
                let placement = miniature(geometry, whole.loc, factor);
                effects.push_thumbnail(renderer, surface, placement, clip, scale, frame);
            }
            effects.push_backdrop(index, clip, !is_desktop(index), frame);
        }
        if let Some((tile, _)) = slot {
            effects.push_placeholder(1, on_screen(tile), bar, scale, frame);
        }
    }
    let add = (strip.add_centre(count, output) + shift).to_physical(scale);
    let pill = (!strip.grown).then(|| on_screen(strip.pill(row.current, count, output)));
    effects.push_strip_marks(add, pill, scale, frame);
    if let Some(preview) = strip.preview(count, output) {
        let whole = on_screen(preview);
        if let Some(clip) = whole.intersection(bar) {
            let factor = preview.size.h / output.h;
            for (surface, geometry) in wallpapers(row.layers, None) {
                let placement = miniature(geometry, whole.loc, factor);
                effects.push_thumbnail(renderer, surface, placement, clip, scale, frame);
            }
            effects.push_backdrop(MAX_DESKTOPS, clip, false, frame);
        }
    }
    bar
}

fn miniature(
    geometry: Rectangle<i32, Logical>,
    desktop_offset: Point<i32, Physical>,
    expansion: f64,
) -> Placement {
    Placement {
        geometry,
        desktop_offset,
        expansion,
        ringed: false,
        title: None,
        roundness: 1.0,
    }
}

pub enum Backend {
    Drm(Box<Drm>),
    Winit(Box<Winit>),
}

impl Backend {
    pub fn renderer(&mut self) -> &mut GlesRenderer {
        match self {
            Backend::Drm(drm) => drm.renderer(),
            Backend::Winit(winit) => winit.renderer(),
        }
    }

    pub fn renderer_and_effects(&mut self) -> (&mut GlesRenderer, &Effects) {
        match self {
            Backend::Drm(drm) => drm.renderer_and_effects(),
            Backend::Winit(winit) => winit.renderer_and_effects(),
        }
    }

    pub fn draws(&self, output: &Output) -> bool {
        match self {
            Backend::Drm(drm) => drm.draws(output),
            Backend::Winit(_) => true,
        }
    }
}

pub struct DndIcon {
    pub surface: WlSurface,
    pub offset: Point<i32, Logical>,
}

pub struct State {
    pub display_handle: DisplayHandle,
    pub loop_handle: LoopHandle<'static, State>,
    pub loop_signal: LoopSignal,
    pub start_time: Instant,
    pub backend: Backend,
    pub output: Output,
    pub desktops: Vec<Space<Window>>,
    pub hidden_panels: Vec<(Window, usize, Point<i32, Logical>)>,
    pub swipe: Option<Swipe>,
    pub growth: Vec<Growth>,
    pub last_press: Option<(InputTime, Point<f64, Logical>)>,
    pub app_double_clicked: bool,
    pub expansion: Expansion,
    pub popups: PopupManager,
    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub kde_decoration_state: KdeDecorationState,
    pub layer_shell_state: WlrLayerShellState,
    pub shm_state: ShmState,
    pub dmabuf_state: DmabufState,
    pub rendering_feedback: Option<DmabufFeedback>,
    pub capture_dmabufs: Option<DmabufConstraints>,
    pub output_capture_source_state: OutputCaptureSourceState,
    pub toplevel_capture_source_state: ToplevelCaptureSourceState,
    pub foreign_toplevel_list_state: ForeignToplevelListState,
    pub offered_window: Option<ForeignToplevelHandle>,
    pub image_copy_capture_state: ImageCopyCaptureState,
    pub captures: Vec<Capture>,
    pub readbacks: Vec<Readback>,
    pub shots: Vec<Shot>,
    pub capture_bus: Option<zbus::blocking::Connection>,
    pub spaces: Spaces,
    pub portal_shot: Option<(zbus::zvariant::OwnedObjectPath, Destination)>,
    pub selection: Option<Selection>,
    pub seat_state: SeatState<State>,
    pub data_device_state: DataDeviceState,
    pub primary_selection_state: PrimarySelectionState,
    pub virtual_keymap: Option<u32>,
    pub syncobj_state: Option<smithay::wayland::drm_syncobj::DrmSyncobjState>,
    pub xdg_activation_state: XdgActivationState,
    pub xdg_foreign_state: XdgForeignState,
    pub seat: Seat<State>,
    pub needs_redraw: bool,
    pub popovers_unsettled: bool,
    pub pointer_press: Option<(Serial, WlSurface, Instant)>,
    pub popup_return_focus: Option<(WlSurface, Option<WlSurface>)>,
    pub frames: Vec<Frames>,
    pub suppressed_keys: Vec<Keycode>,
    pub app_switcher: crate::windows::app_switcher::AppSwitcher,
    pub cursor_status: CursorImageStatus,
    pub cursors: Cursors,
    pub shake: Shake,
    pub dnd_icon: Option<DndIcon>,
    pub frame_elements: Vec<Element>,
    pub pacing: Pacing,
    pub closing: Vec<Closing>,
    pub theme_fade: Option<ThemeFade>,
    pub display_filter: DisplayFilter,
    pub zoom: Zoom,
    pub assisted_keys: AssistedKeys,
    pub mouse_keys: MouseKeys,
    pub look: Option<(ColorScheme, Rgba)>,
    pub popups_fading_until: Duration,
    pub minimized: Vec<Minimized>,
    pub hidden: Vec<Hidden>,
    pub dock: Dock,
    pub screen_frame: ::config::ScreenFrame,
    pub frame_shown: Spring,
    pub layouts_in_bar: bool,
    pub keyboard: config::Keyboard,
    pub keys: crate::keys::Keys,
    pub mouse: config::Mouse,
    pub wheel_rest: [f64; 2],
    pub mouse_buttons: crate::mouse_buttons::MouseButtons,
    pub mouse_hardware: crate::mouse_hardware::MouseHardware,
    pub trackpad: config::Trackpad,
    pub dock_push: Option<(Output, Duration)>,
    pub lid: Lid,
    pub wallpaper_sample: Option<Sample>,
    pub wallpaper_reading: Reading,
    pub wallpaper_changed: bool,
    pub greetings_pid: Option<i32>,
    pub greetings_held: bool,
    pub shown_desktop: Option<u32>,
    pub windows_tinted: bool,
    pub button_layout: ButtonLayout,
    pub global_menu: GlobalMenu,
    pub toplevel_followers: Vec<Follower>,
    pub asking_attention: Vec<Window>,
    pub toplevels_changed: bool,
    pub backdrop_followers: Vec<crate::protocols::backdrop::Follower>,
    pub backdrop_pictures: Vec<(u32, Picture)>,
    pub bar_reveal: BarReveal,
    pub arrivals: Vec<(LayerSurface, Spring)>,
    pub edit_space: crate::windows::edit_space::EditSpace,
    pub tile_drag: TileDrag,
    pub mosaic: Mosaic,
    pub stage: Stage,
    pub pick: Option<Pick>,
    pub mirrors: Vec<(Output, Output)>,
    pub by_surface: HashMap<WlSurface, Window>,
    pub lock: crate::lock::Lock,
    pub idle: crate::idle::Idle,
    pub keyboard_light: crate::keyboard_light::KeyboardLight,
    pub typing: crate::text_replacements::Typing,
    pub composer: Option<crate::compose::Composer>,
    pub dictation: Option<crate::dictation::Dictation>,
    pub shell_calls: std::sync::mpsc::Sender<crate::shell_call::Call>,
    pub nap: crate::nap::Nap,
    pub window_buttons: crate::window_buttons::WindowButtons,
    pub leaving_to_close: Option<Window>,
    pub agent: crate::agent::Agent,
    pub game: crate::game::Game,
}

#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
    pub sandboxed: bool,
    pub pid: Option<i32>,
    pub gtk: std::sync::atomic::AtomicBool,
}

impl ClientState {
    pub fn new(stream: &UnixStream, sandboxed: bool) -> ClientState {
        ClientState {
            sandboxed,
            pid: process_at(stream),
            ..ClientState::default()
        }
    }
}

// rustix's Pid cannot hold the 0 the kernel gives for a process outside this one's namespace.
fn process_at(stream: &UnixStream) -> Option<i32> {
    let mut peer = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut size = size_of_val(&peer) as libc::socklen_t;
    let asked = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut peer).cast(),
            &mut size,
        )
    };
    (asked == 0 && peer.pid > 0).then_some(peer.pid)
}

impl ClientData for ClientState {}

impl State {
    pub fn refresh_desktops(&mut self) {
        for desktop in &mut self.desktops {
            desktop.refresh();
        }
    }

    pub fn render(&mut self, index: usize, ahead: Duration) {
        self.refresh_desktops();
        self.popups.cleanup();
        if std::mem::take(&mut self.needs_redraw) {
            for frames in &mut self.frames {
                frames.needs_redraw = true;
            }
        }
        self.frames[index].needs_redraw = false;
        let output = self.frames[index].output.clone();
        let primary = output == self.output;
        let started = monotonic_now();
        self.frames[index].drawn_at = started;
        let now = self.start_time.elapsed() + ahead;
        if primary {
            self.advance_slide(now);
            self.advance_growth(now);
            self.advance_expansion(now);
            self.advance_bar(now);
            self.advance_screen_frame(now);
            self.advance_arrivals(now);
            self.advance_edit_space(now);
            self.advance_tile_drag(now);
            self.advance_popovers(now);
            self.advance_closing(now);
            self.advance_theme_fade(now);
            self.advance_lock_cover(now);
            self.needs_redraw |= now < self.popups_fading_until;
            self.advance_lights(now);
            self.advance_minimized(now);
            self.advance_stage(now);
            self.advance_shake(now);
            self.advance_zoom(now);
            self.tint_windows(now);
        }
        self.advance_panels(now);
        self.refresh_inhibited();
        self.follow_game();
        self.follow_full_screen(index, &output);
        let pointer = self.seat.get_pointer().unwrap().current_location();
        let origin = output.current_location().to_f64();
        let scene = self.mirror_source(&output).unwrap_or(&output);
        let pointed = self.output_at(pointer) == Some(scene);
        let chosen = self.chosen_area(pointer);
        if !(primary && self.pick.is_some()) && pointed {
            let (renderer, at) = (self.backend.renderer(), pointer - origin);
            let (shake, frame) = (&self.shake, &mut self.frame_elements);
            self.frames[index].needs_redraw |= match &self.selection {
                Some(selection) => {
                    let drawn = selection.pointer();
                    self.cursors
                        .push_drawn(renderer, &output, drawn, at, shake, frame)
                }
                None => self
                    .cursors
                    .push(renderer, &output, &self.cursor_status, at, shake, frame),
            };
        }
        if let Some(at) = self.agent.at.filter(|_| pointed) {
            let scale = output.current_scale().fractional_scale();
            let (_, effects) = self.backend.renderer_and_effects();
            effects.push_agent_halo(
                (at - origin).to_physical(scale),
                scale,
                &mut self.frame_elements,
            );
        }
        if let Some((at, listened)) = self.dictation_sign(&output, now) {
            let scale = output.current_scale().fractional_scale();
            let (_, effects) = self.backend.renderer_and_effects();
            self.needs_redraw |= effects.push_dictation(
                (at - origin).to_physical(scale),
                listened,
                scale,
                &mut self.frame_elements,
            );
        }
        if primary
            && !self.lock.locked()
            && let Some(holds) = self.assisted_keys.displayed()
            && let Some(mut area) = self.work_area()
        {
            area.loc -= output.current_location();
            let mac = self.keys.shows_mac_labels();
            let (renderer, effects) = self.backend.renderer_and_effects();
            effects.push_sticky_keys(
                renderer,
                area,
                holds,
                mac,
                output.current_scale().fractional_scale(),
                &mut self.frame_elements,
            );
        }
        let cursor_elements = self.frame_elements.len();
        if let Some(selection) = self.selection.as_ref() {
            let chosen = chosen.map(|area| Rectangle::new(area.loc - origin, area.size));
            selection.push(&output, chosen, &mut self.frame_elements);
        }
        if let Some(icon) = self
            .dnd_icon
            .as_ref()
            .filter(|icon| pointed && icon.surface.alive())
        {
            let scale = output.current_scale().fractional_scale();
            self.frame_elements
                .extend(render_elements_from_surface_tree::<_, Element>(
                    self.backend.renderer(),
                    &icon.surface,
                    (pointer - origin + icon.offset.to_f64())
                        .to_physical(scale)
                        .to_i32_round(),
                    scale,
                    1.0,
                    Kind::Unspecified,
                ));
        }
        if let Some(fade) = self.theme_fade.as_ref() {
            self.frame_elements.extend(fade.element(&output, now));
        }
        self.push_game_figures(&output);
        self.push_scene(&output, now);
        let scene = self.mirror_source(&output).unwrap_or(&output);
        let zoomed = self.zoom.on(pointer, output_geometry(scene).to_f64());
        let (renderer, effects) = self.backend.renderer_and_effects();
        let filtered = self.display_filter.element(
            renderer,
            &effects.display_filter,
            &output,
            zoomed,
            &self.frame_elements,
        );
        let frame = filtered
            .as_ref()
            .map_or(&self.frame_elements[..], |(element, _)| {
                std::slice::from_ref(element)
            });
        let layers = layer_map_for_output(&output);
        let promised = self.promised_to_game(&output);
        let promised = promised.as_ref();
        let scanout = |states: &RenderElementStates| {
            let states = filtered
                .as_ref()
                .map_or(states, |(_, unfiltered)| unfiltered);
            scanout(&output, &self.desktops, &layers, promised, states)
        };
        let (rendered, fence) = match &mut self.backend {
            Backend::Drm(drm) => drm.render(&output, frame, scanout),
            Backend::Winit(winit) => winit.render(&output, frame, scanout),
        }
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "render failed");
            self.frames[index].needs_redraw = true;
            (false, None)
        });
        drop(layers);
        let effects = self.backend.renderer_and_effects().1;
        self.needs_redraw |= effects.regions_fading.take() | effects.probing.take();
        self.render_captures(&output, cursor_elements);
        self.frame_elements.clear();
        if rendered && primary && self.lock.covers(now) {
            self.confirm_lock();
        }
        match (&self.backend, rendered) {
            (Backend::Winit(winit), true) if winit.is_unseen(&output) => {
                self.measure_render(index, started, None);
                self.frame_done(index);
                self.wait_for_estimated_vblank(index);
            }
            (_, true) => {
                self.frame_in_flight(index);
                self.measure_render(index, started, fence);
                self.frame_done(index);
            }
            (_, false) => self.wait_for_estimated_vblank(index),
        }
    }

    pub fn push_scene(&mut self, output: &Output, now: Duration) {
        let scene = self.mirror_source(output).unwrap_or(output).clone();
        let primary = scene == self.output;
        let pointer = self.seat.get_pointer().unwrap().current_location();
        let docked = self.dock_output() == scene;
        let edits_lock = self.edits_lock();
        let layers = layer_map_for_output(&scene);
        let view = &self.frames[self.view_index(&scene)].view;
        let active = self
            .global_menu
            .toplevel
            .as_ref()
            .and_then(|toplevel| self.window_for_surface(toplevel))
            .and_then(|window| self.entry_holding(window));
        let row = Row {
            desktops: &self.desktops,
            current: view.current,
            slide: view.slide.as_ref(),
            backdrop_pictures: &self.backdrop_pictures,
            growth: &self.growth,
            expansion: &self.expansion,
            tiling: self.mosaic.settings(),
            tile_drag: &self.tile_drag,
            stage: &self.stage,
            pointer,
            layers: &layers,
            shell_shown: self.shell_shown(&scene),
            active,
            focused: active.is_none_or(|entry| entry == view.current)
                && (active.is_some()
                    || self
                        .seat
                        .get_keyboard()
                        .and_then(|keyboard| keyboard.current_focus())
                        .is_some_and(|focus| self.keeps_app_menu(&focus))),
            closing: &self.closing,
            minimized: match docked {
                true => &self.minimized,
                false => &[],
            },
            now,
            windows_shown: self.edit_space.windows_shown(),
            pick: self.pick.as_mut().filter(|_| primary),
            lock: self.lock.revealed_on(output, now),
            cover: self.lock.cover(now),
            covered: self.lock.covers(now),
            primary,
            sight: Sight {
                desktops: &self.desktops,
                frames: &self.frames,
                mirrors: &self.mirrors,
                main: &self.output,
                separate: self.dock.separate_spaces,
            },
            scene: &scene,
            greetings_held: self.greetings_held,
            edits_lock,
            shade: self.bar_reveal.shade.value as f32,
        };
        let tiled = self.mosaic.look(self.expansion.progress.value);
        let (renderer, effects) = self.backend.renderer_and_effects();
        effects.tiled.set(tiled);
        effects.edges.shown.set(self.frame_shown.value);
        elements(renderer, effects, row, output, &mut self.frame_elements);
        effects.tiled.take();
        let strip = &mut self.expansion.strip;
        if primary && strip.grown {
            let names = effects.desktop_name_widths(output.current_scale().fractional_scale());
            self.needs_redraw |= std::mem::replace(&mut strip.names, names) != names;
        }
    }

    pub fn frame_done(&mut self, index: usize) {
        self.send_callbacks(index);
        self.release_holds();
    }

    fn send_callbacks(&mut self, index: usize) {
        self.callbacks_sent(index);
        let frames = &self.frames[index];
        let output = frames.output.clone();
        let drawn = (&output, frames.drawn_at);
        let time = monotonic_now();
        let scanout_feedback = match &self.backend {
            Backend::Drm(drm) => drm.scanout_feedback(&output),
            Backend::Winit(_) => None,
        };
        let feedback = self.rendering_feedback.as_ref().zip(scanout_feedback);
        for window in mapped_windows(&self.desktops) {
            if let Some((rendering, scanout)) = feedback {
                let chosen = match is_full_screen(window) {
                    true => scanout,
                    false => rendering,
                };
                window.send_dmabuf_feedback(&output, surface_primary_scanout_output, |_, _| chosen);
            }
            window.send_frame(
                &output,
                time,
                Some(HIDDEN_FRAME_INTERVAL),
                |surface, data| {
                    let shown_on = surface_primary_scanout_output(surface, data);
                    self.pacing.let_next_through(drawn, shown_on, data)
                },
            );
        }
        for window in self.recorded_windows() {
            if self.window_output(window) == output {
                window.send_frame(&output, time, Some(Duration::ZERO), |_, data| {
                    self.pacing
                        .let_next_through(drawn, Some(output.clone()), data)
                });
            }
        }
        self.send_backdrop(&output);
        let rained_on = self.by_surface.keys().any(wet);
        let lock_shown = self.lock.cover(self.start_time.elapsed()).is_some() || self.edits_lock();
        send_wallpaper_frames(drawn, &self.pacing, rained_on, lock_shown, time);
        if let Some(surface) = self.lock.surface_on(&output) {
            let drawn_here = |_: &WlSurface, data: &SurfaceData| {
                self.pacing
                    .let_next_through(drawn, Some(output.clone()), data)
            };
            send_frames_surface_tree(surface, &output, time, None, drawn_here);
        }
        if output != self.output {
            return;
        }
        let primary_output = |_: &WlSurface, data: &SurfaceData| {
            self.pacing
                .let_next_through(drawn, Some(output.clone()), data)
        };
        if let CursorImageStatus::Surface(surface) = &self.cursor_status {
            send_frames_surface_tree(
                surface,
                &self.output,
                time,
                Some(Duration::ZERO),
                primary_output,
            );
        }
        if let Some(icon) = &self.dnd_icon {
            send_frames_surface_tree(
                &icon.surface,
                &self.output,
                time,
                Some(Duration::ZERO),
                primary_output,
            );
        }
    }
}
