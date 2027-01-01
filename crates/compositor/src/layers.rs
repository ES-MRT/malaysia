use std::cell::Cell;
use std::time::Duration;

use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::surface::render_elements_from_surface_tree;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::desktop::{
    LayerMap, LayerSurface, PopupManager, Space, WindowSurfaceType, layer_map_for_output,
};
use smithay::output::Output;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::wayland_server::protocol::{wl_output::WlOutput, wl_surface::WlSurface};
use smithay::reexports::wayland_server::{Client, Resource};
use smithay::utils::{IsAlive, Logical, Point, Rectangle, SERIAL_COUNTER, Size};
use smithay::wayland::compositor::{get_children, with_states};
use smithay::wayland::shell::wlr_layer::{
    Anchor, ExclusiveZone, KeyboardInteractivity, Layer, LayerSurface as WlrLayerSurface,
    LayerSurfaceCachedState, WlrLayerShellHandler, WlrLayerShellState,
};
use smithay::wayland::shell::xdg::PopupSurface;

use crate::displays::output_geometry;
use crate::effects::Effects;
use crate::protocols::{effects, focus, sibling};
use crate::security::pid_of;
use crate::spring::Spring;
use crate::state::{Element, State};
use crate::wallpaper::is_on_lock;
use crate::windows::frame::{self, BAR, Window};
use crate::windows::sheet::asks_the_person;
use crate::workspaces::expansion::Expansion;
use crate::workspaces::full_screen::{
    borrows_bar, full_screen_window, is_browser, show_own_bar, split_windows,
};

const WIDGETS: &str = "widgets";
const WALLPAPER: &str = "malaysia-wallpaper";
pub const SCREENSHOT: &str = "screenshot";
pub const LOCK_EDITOR: &str = "lock-editor";

struct Shell(&'static str);

pub struct Placed;

struct Summoned(Cell<bool>);

struct GaveKeys(Cell<bool>);

type Placement = (
    Size<i32, Logical>,
    Anchor,
    ExclusiveZone,
    Option<Anchor>,
    [i32; 4],
    KeyboardInteractivity,
    Layer,
);

fn placement(state: &LayerSurfaceCachedState) -> Option<Placement> {
    state.last_acked.map(|_| {
        let margin = state.margin;
        (
            state.size,
            state.anchor,
            state.exclusive_zone,
            state.exclusive_edge,
            [margin.top, margin.right, margin.bottom, margin.left],
            state.keyboard_interactivity,
            state.layer,
        )
    })
}

fn trusted_binary(layer: Layer, namespace: &str) -> &'static str {
    match layer {
        Layer::Bottom if namespace == WIDGETS => "malaysia-shell",
        Layer::Overlay if namespace == WALLPAPER => WALLPAPER,
        Layer::Background => WALLPAPER,
        Layer::Bottom => "fushi",
        Layer::Top | Layer::Overlay => "malaysia-shell",
    }
}

const GREETINGS_FADE: Duration = Duration::from_millis(design::GREETINGS_FADE_MS);
pub const GREETINGS_DESKTOP_WAIT: Duration =
    Duration::from_millis(design::GREETINGS_DESKTOP_WAIT_MS);
const GREETINGS_POLL: Duration = Duration::from_millis(design::GREETINGS_POLL_MS);

const OMEGA: f64 = ctdesign::FULLSCREEN_BAR.omega as f64;
const DAMPING: f64 = ctdesign::FULLSCREEN_BAR.damping as f64;

const OWN_BAR_PATIENCE: Duration =
    Duration::from_millis(ctdesign::FULLSCREEN_BAR.reveal_delay_ms as u64);

#[derive(Default)]
pub struct BarReveal {
    shown: bool,
    armed_at: Option<Duration>,
    slide: Spring,
    drawn: f64,
    notified: [Option<Window>; 2],
    paced_by: Option<OwnBar>,
    pub over: BarOver,
    display: Option<Output>,
    pub shade: Spring,
    shaded: bool,
    shade_desktop: usize,
    keyed: bool,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum BarOver {
    #[default]
    Wallpaper,
    FullScreen,
    Windows,
}

struct OwnBar {
    surface: WlSurface,
    top: i32,
    expires_at: Duration,
}

pub fn wallpaper_shaded(
    expansion: &Expansion,
    desktop: &Space<Window>,
    output: &Output,
    layers: &LayerMap,
) -> bool {
    !expansion.open && !expansion.revealed && windows_span_the_bar(desktop, output, layers)
}

fn windows_span_the_bar(desktop: &Space<Window>, output: &Output, layers: &LayerMap) -> bool {
    let zone = layers.non_exclusive_zone();
    let frames = || {
        desktop
            .elements()
            .filter_map(|window| desktop.element_geometry(window))
    };
    desktop.output_geometry(output).is_some_and(|screen| {
        span_the_top(frames, Rectangle::new(screen.loc + zone.loc, zone.size))
    })
}

fn span_the_top<Frames: Iterator<Item = Rectangle<i32, Logical>>>(
    frames: impl Fn() -> Frames,
    area: Rectangle<i32, Logical>,
) -> bool {
    let mut reached = area.loc.x;
    while let Some(right) = frames()
        .filter(|frame| frame.loc.y <= area.loc.y && frame.loc.x <= reached)
        .map(|frame| frame.loc.x + frame.size.w)
        .max()
        .filter(|right| *right > reached)
    {
        reached = right;
    }
    reached >= area.loc.x + area.size.w
}

fn share_under(top: i32, bottom: i32) -> f64 {
    (f64::from(top) / f64::from(bottom.max(1))).clamp(0.0, 1.0)
}

pub struct Arrival(Cell<f64>);

pub fn bar_alpha(expansion: &Expansion) -> f32 {
    (1.0 - expansion.progress.value).clamp(0.0, 1.0) as f32
}

#[derive(Clone, Copy)]
pub struct ShellShown {
    pub bar: f64,
    pub dock: f64,
    desktop: f32,
    items: [f32; 2],
    pub per_desktop: [(f64, f64); 2],
    pictured: bool,
}

fn shown<'a>(
    layers: &'a LayerMap,
    expansion: &Expansion,
    shell: ShellShown,
) -> impl Iterator<Item = (&'a LayerSurface, f32)> {
    let top_alpha = if shell.bar > 0.0 {
        bar_alpha(expansion)
    } else {
        0.0
    };
    [(Layer::Overlay, 1.0), (Layer::Top, top_alpha)]
        .into_iter()
        .flat_map(move |(layer, alpha)| {
            layers
                .layers_on(layer)
                .rev()
                .map(move |surface| (surface, if is_dock(surface) { 1.0 } else { alpha }))
        })
        .filter(move |(surface, alpha)| {
            *alpha > 0.0 && !(shell.pictured && surface.namespace() == SCREENSHOT)
        })
}

