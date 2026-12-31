use std::cell::RefCell;
use std::io::Write;
use std::os::fd::AsFd;
use std::rc::Rc;

use bk::extension::{
    AppInstance, Connected, Extension, ExtensionHooks, ExtensionRole, InstanceRole, Runtime,
    SurfaceRole,
};
use bk::platform::RunError;
use config::{Dock, Orientation};
use ctdesign::MENUBAR_HEIGHT;
use design::{DOCK_EDGE_GAP, DOCK_HEIGHT, DOCK_ICON};
use freya_core::integration::AppComponent;
use freya_core::prelude::State;
use limitless::client::arrange::limitless_arrange_v1::limitless_arrange_v1::LimitlessArrangeV1;
use limitless::client::effects::limitless_effects_v1::limitless_effects_v1::LimitlessEffectsV1;
use limitless::client::effects::limitless_effects_v1::limitless_glass_effect_v1::{
    LimitlessGlassEffectV1, Style,
};
use limitless::client::effects::limitless_effects_v1::limitless_visual_effect_v1::{
    BlendingMode, LimitlessVisualEffectV1, Material,
};
use limitless::client::expansion::limitless_expansion_v1::limitless_expansion_v1::{
    self, LimitlessExpansionV1,
};
use limitless::client::focus::limitless_focus_v1::limitless_focus_manager_v1::LimitlessFocusManagerV1;
use limitless::client::focus::limitless_focus_v1::limitless_focus_surface_v1::LimitlessFocusSurfaceV1;
use torin::prelude::Area;
use wayland_client::backend::ObjectId;
use wayland_client::globals::GlobalList;
use wayland_client::protocol::wl_buffer::{self, WlBuffer};
use wayland_client::protocol::wl_compositor::{self, WlCompositor};
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_region::{self, WlRegion};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm::{self, WlShm};
use wayland_client::protocol::wl_shm_pool::{self, WlShmPool};
use wayland_client::protocol::wl_subcompositor::{self, WlSubcompositor};
use wayland_client::protocol::wl_subsurface::{self, WlSubsurface};
use wayland_client::protocol::wl_surface::{self, WlSurface};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{
    self, ExtIdleNotificationV1,
};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::{
    self, ExtIdleNotifierV1,
};
use wayland_protocols::wp::viewporter::client::wp_viewport::{self, WpViewport};
use wayland_protocols::wp::viewporter::client::wp_viewporter::{self, WpViewporter};
use wayland_protocols::xdg::shell::client::xdg_popup::XdgPopup;
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{self, ZwlrLayerShellV1};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};

use crate::shared::base::toplevels::{GtkAddress, MenuAddress, Toplevel};

const IDLE_MS: u32 = 120_000;
pub const FOLDED: (u32, u32) = (1, 1);

pub struct Shell;

#[derive(Clone, Copy)]
pub struct Followed {
    pub menu: State<MenuAddress>,
    pub gtk: State<GtkAddress>,
    pub pid: State<u32>,
    pub toplevels: State<Vec<Toplevel>>,
    pub idle: State<bool>,
}

pub struct Strip {
    pub namespace: &'static str,
    pub layer: zwlr_layer_shell_v1::Layer,
    pub anchor: Anchor,
    pub size: (u32, u32),
    pub exclusive_zone: i32,
    pub keyboard: KeyboardInteractivity,
    pub plate: Option<(u32, u32)>,
    pub glass: bool,
}

#[derive(Clone, PartialEq)]
pub struct StripHandle {
    pub seat: WlSeat,
    pub display: String,
    pub arrange: Option<LimitlessArrangeV1>,
    pub expansion: Option<LimitlessExpansionV1>,
    pub toplevels: State<Vec<Toplevel>>,
    pub over_full_screen: State<bool>,
    pub over_windows: State<bool>,
    layer: ZwlrLayerSurfaceV1,
    pub surface: WlSurface,
    plate: Option<(LimitlessVisualEffectV1, u32, u32)>,
    glass: Option<LimitlessGlassEffectV1>,
    under: Option<Under>,
    paper: Option<Under>,
    back: Option<Back>,
    no_input: WlRegion,
    input: WlRegion,
}

pub(crate) const GLASS_OUTLINE_ROOM: i32 = 2;