pub fn is_dock(surface: &LayerSurface) -> bool {
    surface.namespace() == "dock"
}

pub fn dock_plate(dock: &LayerSurface) -> Rectangle<i32, Logical> {
    with_states(dock.wl_surface(), |states| {
        effects::committed(states).rects[0]
    })
}

pub fn shell_layer<'l>(
    layers: &'l LayerMap,
    layer: Layer,
    namespace: &str,
) -> Option<&'l LayerSurface> {
    layers.layers_on(layer).find(|surface| {
        surface.namespace() == namespace && surface.user_data().get::<Shell>().is_some()
    })
}

fn gave_keys(surface: &LayerSurface) -> bool {
    surface
        .user_data()
        .get::<GaveKeys>()
        .is_some_and(|gave| gave.0.get())
}

pub fn is_haibara(surface: &LayerSurface) -> bool {
    surface.namespace() == "haibara"
}

pub fn bar_bottom(layers: &LayerMap) -> i32 {
    layers
        .layers_on(Layer::Top)
        .filter(|surface| !is_dock(surface))
        .filter_map(|surface| layers.layer_geometry(surface))
        .map(|geometry| geometry.loc.y + geometry.size.h)
        .max()
        .unwrap_or(0)
}

pub fn drawn_at(
    surface: &LayerSurface,
    layers: &LayerMap,
    shell: ShellShown,
) -> Option<Point<f64, Logical>> {
    let geometry = layers.layer_geometry(surface)?;
    let arrived = surface
        .user_data()
        .get::<Arrival>()
        .map_or(1.0, |arrival| arrival.0.get());
    let hidden = if surface.layer() != Layer::Top {
        0.0
    } else if is_dock(surface) {
        (1.0 - shell.dock * arrived) * f64::from(geometry.size.h)
    } else {
        (shell.bar * arrived - 1.0) * f64::from(bar_bottom(layers))
    };
    let edge = match is_dock(surface) {
        true => on_its_edge(surface, geometry.size),
        false => Point::default(),
    };
    Some((geometry.loc + edge).to_f64() + Point::from((0.0, hidden)))
}

fn on_its_edge(surface: &LayerSurface, room: Size<i32, Logical>) -> Point<i32, Logical> {
    let drawn = surface.bbox().size;
    match surface.cached_state().exclusive_edge {
        Some(Anchor::BOTTOM) => (0, room.h - drawn.h).into(),
        Some(Anchor::RIGHT) => (room.w - drawn.w, 0).into(),
        _ => Point::default(),
    }
}

fn desktop_layers<'a>(
    layers: &'a LayerMap,
    expansion: &Expansion,
    shell: ShellShown,
) -> impl Iterator<Item = (&'a LayerSurface, Point<i32, Logical>, f32)> {
    let desktop = match shell.dock > 0.0 {
        true => shell.desktop * bar_alpha(expansion),
        false => 0.0,
    };
    let [items, widgets] = shell.items;
    [(true, widgets), (false, items)]
        .into_iter()
        .filter(move |(_, shown)| desktop * shown > 0.0)
        .flat_map(move |(widgets, shown)| {
            layers
                .layers_on(Layer::Bottom)
                .rev()
                .filter(move |surface| (surface.namespace() == WIDGETS) == widgets)
                .filter_map(move |surface| {
                    let at = layers.layer_geometry(surface)?.loc;
                    Some((surface, at, desktop * shown))
                })
        })
}

pub fn push_desktop(
    renderer: &mut GlesRenderer,
    effects: &Effects,
    layers: &LayerMap,
    expansion: &Expansion,
    shell: ShellShown,
    (scale, stride): (f64, Option<i32>),
    frame: &mut Vec<Element>,
) {
    let copies = match stride {
        Some(stride) => shell
            .per_desktop
            .map(|(offset, shown)| ((offset * f64::from(stride)).round() as i32, shown)),
        None => [(0, 1.0), (0, 0.0)],
    };
    for (surface, location, opacity) in desktop_layers(layers, expansion, shell) {
        for (start, _) in copies.into_iter().filter(|(_, shown)| *shown > 0.0) {
            effects.push_layer(
                renderer,
                surface,
                location.to_physical_precise_round(scale) + expansion.strip.axis.point(start, 0),
                opacity,
                scale,
                frame,
            );
        }
    }
}

pub fn layout_menu<'l>(layers: &'l LayerMap, expansion: &Expansion) -> Option<&'l LayerSurface> {
    let bar = expansion
        .menu_asked
        .then(|| shell_layer(layers, Layer::Top, "menubar"))??;
    let mut popups = PopupManager::popups_for_surface(bar.wl_surface());
    popups.next().map(|_| bar)
}

fn bar_menu_open(layers: &LayerMap) -> bool {
    layers.layers_on(Layer::Top).any(|surface| {
        PopupManager::popups_for_surface(surface.wl_surface())
            .next()
            .is_some()
    })
}

pub fn push_shell(
    renderer: &mut GlesRenderer,
    effects: &Effects,
    layers: &LayerMap,
    expansion: &Expansion,
    shell: ShellShown,
    (scale, stride): (f64, i32),
    frame: &mut Vec<Element>,
) -> Option<usize> {
    let mut under_dock = None;
    let menu = layout_menu(layers, expansion);
    if let Some(menu) = menu
        && let Some(bar) = layers.layer_geometry(menu)
    {
        let location = bar.loc.to_physical_precise_round(scale);
        effects.push_layer_popups(renderer, menu, location, 1.0, scale, frame);
    }
    for (surface, alpha) in
        shown(layers, expansion, shell).filter(|(shown, _)| Some(*shown) != menu)
    {
        let copies = match is_dock(surface) || surface.layer() != Layer::Top {
            true => [(0.0, 1.0), (0.0, 0.0)],
            false => shell.per_desktop,
        };
        for (desktop_offset, bar) in copies.into_iter().filter(|(_, bar)| *bar > 0.0) {
            let Some(drawn_at) = drawn_at(surface, layers, ShellShown { bar, ..shell }) else {
                continue;
            };
            let start = (desktop_offset * f64::from(stride)).round() as i32;
            let location =
                drawn_at.to_physical_precise_round(scale) + expansion.strip.axis.point(start, 0);
            effects.push_layer_popups(renderer, surface, location, alpha, scale, frame);
            if surface.namespace() == WIDGETS {
                effects.push_layer(renderer, surface, location, alpha, scale, frame);
                continue;
            }
            let drawn = render_elements_from_surface_tree::<_, Element>(
                renderer,
                surface.wl_surface(),
                location,
                scale,
                alpha,
                Kind::Unspecified,
            );
            effects.blur_fading_haibara(renderer, surface, drawn, scale, frame);
            if is_dock(surface) {
                under_dock = Some(frame.len());
            }
            effects.push_plates(surface, location, alpha, is_dock(surface), scale, frame);
            effects.push_notifications_veil(surface, location, alpha, scale, frame);
            if is_dock(surface) {
                let plate = dock_plate(surface).loc.to_physical_precise_round(scale);
                effects.push_pile(surface.wl_surface(), location + plate, scale, alpha, frame);
            }
        }
    }
    for (surface, location, opacity) in desktop_layers(layers, expansion, shell) {
        let location = location.to_physical_precise_round(scale);
        effects.push_layer_popups(renderer, surface, location, opacity, scale, frame);
    }
    under_dock
}

impl State {
    pub fn shell_under(
        &self,
        location: Point<f64, Logical>,
    ) -> Option<(LayerSurface, WlSurface, Point<f64, Logical>)> {
        let screen = self.output_at(location)?;
        if self
            .question_over_greetings()
            .and_then(|question| self.shown_desktop_of(question)?.element_geometry(question))
            .is_some_and(|question| question.to_f64().contains(location))
        {
            return None;
        }
        let output = screen.current_location().to_f64();
        let edits_lock = self.edits_lock();
        let layers = layer_map_for_output(screen);
        let shell = self.shell_shown(screen);
        if let Some(menu) = layout_menu(&layers, &self.expansion) {
            let bar = output + layers.layer_geometry(menu)?.loc.to_f64();
            if let Some((hit, at)) = menu.surface_under(location - bar, WindowSurfaceType::POPUP) {
                return Some((menu.clone(), hit, at.to_f64() + bar));
            }
        }
        shown(&layers, &self.expansion, shell)
            .map(|(surface, _)| surface)
            .filter(|surface| !edits_lock || surface.namespace() == LOCK_EDITOR)
            .filter(|surface| {
                !self.expansion.open || is_dock(surface) || surface.layer() == Layer::Overlay
            })
            .find_map(|surface| {
                let origin = output + drawn_at(surface, &layers, shell)?;
                let (hit, at) = surface.surface_under(location - origin, WindowSurfaceType::ALL)?;
                Some((surface.clone(), hit, at.to_f64() + origin))
            })
    }