#[derive(Clone)]
pub(crate) struct Under {
    surface: WlSurface,
    subsurface: WlSubsurface,
    viewport: WpViewport,
    effect: UnderEffect,
    shm: WlShm,
    queue: QueueHandle<Runtime>,
    clear: WlBuffer,
    shown: Rc<RefCell<Option<WlBuffer>>>,
}

#[derive(Clone)]
enum UnderEffect {
    Glass(LimitlessGlassEffectV1),
    Window(LimitlessVisualEffectV1),
}

impl UnderEffect {
    fn set_shape(&self, radius: u32, rects: Vec<u8>) {
        match self {
            UnderEffect::Glass(glass) => glass.set_shape(radius, rects),
            UnderEffect::Window(window) => window.set_shape(radius, rects),
        }
    }
}

#[derive(Clone, PartialEq)]
struct Back {
    surface: WlSurface,
    subsurface: WlSubsurface,
    viewport: WpViewport,
    effect: LimitlessVisualEffectV1,
}

impl PartialEq for Under {
    fn eq(&self, other: &Self) -> bool {
        self.surface == other.surface
    }
}

impl Under {
    pub(crate) fn glass(&self, shapes: &[([i32; 4], u32)]) {
        let reach = |axis: usize| {
            shapes
                .iter()
                .map(|(rect, _)| rect[axis] + rect[axis + 2] + GLASS_OUTLINE_ROOM)
                .max()
                .unwrap_or(1)
                .max(1)
        };
        self.subsurface.set_position(0, 0);
        self.surface.attach(Some(&self.clear), 0, 0);
        self.viewport.set_destination(reach(0), reach(1));
        let edges = shapes.iter().flat_map(|(rect, _)| rect);
        let edges = edges.flat_map(|edge| edge.to_ne_bytes()).collect();
        self.effect.set_shape(0, edges);
        if let UnderEffect::Glass(glass) = &self.effect {
            let radii = shapes.iter().flat_map(|(_, radius)| radius.to_ne_bytes());
            glass.set_radii(radii.collect());
        }
    }

    pub(crate) fn commit(&self) {
        self.surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
        self.surface.commit();
    }
}