    pub fn desktop_under(
        &self,
        location: Point<f64, Logical>,
        kind: WindowSurfaceType,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        let screen = self.output_at(location)?;
        let output = screen.current_location().to_f64();
        let layers = layer_map_for_output(screen);
        desktop_layers(&layers, &self.expansion, self.shell_shown(screen)).find_map(
            |(surface, location_on_output, _)| {
                let origin = output + location_on_output.to_f64();
                let (hit, at) = surface.surface_under(location - origin, kind)?;
                Some((hit, at.to_f64() + origin))
            },
        )
    }

    pub fn shows_widgets(&self, client: &Client) -> bool {
        layer_map_for_output(&self.output)
            .layers()
            .filter(|layer| layer.namespace() == WIDGETS)
            .any(|layer| layer.wl_surface().client().as_ref() == Some(client))
    }

    pub fn bar_over(&self, output: Option<&Output>) -> BarOver {
        let on = |display: &Output| output.is_none_or(|output| self.view_is(output, display));
        match self.bar_reveal.over {
            BarOver::FullScreen if on(&self.bar_display()) => BarOver::FullScreen,
            _ if self.bar_reveal.shaded && on(&self.output) => BarOver::Windows,
            _ => BarOver::Wallpaper,
        }
    }

    pub fn bar_display(&self) -> Output {
        match self.dock.separate_spaces {
            true => self.pointed_output().clone(),
            false => self.output.clone(),
        }
    }

    pub fn shell_shown(&self, output: &Output) -> ShellShown {
        let is_desktop = |index: usize| {
            f64::from(u8::from(
                full_screen_window(&self.desktops[index]).is_none(),
            ))
        };
        let view = self.view(output);
        let bar_drawn = match self.view_is(output, &self.bar_display()) {
            true => self.bar_reveal.drawn,
            false => 0.0,
        };
        let revealed = is_desktop(view.current).max(bar_drawn);
        let desktop = self.edit_space.desktop_shown();
        let space = self.desktops[view.current].id();
        let items = self.stage.desktop_shown(space, output);
        let pictured = !self.shots.is_empty();
        let Some(slide) = &view.slide else {
            return ShellShown {
                desktop,
                items,
                pictured,
                bar: revealed,
                dock: is_desktop(view.current),
                per_desktop: [(0.0, revealed), (0.0, 0.0)],
            };
        };
        let sliding = slide.position.value;
        let last = self.rank(output, self.desktops.len()) - 1;
        let position = sliding.clamp(0.0, last as f64);
        let (left, right) = (position.floor(), position.ceil());
        let fraction = position.fract();
        let shown_at =
            |rank: f64| is_desktop(self.at_rank(output, rank as usize).unwrap_or(view.current));
        let desktop_share = shown_at(left) * (1.0 - fraction) + shown_at(right) * fraction;
        ShellShown {
            desktop,
            items,
            pictured,
            bar: desktop_share.max(bar_drawn),
            dock: desktop_share,
            per_desktop: [
                (left - sliding, shown_at(left)),
                (right - sliding, shown_at(right) * fraction.ceil()),
            ],
        }
    }

    fn full_screen_windows(&self) -> [Option<Window>; 2] {
        let desktop = &self.desktops[self.current_on(&self.bar_display())];
        match split_windows(desktop) {
            Some((left, right)) => [Some(left.clone()), Some(right.clone())],
            None => [full_screen_window(desktop).cloned(), None],
        }
    }

    fn uncovered_full_screen_windows(&self) -> [Option<Window>; 2] {
        match self.expansion.open {
            true => [None, None],
            false => self.full_screen_windows(),
        }
    }

    pub fn track_bar(&mut self, location: Point<f64, Logical>) {
        let display = self.bar_display();
        let output = output_geometry(&display);
        if self.uncovered_full_screen_windows()[0].is_none() {
            return;
        }
        let y = location.y - f64::from(output.loc.y);
        let bar = ctdesign::FULLSCREEN_BAR;
        if self.bar_reveal.shown {
            let layers = layer_map_for_output(&display);
            let borrowed = self.bar_reveal.notified.iter().flatten().any(is_browser);
            let hide_line = f64::from(bar_bottom(&layers) + i32::from(borrowed) * BAR)
                + f64::from(bar.hide_below);
            let hidden = y > hide_line && !bar_menu_open(&layers);
            drop(layers);
            if hidden && !self.bar_has_keyboard() {
                self.hide_bar();
            }
        } else if y > f64::from(bar.reveal_edge) {
            self.bar_reveal.armed_at = None;
        } else if self.bar_reveal.armed_at.is_none() {
            self.arm_bar();
        }
    }

    pub fn drop_title_bars(&mut self) {
        let display = self.bar_display();
        let output = output_geometry(&display);
        let entry = self.current_on(&display);
        let windows = self.full_screen_windows();
        let progress = self.bar_reveal.slide.value.clamp(0.0, 1.0);
        let revealed = self.bar_reveal.shown || progress > 0.0;
        let bottom = bar_bottom(&layer_map_for_output(&display));
        let browser = windows.iter().flatten().any(is_browser);
        self.window_buttons.show(!browser);
        let mut drawn: Option<f64> = None;
        for window in windows.into_iter().flatten() {
            let lent = borrows_bar(&window, browser);
            window.reveal_bar(true, lent);
            let bar = window.bar();
            window.reveal_bar(revealed && bar > 0, lent);
            if bar == 0 && focus::places_own_bar(window.toplevel().unwrap().wl_surface()) {
                continue;
            }
            let shown = if bar == 0 {
                let free = output.size.h - window.geometry().size.h;
                free / 2 + (progress * f64::from(bottom)).round() as i32
            } else if revealed {
                let top = (progress * f64::from(bottom + bar)).round() as i32 - bar;
                drawn = Some(drawn.unwrap_or(0.0).max(share_under(top, bottom)));
                top
            } else {
                0
            };
            let desktop = &mut self.desktops[entry];
            if let Some(location) = desktop.element_location(&window)
                && location.y != output.loc.y + shown
            {
                desktop.relocate_element(&window, (location.x, output.loc.y + shown));
                self.needs_redraw = true;
            }
        }
        self.bar_reveal.drawn = drawn.unwrap_or(progress);
    }

    fn arm_bar(&mut self) {
        let now = self.start_time.elapsed();
        self.bar_reveal.armed_at = Some(now);
        let delay = Duration::from_millis(u64::from(ctdesign::FULLSCREEN_BAR.reveal_delay_ms));
        if let Err(error) =
            self.loop_handle
                .insert_source(Timer::from_duration(delay), move |_, _, state| {
                    if state.bar_reveal.armed_at == Some(now) {
                        state.reveal_bar();
                    }
                    TimeoutAction::Drop
                })
        {
            tracing::error!(%error, "bar timer failed");
        }
    }

    pub fn reveal_bar(&mut self) {
        let windows = self.uncovered_full_screen_windows();
        if windows[0].is_none() {
            return;
        }
        let bottom = bar_bottom(&layer_map_for_output(&self.bar_display()));
        let browser = windows.iter().flatten().any(is_browser);
        for window in windows.iter().flatten() {
            let covered = match borrows_bar(window, browser) {
                true => 0,
                false => bottom.max(0) as u32,
            };
            focus::send_bar(window.toplevel().unwrap().wl_surface(), true, covered);
            show_own_bar(window, true);
        }
        self.bar_reveal.notified = windows;
        self.bar_reveal.armed_at = None;
        self.slide_bar(true);
        self.pace_by_own_bar();
    }

    fn hide_bar(&mut self) {
        self.slide_bar(false);
        self.pace_by_own_bar();
        for window in std::mem::take(&mut self.bar_reveal.notified)
            .into_iter()
            .flatten()
            .filter(IsAlive::alive)
        {
            focus::send_bar(window.toplevel().unwrap().wl_surface(), false, 0);
            show_own_bar(&window, false);
        }
        self.bar_reveal.armed_at = None;
    }

    fn pace_by_own_bar(&mut self) {
        let expires_at = self.start_time.elapsed() + OWN_BAR_PATIENCE;
        let reveal = &mut self.bar_reveal;
        let windows = || reveal.notified.iter().flatten();
        let browser = windows().any(is_browser);
        reveal.paced_by = windows().filter(|_| !browser).find_map(|window| {
            let surface = window.toplevel().unwrap().wl_surface();
            focus::own_bar_top(surface).map(|top| OwnBar {
                surface: surface.clone(),
                top,
                expires_at,
            })
        });
        if reveal.paced_by.is_some() {
            reveal.slide = Spring::resting(reveal.slide.value);
        }
    }

    pub fn own_bar_drawn(&mut self, surface: &WlSurface) {
        let display = self.bar_display();
        let reveal = &mut self.bar_reveal;
        let Some(own_bar) = reveal
            .paced_by
            .as_mut()
            .filter(|own_bar| own_bar.surface == *surface)
        else {
            return;
        };
        let Some(top) = focus::own_bar_top(surface).filter(|top| *top != own_bar.top) else {
            return;
        };
        own_bar.top = top;
        own_bar.expires_at = self.start_time.elapsed() + OWN_BAR_PATIENCE;
        let bottom = bar_bottom(&layer_map_for_output(&display));
        reveal.slide = Spring::resting(share_under(top, bottom));
    }

    fn slide_bar(&mut self, shown: bool) {
        let now = self.start_time.elapsed();
        let reveal = &mut self.bar_reveal;
        let target = f64::from(u8::from(reveal.shown));
        reveal.slide.retarget(OMEGA, DAMPING, target, now);
        reveal.shown = shown;
        self.needs_redraw = true;
    }

    fn advance_shade(&mut self, now: Duration) {
        let current = self.current_on(&self.output);
        let desktop = &self.desktops[current];
        let shaded = wallpaper_shaded(
            &self.expansion,
            desktop,
            &self.output,
            &layer_map_for_output(&self.output),
        );
        let reveal = &mut self.bar_reveal;
        let target = f64::from(u8::from(shaded));
        if reveal.shade_desktop != current {
            reveal.shade = Spring::resting(target);
        } else if shaded != reveal.shaded {
            let old_target = f64::from(u8::from(reveal.shaded));
            reveal.shade.retarget(OMEGA, DAMPING, old_target, now);
        }
        reveal.shade_desktop = current;
        reveal.shaded = shaded;
        let levels = f64::from(u8::MAX);
        self.needs_redraw |=
            reveal.shade.advance(OMEGA, DAMPING, target, now, levels) == Some(true);
    }