fn shm_buffer(
    shm: &WlShm,
    queue: &QueueHandle<Runtime>,
    pixels: &[u8],
    (width, height): (u32, u32),
) -> Option<WlBuffer> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, Into::into);
    let path = dir.join(format!("malaysia-shell-under-{}", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .ok()?;
    let _ = std::fs::remove_file(&path);
    file.write_all(pixels).ok()?;
    let pool = shm.create_pool(file.as_fd(), pixels.len() as i32, queue, Shell);
    let buffer = pool.create_buffer(
        0,
        width as i32,
        height as i32,
        width as i32 * 4,
        wl_shm::Format::Argb8888,
        queue,
        Shell,
    );
    pool.destroy();
    Some(buffer)
}

impl StripHandle {
    pub fn resize(&self, (width, height): (u32, u32)) {
        self.layer.set_size(width, height);
        if let Some((plate, radius, plate_height)) = &self.plate {
            let rect = [0, 0, width as i32, *plate_height as i32];
            plate.set_shape(
                *radius,
                rect.iter().flat_map(|edge| edge.to_ne_bytes()).collect(),
            );
        }
        self.surface.commit();
    }

    pub fn move_to(&self, layer: zwlr_layer_shell_v1::Layer) {
        self.layer.set_layer(layer);
    }

    pub fn place(&self, anchor: Anchor, (width, height): (u32, u32), exclusive: (i32, Anchor)) {
        self.layer.set_anchor(anchor);
        self.layer.set_size(width, height);
        self.layer.set_exclusive_zone(exclusive.0);
        if self.layer.version() >= 5 {
            self.layer.set_exclusive_edge(exclusive.1);
        }
    }

    pub fn cover_screen(&self, covered: bool) {
        let (anchor, size) = match covered {
            true => (Anchor::all(), (0, 0)),
            false => (Anchor::Top | Anchor::Left, FOLDED),
        };
        self.layer.set_anchor(anchor);
        self.layer.set_size(size.0, size.1);
    }

    pub fn cover_dock(&self, covered: bool) {
        let ([left, right, _], top) = match covered {
            true => (dock_edges(), MENUBAR_HEIGHT),
            false => ([0.0; 3], 0),
        };
        self.layer.set_exclusive_zone(-i32::from(covered));
        self.layer.set_margin(top, right as i32, 0, left as i32);
    }

    pub fn shape(&self, radius: u32, plate: [i32; 4], marks: &[[i32; 4]], input: [i32; 4]) {
        if let Some((effect, ..)) = &self.plate {
            let rects = std::iter::once(&plate).chain(marks).flatten();
            effect.set_shape(radius, rects.flat_map(|edge| edge.to_ne_bytes()).collect());
        }
        let [x, y, width, height] = input;
        self.input.subtract(0, 0, i32::MAX, i32::MAX);
        self.input.add(x, y, width, height);
        self.surface.set_input_region(Some(&self.input));
        self.surface.commit();
    }

    pub fn input(&self, rects: &[[i32; 4]]) {
        self.input.subtract(0, 0, i32::MAX, i32::MAX);
        for [x, y, width, height] in rects {
            self.input.add(*x, *y, *width, *height);
        }
        self.surface.set_input_region(Some(&self.input));
        self.surface.commit();
    }

    pub fn plate(&self, radius: u32, rects: &[[i32; 4]], opacity: f32) {
        if let Some((plate, ..)) = &self.plate {
            let edges = rects.iter().flatten().flat_map(|edge| edge.to_ne_bytes());
            plate.set_shape(radius, edges.collect());
            plate.set_opacity(f64::from(opacity));
        }
    }

    pub fn glass(&self, radius: u32, rects: &[[i32; 4]]) {
        self.main_glass(true, -1.0, radius, rects);
    }

    pub fn tinted_glass(&self, tint: f32, shapes: &[([i32; 4], u32)]) {
        let rects: Vec<[i32; 4]> = shapes.iter().map(|(rect, _)| *rect).collect();
        self.main_glass(false, tint, 0, &rects);
        if let Some(glass) = &self.glass {
            let radii = shapes.iter().flat_map(|(_, radius)| radius.to_ne_bytes());
            glass.set_radii(radii.collect());
        }
    }

    pub fn glass_clips(&self, clips: &[[i32; 4]]) {
        if let Some(glass) = &self.glass {
            let edges = clips.iter().flatten().flat_map(|edge| edge.to_ne_bytes());
            glass.set_clips(edges.collect());
        }
    }

    pub fn glass_styles(&self, styles: impl Iterator<Item = Style>) {
        if let Some(glass) = self.glass.as_ref().filter(|glass| glass.version() >= 9) {
            glass.set_styles(
                styles
                    .flat_map(|style| u32::from(style).to_ne_bytes())
                    .collect(),
            );
        }
    }

    fn main_glass(&self, masked: bool, tint: f32, radius: u32, rects: &[[i32; 4]]) {
        if let Some(glass) = &self.glass {
            glass.set_style(match masked {
                true => Style::Clear,
                false => Style::Regular,
            });
            glass.set_mask(u32::from(masked));
            if glass.version() >= 8 {
                glass.set_tint(f64::from(tint));
            }
            let edges = rects.iter().flatten().flat_map(|edge| edge.to_ne_bytes());
            glass.set_shape(radius, edges.collect());
        }
    }

    pub(crate) fn masked_glass(&self) -> Option<(LimitlessGlassEffectV1, Under)> {
        let glass = self.glass.clone()?;
        glass.set_style(Style::Regular);
        glass.set_mask(1);
        Some((glass, self.under.clone()?))
    }

    pub fn glass_under(&self, radius: u32, rects: &[[i32; 4]]) {
        let Some(under) = &self.under else {
            return;
        };
        let shapes: Vec<_> = rects.iter().map(|rect| (*rect, radius)).collect();
        under.glass(&shapes);
        self.show_under(under, None);
    }

    pub fn image_under(&self, at: [i32; 4], pixels: &[u8], size: (u32, u32)) {
        if let Some(under) = &self.under {
            self.image_on(under, at, pixels, size, (0, Vec::new()));
        }
    }

    pub fn paper(&self, at: [i32; 4], pixels: &[u8], size: (u32, u32), radius: u32) {
        if let Some(paper) = &self.paper {
            let edges = [0, 0, at[2], at[3]].into_iter().flat_map(i32::to_ne_bytes);
            self.image_on(paper, at, pixels, size, (radius, edges.collect()));
        }
    }

    pub fn no_paper(&self) {
        if let Some(paper) = &self.paper {
            paper.surface.attach(None, 0, 0);
            self.show_under(paper, None);
        }
    }

    fn image_on(
        &self,
        under: &Under,
        [x, y, width, height]: [i32; 4],
        pixels: &[u8],
        size: (u32, u32),
        (radius, edges): (u32, Vec<u8>),
    ) {
        let Some(buffer) = shm_buffer(&under.shm, &under.queue, pixels, size) else {
            return;
        };
        under.subsurface.set_position(x, y);
        under.surface.attach(Some(&buffer), 0, 0);
        under.viewport.set_destination(width.max(1), height.max(1));
        under.effect.set_shape(radius, edges);
        self.show_under(under, Some(buffer));
    }

    pub fn raise_backdrop(&self) {
        if let Some(back) = &self.back {
            back.subsurface.place_below(&self.surface);
            self.surface.commit();
        }
    }

    pub fn backdrop(&self, rects: &[[i32; 4]], radius: u32, opacity: f32) {
        let Some(back) = &self.back else {
            return;
        };
        let far = |start: usize| rects.iter().map(move |rect| rect[start] + rect[start + 2]);
        let [width, height] = [0, 1].map(|start| far(start).max().unwrap_or_default().max(1));
        back.viewport.set_destination(width, height);
        let edges = rects.iter().flatten().flat_map(|edge| edge.to_ne_bytes());
        back.effect.set_shape(radius, edges.collect());
        back.effect.set_opacity(f64::from(opacity));
        back.surface.commit();
        self.surface.commit();
    }

    fn show_under(&self, under: &Under, buffer: Option<WlBuffer>) {
        under.commit();
        self.surface.commit();
        if let Some(old) = under.shown.replace(buffer) {
            old.destroy();
        }
    }

    pub fn take_keys(&self, wanted: bool) {
        let keyboard = match wanted {
            true => KeyboardInteractivity::Exclusive,
            false => KeyboardInteractivity::None,
        };
        self.layer.set_keyboard_interactivity(keyboard);
        self.surface.commit();
    }

    pub fn give_back_keys(&self) {
        self.take_keys(false);
        self.layer
            .set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
        self.surface.commit();
    }

    pub fn show(&self, shown: bool) {
        self.surface
            .set_input_region((!shown).then_some(&self.no_input));
        self.take_keys(shown);
    }
}

pub fn covered_screen(area: Area) -> Option<(f32, f32)> {
    let size = (area.width(), area.height());
    (size.0 > FOLDED.0 as f32 && size.1 > FOLDED.1 as f32).then_some(size)
}

pub const NO_HOOKS: ExtensionHooks = ExtensionHooks {
    provide_contexts: |_, _| {},
    new_seat: |_, _| {},
    new_output: |_, _, _| {},
    poll: |_| {},
    kit_event: |_, _, _| {},
};

pub fn run(
    strip: Strip,
    app: impl FnOnce(Followed, StripHandle) -> AppComponent,
) -> Result<(), RunError> {
    let (conn, event_queue, mut rt, opener) = connect(strip, NO_HOOKS)?;
    let qh = rt.qh.clone();
    opener.open(&mut rt, &qh, None, app)?;
    rt.run(conn, event_queue, |_, _| {})
}

pub fn run_on_every_output(
    strip: Strip,
    app: impl Fn(Followed, StripHandle) -> AppComponent + 'static,
) -> Result<(), RunError> {
    let hooks = ExtensionHooks {
        new_output: |rt, qh, output| open_on(rt, qh, output),
        ..NO_HOOKS
    };
    let (conn, mut event_queue, mut rt, opener) = connect(strip, hooks)?;
    event_queue
        .roundtrip(&mut rt)
        .map_err(std::io::Error::other)?;
    let qh = rt.qh.clone();
    let outputs: Vec<WlOutput> = rt.output.outputs().collect();
    EVERY_OUTPUT.with(|every| *every.borrow_mut() = Some((opener, Box::new(app))));
    for output in outputs {
        open_on(&mut rt, &qh, &output);
    }
    rt.run(conn, event_queue, |_, _| {})
}

type EveryOutput = (Opener, Box<dyn Fn(Followed, StripHandle) -> AppComponent>);

thread_local! {
    static EVERY_OUTPUT: RefCell<Option<EveryOutput>> = const { RefCell::new(None) };
}

fn open_on(rt: &mut Runtime, qh: &QueueHandle<Runtime>, output: &WlOutput) {
    let open = rt
        .surfaces
        .iter()
        .any(|window| window.output == Some(output.id()));
    if open {
        return;
    }
    EVERY_OUTPUT.with(|every| {
        if let Some((opener, app)) = every.borrow().as_ref()
            && let Err(error) = opener.open(rt, qh, Some(output), app)
        {
            eprintln!("no {} on a display: {error}", opener.strip.namespace);
        }
    });
}

struct Opener {
    strip: Strip,
    globals: GlobalList,
    compositor: WlCompositor,
    layer_shell: ZwlrLayerShellV1,
    seat: WlSeat,
    followed: Followed,
}

fn connect(
    strip: Strip,
    hooks: ExtensionHooks,
) -> Result<(Connection, EventQueue<Runtime>, Runtime, Opener), RunError> {
    let Connected {
        conn,
        event_queue,
        runtime: mut rt,
        globals,
    } = Runtime::connect()?;
    let qh = rt.qh.clone();
    let layer_shell: ZwlrLayerShellV1 = globals
        .bind(&qh, 1..=5, Shell)
        .map_err(|_| RunError::MissingGlobal("zwlr_layer_shell_v1"))?;
    let compositor: WlCompositor = globals
        .bind(&qh, 1..=5, Shell)
        .map_err(|_| RunError::MissingGlobal("wl_compositor"))?;
    let seat = rt
        .seat_handle
        .clone()
        .ok_or(RunError::MissingGlobal("wl_seat"))?;
    let _toplevels: ZwlrForeignToplevelManagerV1 = globals
        .bind(&qh, 1..=2, Shell)
        .map_err(|_| RunError::MissingGlobal("zwlr_foreign_toplevel_manager_v1"))?;
    if let Ok(notifier) = globals.bind::<ExtIdleNotifierV1, _, _>(&qh, 1..=1, Shell) {
        notifier.get_idle_notification(IDLE_MS, &seat, &qh, Shell);
    }
    let followed = Followed {
        menu: State::create_global(MenuAddress::default()),
        gtk: State::create_global(GtkAddress::default()),
        pid: State::create_global(0),
        toplevels: State::create_global(Vec::new()),
        idle: State::create_global(false),
    };
    rt.extension = Some(Extension {
        state: Box::new(followed),
        hooks,
    });
    let opener = Opener {
        strip,
        globals,
        compositor,
        layer_shell,
        seat,
        followed,
    };
    Ok((conn, event_queue, rt, opener))
}

impl Opener {
    fn open(
        &self,
        rt: &mut Runtime,
        qh: &QueueHandle<Runtime>,
        output: Option<&WlOutput>,
        app: impl FnOnce(Followed, StripHandle) -> AppComponent,
    ) -> Result<(), RunError> {
        let (strip, globals) = (&self.strip, &self.globals);
        let surface = rt.compositor.create_surface(qh);
        let layer = self.layer_shell.get_layer_surface(
            &surface,
            output,
            strip.layer,
            strip.namespace.to_owned(),
            qh,
            Shell,
        );
        layer.set_anchor(strip.anchor);
        layer.set_size(strip.size.0, strip.size.1);
        layer.set_exclusive_zone(strip.exclusive_zone);
        layer.set_keyboard_interactivity(strip.keyboard);
        let focus = globals
            .bind::<LimitlessFocusManagerV1, _, _>(qh, 11..=11, ())
            .ok()
            .map(|focus| focus.get_focus_surface(&surface, qh, Shell));
        let over = (State::create_global(false), State::create_global(false));
        let plate = strip.plate.and_then(|(radius, height)| {
            let effects: LimitlessEffectsV1 = globals.bind(qh, 1..=4, ()).ok()?;
            Some((
                effects.create_visual_effect(&surface, qh, ()),
                radius,
                height,
            ))
        });
        let glass = strip.glass.then(|| {
            let effects: LimitlessEffectsV1 = globals.bind(qh, 7..=9, ()).ok()?;
            let glass = effects.create_glass_effect(&surface, qh, ());
            glass.set_style(Style::Regular);
            glass.set_mask(1);
            Some((glass, effects))
        });
        let (glass, under, paper, back) = match glass.flatten() {
            Some((glass, effects)) => {
                let back = open_back(globals, &self.compositor, &effects, &surface, qh);
                let paper = open_under(globals, &self.compositor, &surface, qh, |paper| {
                    let window = effects.create_visual_effect(paper, qh, ());
                    window.set_material(Material::WindowBackground);
                    UnderEffect::Window(window)
                });
                let under = open_glass_under(globals, &self.compositor, &effects, &surface, qh);
                (Some(glass), under, paper, back)
            }
            None => (None, None, None, None),
        };
        let no_input = self.compositor.create_region(qh, Shell);
        let input = self.compositor.create_region(qh, Shell);
        let handle = StripHandle {
            seat: self.seat.clone(),
            display: output
                .and_then(|output| rt.output.info(output)?.name)
                .unwrap_or_default(),
            arrange: globals.bind(qh, 1..=1, Shell).ok(),
            expansion: globals.bind(qh, 2..=3, Shell).ok(),
            toplevels: self.followed.toplevels,
            over_full_screen: over.0,
            over_windows: over.1,
            layer: layer.clone(),
            surface: surface.clone(),
            plate,
            glass,
            under,
            paper,
            back,
            no_input: no_input.clone(),
            input: input.clone(),
        };
        handle.resize(strip.size);
        let app = AppInstance::new(
            &rt.host(),
            surface.id(),
            app(self.followed, handle),
            1.0,
            strip.size,
            InstanceRole::Surface,
            |_| {},
        );
        let role = LayerRole {
            is_menu_bar: strip.namespace == "menubar",
            focus,
            over,
            layer,
            surface: surface.clone(),
            no_input,
            input,
        };
        let mut window = rt.surface_window(surface, SurfaceRole::Extension(Box::new(role)), app);
        window.output = output.map(Proxy::id);
        rt.surfaces.push(window);
        Ok(())
    }
}

fn open_back(
    globals: &GlobalList,
    compositor: &WlCompositor,
    effects: &LimitlessEffectsV1,
    parent: &WlSurface,
    qh: &QueueHandle<Runtime>,
) -> Option<Back> {
    let subcompositor: WlSubcompositor = globals.bind(qh, 1..=1, Shell).ok()?;
    let viewporter: WpViewporter = globals.bind(qh, 1..=1, Shell).ok()?;
    let shm: WlShm = globals.bind(qh, 1..=1, Shell).ok()?;
    let surface = compositor.create_surface(qh, Shell);
    let subsurface = subcompositor.get_subsurface(&surface, parent, qh, Shell);
    subsurface.place_below(parent);
    subsurface.set_desync();
    let empty = compositor.create_region(qh, Shell);
    surface.set_input_region(Some(&empty));
    empty.destroy();
    let viewport = viewporter.get_viewport(&surface, qh, Shell);
    let effect = effects.create_visual_effect(&surface, qh, ());
    effect.set_material(Material::FullScreenUi);
    effect.set_blending_mode(BlendingMode::BehindWindow);
    effect.set_opacity(0.0);
    let clear = shm_buffer(&shm, qh, &[0; 4], (1, 1))?;
    surface.attach(Some(&clear), 0, 0);
    Some(Back {
        surface,
        subsurface,
        viewport,
        effect,
    })
}

pub(crate) fn open_glass_under(
    globals: &GlobalList,
    compositor: &WlCompositor,
    effects: &LimitlessEffectsV1,
    parent: &WlSurface,
    qh: &QueueHandle<Runtime>,
) -> Option<Under> {
    open_under(globals, compositor, parent, qh, |under| {
        let glass = effects.create_glass_effect(under, qh, ());
        glass.set_style(Style::Regular);
        UnderEffect::Glass(glass)
    })
}

fn open_under(
    globals: &GlobalList,
    compositor: &WlCompositor,
    parent: &WlSurface,
    qh: &QueueHandle<Runtime>,
    effect: impl FnOnce(&WlSurface) -> UnderEffect,
) -> Option<Under> {
    let subcompositor: WlSubcompositor = globals.bind(qh, 1..=1, Shell).ok()?;
    let viewporter: WpViewporter = globals.bind(qh, 1..=1, Shell).ok()?;
    let shm: WlShm = globals.bind(qh, 1..=1, Shell).ok()?;
    let surface = compositor.create_surface(qh, Shell);
    let subsurface = subcompositor.get_subsurface(&surface, parent, qh, Shell);
    subsurface.place_below(parent);
    subsurface.set_desync();
    let empty = compositor.create_region(qh, Shell);
    surface.set_input_region(Some(&empty));
    empty.destroy();
    let viewport = viewporter.get_viewport(&surface, qh, Shell);
    let effect = effect(&surface);
    let clear = shm_buffer(&shm, qh, &[0; 4], (1, 1))?;
    Some(Under {
        surface,
        subsurface,
        viewport,
        effect,
        shm,
        queue: qh.clone(),
        clear,
        shown: Rc::new(RefCell::new(None)),
    })
}

macro_rules! no_shell_events {
    ($(($proxy:ty, $module:ident)),+) => {$(
        impl Dispatch<$proxy, Shell> for Runtime {
            fn event(
                _: &mut Self,
                _: &$proxy,
                _: $module::Event,
                _: &Shell,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    )+};
}

no_shell_events!(
    (WlSubcompositor, wl_subcompositor),
    (WlSubsurface, wl_subsurface),
    (WpViewporter, wp_viewporter),
    (WpViewport, wp_viewport),
    (WlShm, wl_shm),
    (WlShmPool, wl_shm_pool),
    (WlBuffer, wl_buffer),
    (WlSurface, wl_surface),
    (LimitlessExpansionV1, limitless_expansion_v1),
    (WlCompositor, wl_compositor),
    (WlRegion, wl_region),
    (ExtIdleNotifierV1, ext_idle_notifier_v1),
    (ZwlrLayerShellV1, zwlr_layer_shell_v1)
);

struct LayerRole {
    is_menu_bar: bool,
    focus: Option<LimitlessFocusSurfaceV1>,
    over: (State<bool>, State<bool>),
    layer: ZwlrLayerSurfaceV1,
    surface: WlSurface,
    no_input: WlRegion,
    input: WlRegion,
}

impl std::fmt::Debug for LayerRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LayerRole")
            .field("layer", &self.layer)
            .finish_non_exhaustive()
    }
}

fn followed_role<'r>(rt: &'r Runtime, focus: &LimitlessFocusSurfaceV1) -> Option<&'r LayerRole> {
    rt.surfaces.iter().find_map(|window| {
        let role = window.role.as_extension_role::<LayerRole>()?;
        (role.focus.as_ref() == Some(focus)).then_some(role)
    })
}