    fn bar_has_keyboard(&self) -> bool {
        let focus = self.seat.get_keyboard().unwrap().current_focus();
        focus
            .and_then(|surface| self.shell_layer(&surface))
            .is_some_and(|layer| layer.namespace() == "menubar")
    }

    pub fn advance_bar(&mut self, now: Duration) {
        self.advance_shade(now);
        let keyed = self.bar_has_keyboard();
        if std::mem::replace(&mut self.bar_reveal.keyed, keyed) && !keyed {
            self.track_bar(self.seat.get_pointer().unwrap().current_location());
        }
        let current = self.uncovered_full_screen_windows();
        if current[0].is_none() {
            self.bar_reveal.armed_at = None;
        }
        let was_over = self.bar_reveal.over;
        let full_screen =
            current[0].is_some() && (was_over == BarOver::FullScreen || !self.sliding());
        let over = match full_screen {
            true => BarOver::FullScreen,
            false if self.bar_reveal.shaded => BarOver::Windows,
            false => BarOver::Wallpaper,
        };
        let display = self.bar_display();
        let moved = self.bar_reveal.display.as_ref() != Some(&display);
        if over != was_over || moved {
            self.bar_reveal.over = over;
            self.bar_reveal.display = Some(display);
            self.send_shell_bar();
        }
        if (self.bar_reveal.shown || self.bar_reveal.notified[0].is_some())
            && current != self.bar_reveal.notified
        {
            self.hide_bar();
        }
        let display = self.bar_display();
        let scale = display.current_scale().fractional_scale();
        let stride = f64::from(bar_bottom(&layer_map_for_output(&display))) * scale;
        let target = f64::from(u8::from(self.bar_reveal.shown));
        let reveal = &mut self.bar_reveal;
        let expired = reveal.paced_by.take_if(|own_bar| now >= own_bar.expires_at);
        if expired.is_some() {
            reveal.slide = Spring::new(reveal.slide.value, 0.0, now);
        }
        self.needs_redraw |= reveal.paced_by.is_some()
            || reveal.slide.advance(OMEGA, DAMPING, target, now, stride) == Some(true);
        self.drop_title_bars();
    }

    pub fn arrive(&mut self, surface: &LayerSurface) {
        let arrival = surface
            .user_data()
            .get_or_insert(|| Arrival(Cell::new(0.0)));
        arrival.0.set(0.0);
        self.arrivals.retain(|(arriving, _)| arriving != surface);
        let now = self.start_time.elapsed();
        self.arrivals
            .push((surface.clone(), Spring::new(0.0, 0.0, now)));
        self.send_shell_bar();
        self.needs_redraw = true;
    }

    pub fn advance_arrivals(&mut self, now: Duration) {
        let scale = self.output.current_scale().fractional_scale();
        self.arrivals.retain_mut(|(surface, slide)| {
            if surface.bbox().is_empty() {
                *slide = Spring::new(0.0, 0.0, now);
                return surface.alive();
            }
            let stride = f64::from(surface.bbox().size.h) * scale;
            let moving = slide.advance(OMEGA, DAMPING, 1.0, now, stride) == Some(true);
            if let Some(arrival) = surface.user_data().get::<Arrival>() {
                arrival.0.set(slide.value);
            }
            moving && surface.alive()
        });
        self.needs_redraw |= !self.arrivals.is_empty();
    }

    pub fn shell_layer(&self, surface: &WlSurface) -> Option<LayerSurface> {
        layer_map_for_output(&self.layer_output(surface)?)
            .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
            .filter(|layer| layer.user_data().get::<Shell>().is_some())
            .cloned()
    }

    fn question_over_greetings(&self) -> Option<&Window> {
        self.outputs()
            .any(|output| {
                shell_layer(&layer_map_for_output(output), Layer::Overlay, "greetings").is_some()
            })
            .then(|| {
                self.shown_windows()
                    .filter(|window| window.alive() && asks_the_person(window))
                    .last()
            })
            .flatten()
    }

    pub fn edits_lock(&self) -> bool {
        self.outputs().any(|output| {
            shell_layer(&layer_map_for_output(output), Layer::Overlay, LOCK_EDITOR).is_some()
        })
    }

    pub fn exclusive_surface(&self) -> Option<WlSurface> {
        if let Some(question) = self.question_over_greetings() {
            return Some(question.toplevel().unwrap().wl_surface().clone());
        }
        let edits_lock = self.edits_lock();
        let first = edits_lock.then(|| self.pointed_output());
        first.into_iter().chain(self.outputs()).find_map(|output| {
            let layers = layer_map_for_output(output);
            [Layer::Overlay, Layer::Top]
                .into_iter()
                .flat_map(|layer| layers.layers_on(layer).rev())
                .filter(|layer| !edits_lock || layer.namespace() == LOCK_EDITOR)
                .find(|layer| {
                    layer.cached_state().keyboard_interactivity == KeyboardInteractivity::Exclusive
                        && !gave_keys(layer)
                })
                .map(|layer| layer.wl_surface().clone())
        })
    }