pub fn bar_over(
    rt: &Runtime,
    focus: &LimitlessFocusSurfaceV1,
) -> Option<(State<bool>, State<bool>)> {
    followed_role(rt, focus).map(|role| role.over)
}

pub fn followed_surface(rt: &Runtime, focus: &LimitlessFocusSurfaceV1) -> Option<ObjectId> {
    followed_role(rt, focus).map(|role| role.surface.id())
}

impl Drop for LayerRole {
    fn drop(&mut self) {
        self.layer.destroy();
        self.no_input.destroy();
        self.input.destroy();
        self.surface.destroy();
    }
}

impl ExtensionRole for LayerRole {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn parent_popup(&self, popup: &XdgPopup) -> bool {
        self.layer.get_popup(popup);
        true
    }

    fn keeps_popups_on_click(&self) -> bool {
        self.is_menu_bar
    }
}

impl Dispatch<ExtIdleNotificationV1, Shell> for Runtime {
    fn event(
        rt: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &Shell,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let Some(followed) = rt.extension_mut::<Followed>() {
            let mut idle = followed.idle;
            *idle.write() = matches!(event, ext_idle_notification_v1::Event::Idled);
            rt.ping.ping();
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, Shell> for Runtime {
    fn event(
        rt: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &Shell,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                layer.ack_configure(serial);
                let Some(window) = rt.surfaces.iter_mut().find(|window| {
                    window
                        .role
                        .as_extension_role::<LayerRole>()
                        .is_some_and(|role| role.layer == *layer)
                }) else {
                    return;
                };
                let scale = window.scale;
                window.configure((width, height), scale);
                window.needs_redraw = true;
                window.draw_after_configure(&rt.compositor, qh);
            }
            zwlr_layer_surface_v1::Event::Closed => {
                rt.needs_exit |= rt.surfaces.iter().any(|window| {
                    window.output.is_none()
                        && window
                            .role
                            .as_extension_role::<LayerRole>()
                            .is_some_and(|role| role.layer == *layer)
                });
            }
            _ => {}
        }
    }
}

pub fn dock_edges() -> [f32; 3] {
    let dock = Dock::load();
    let reach = match dock.autohide {
        true => 0.0,
        false => DOCK_EDGE_GAP + DOCK_HEIGHT * dock.tilesize / DOCK_ICON,
    };
    match dock.orientation {
        Orientation::Left => [reach, 0.0, 0.0],
        Orientation::Right => [0.0, reach, 0.0],
        Orientation::Bottom => [0.0, 0.0, reach],
    }
}