    pub fn take_keys_from_dock(&self) {
        let exclusive = self.exclusive_surface();
        if let Some(dock) = exclusive.and_then(|surface| self.shell_layer(&surface)) {
            dock.user_data()
                .get_or_insert(|| GaveKeys(Cell::new(false)))
                .0
                .set(is_dock(&dock));
        }
    }

    pub fn is_search(&self, surface: &WlSurface) -> bool {
        self.shell_layer(surface)
            .is_some_and(|layer| is_haibara(&layer))
    }

    fn summon_to_active_display(&mut self, root: &WlSurface) {
        let Some(from) = self.layer_output(root) else {
            return;
        };
        let Some(layer) = layer_map_for_output(&from)
            .layer_for_surface(root, WindowSurfaceType::TOPLEVEL)
            .cloned()
        else {
            return;
        };
        let summoned =
            layer.cached_state().keyboard_interactivity == KeyboardInteractivity::Exclusive;
        let was_summoned = layer
            .user_data()
            .get_or_insert(|| Summoned(Cell::new(false)))
            .0
            .replace(summoned);
        if !summoned || was_summoned || layer.user_data().get::<Placed>().is_none() {
            return;
        }
        let to = self.active_output();
        if to == from {
            return;
        }
        layer_map_for_output(&from).unmap_layer(&layer);
        let mapped = layer_map_for_output(&to).map_layer(&layer);
        if let Err(error) = mapped {
            tracing::warn!(%error, "layer not moved to the active display");
        }
    }

    pub fn desktop_layer(&self) -> Option<WlSurface> {
        layer_map_for_output(self.pointed_output())
            .layers_on(Layer::Bottom)
            .filter(|_| self.is_desktop(self.pointed_current()))
            .find(|layer| layer.can_receive_keyboard_focus())
            .map(|layer| layer.wl_surface().clone())
    }

    pub fn is_desktop_layer(&self, surface: &WlSurface) -> bool {
        self.shell_layer(surface)
            .is_some_and(|layer| layer.layer() == Layer::Bottom)
    }

    pub fn commit_layer(&mut self, root: &WlSurface) {
        self.summon_to_active_display(root);
        let Some(output) = self.layer_output(root) else {
            return;
        };
        let mut layers = layer_map_for_output(&output);
        let Some(layer) = layers
            .layer_for_surface(root, WindowSurfaceType::TOPLEVEL)
            .cloned()
        else {
            return;
        };
        let wallpaper = layer.layer() == Layer::Background;
        let owner = layer.user_data().get::<Shell>().map_or(
            trusted_binary(Layer::Background, layer.namespace()),
            |shell| shell.0,
        );
        if owner != trusted_binary(layer.layer(), layer.namespace()) {
            layers.unmap_layer(&layer);
            layer.layer_surface().send_close();
            return;
        }
        if layer.cached_state().keyboard_interactivity != KeyboardInteractivity::Exclusive
            && let Some(gave_keys) = layer.user_data().get::<GaveKeys>()
        {
            gave_keys.0.set(false);
        }
        let placement = placement(&layer.cached_state());
        let arranged = layer.user_data().get_or_insert(|| Cell::new(None));
        let moved = arranged.replace(placement) != placement || placement.is_none();
        if moved {
            layers.arrange();
            layer.layer_surface().send_pending_configure();
        }
        drop(layers);
        if moved {
            self.fit_to_work_area();
            self.arrange_expansion();
        }
        self.wallpaper_changed |= wallpaper && !is_on_lock(&layer);
        if wallpaper && !moved {
            return;
        }
        let keyboard = self.seat.get_keyboard().unwrap();
        if let Some(exclusive) = self.exclusive_surface()
            && !self.lock.locked()
            && !keyboard.is_grabbed()
            && keyboard.current_focus() != Some(exclusive.clone())
        {
            self.focus_keys(Some(exclusive), SERIAL_COUNTER.next_serial());
        } else if layer.cached_state().keyboard_interactivity == KeyboardInteractivity::None
            && keyboard.current_focus().as_ref() == Some(layer.wl_surface())
        {
            let serial = SERIAL_COUNTER.next_serial();
            match self.top_window().filter(|_| !self.expansion.open) {
                Some(window) => self.focus_window(&window, serial),
                None => self.clear_focus(serial),
            }
        }
        self.refocus_pointer();
    }
}

impl State {
    pub fn hold_greetings(&mut self, surface: &WlSurface) {
        if self
            .shell_layer(surface)
            .is_none_or(|layer| layer.namespace() != "greetings")
        {
            return;
        }
        let Some(pid) = self.greetings_pid.take() else {
            return;
        };
        self.greetings_held = true;
        self.hold_picture();
        let poll = Timer::from_duration(GREETINGS_POLL);
        if let Err(error) = self.loop_handle.insert_source(poll, move |_, _, state| {
            if !state.greetings_held {
                return TimeoutAction::Drop;
            }
            if unsafe { libc::kill(pid, 0) } == 0 {
                return TimeoutAction::ToDuration(GREETINGS_POLL);
            }
            state.greetings_ended();
            TimeoutAction::Drop
        }) {
            tracing::warn!(%error, "greetings process watch failed");
            self.greetings_ended();
        }
    }

    fn hold_picture(&mut self) {
        self.theme_fade = None;
        self.start_theme_fade(GREETINGS_FADE);
        if let Some(fade) = &mut self.theme_fade {
            fade.hold();
        }
    }

    fn greetings_ended(&mut self) {
        if layer_map_for_output(&self.output).layers().any(is_dock) {
            return self.release_greetings(None);
        }
        self.hold_picture();
        let wait = Timer::from_duration(GREETINGS_DESKTOP_WAIT);
        if let Err(error) = self.loop_handle.insert_source(wait, |_, _, state| {
            state.release_greetings(None);
            TimeoutAction::Drop
        }) {
            tracing::warn!(%error, "greetings desktop wait failed");
            self.release_greetings(None);
        }
    }

    pub fn drawn(&self, root: &WlSurface) -> bool {
        let greetings = self
            .shell_layer(root)
            .is_some_and(|layer| layer.namespace() == "greetings");
        let veiled = |child: &WlSurface| {
            with_states(child, |states| {
                effects::committed(states)
                    .opacity
                    .is_some_and(|opacity| opacity > 0.0)
            })
        };
        frame::shown(root) && (!greetings || get_children(root).iter().any(veiled))
    }

    fn release_greetings(&mut self, awaited: Option<WlSurface>) {
        if !self.greetings_held {
            return;
        }
        self.greetings_held = false;
        self.needs_redraw = true;
        let now = self.start_time.elapsed();
        if let Some(fade) = &mut self.theme_fade {
            fade.release(now, awaited);
        }
    }
}

impl WlrLayerShellHandler for State {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell_state
    }

    fn new_layer_surface(
        &mut self,
        surface: WlrLayerSurface,
        output: Option<WlOutput>,
        layer: Layer,
        namespace: String,
    ) {
        let binary = trusted_binary(layer, &namespace);
        let client = surface.wl_surface().client();
        let trusted = client.is_some_and(|client| sibling::runs_sibling(&client, binary));
        if !trusted {
            surface.send_close();
            return;
        }
        if namespace == "greetings" {
            self.greetings_pid = surface
                .wl_surface()
                .client()
                .and_then(|client| pid_of(&client));
        }
        let surface = LayerSurface::new(surface, namespace);
        if layer != Layer::Background {
            surface.user_data().insert_if_missing(|| Shell(binary));
        }
        let output = output
            .as_ref()
            .and_then(Output::from_resource)
            .filter(|output| self.outputs().any(|known| known == output))
            .unwrap_or_else(|| {
                surface.user_data().insert_if_missing(|| Placed);
                self.output.clone()
            });
        let mut layers = layer_map_for_output(&output);
        let docks: Vec<_> = layers
            .layers()
            .filter(|other| surface.namespace() == "menubar" && is_dock(other))
            .cloned()
            .collect();
        docks.iter().for_each(|dock| layers.unmap_layer(dock));
        let mapped = std::iter::once(&surface)
            .chain(&docks)
            .try_for_each(|surface| layers.map_layer(surface));
        drop(layers);
        match mapped {
            Ok(()) if layer == Layer::Top => self.arrive(&surface),
            Ok(()) => {}
            Err(error) => tracing::warn!(%error, "layer map failed"),
        }
        if is_dock(&surface) || surface.namespace() == "greetings" {
            self.release_greetings(Some(surface.wl_surface().clone()));
        }
    }

    fn new_popup(&mut self, _parent: WlrLayerSurface, popup: PopupSurface) {
        self.unconstrain_popup(&popup);
    }

    fn layer_destroyed(&mut self, surface: WlrLayerSurface) {
        self.needs_redraw = true;
        let layer = self.layer_output(surface.wl_surface()).and_then(|output| {
            let mut layers = layer_map_for_output(&output);
            let layer = layers
                .layer_for_surface(surface.wl_surface(), WindowSurfaceType::TOPLEVEL)
                .cloned()?;
            layers.unmap_layer(&layer);
            Some(layer)
        });
        self.fit_to_work_area();
        if layer.is_some_and(|layer| layer.layer() == Layer::Background && !is_on_lock(&layer)) {
            self.wallpaper_sample = None;
            self.wallpaper_changed = true;
        }
        let keyboard = self.seat.get_keyboard().unwrap();
        if keyboard.current_focus().as_ref() == Some(surface.wl_surface()) {
            self.focus_top_window(SERIAL_COUNTER.next_serial());
        }
    }
}

#[cfg(test)]
mod span_tests {
    use super::*;

    #[test]
    fn windows_span_the_bar_only_when_they_touch_it_and_leave_no_gap() {
        let frame = |x, y, w| Rectangle::new((x, y).into(), (w, 500).into());
        let spans = |frames: &[_]| span_the_top(|| frames.iter().copied(), frame(0, 30, 1280));
        assert!(spans(&[frame(640, 30, 640), frame(0, 30, 640)]));
        assert!(spans(&[frame(0, 30, 1280)]));
        assert!(!spans(&[frame(0, 30, 640)]));
        assert!(!spans(&[frame(0, 30, 630), frame(640, 30, 640)]));
        assert!(!spans(&[frame(0, 31, 1280)]));
        assert!(!spans(&[]));
    }
}
