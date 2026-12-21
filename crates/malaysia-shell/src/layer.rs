use std::cell::RefCell;

use bk::extension::{
    AppInstance, Connected, Extension, ExtensionHooks, ExtensionRole, InstanceRole, Runtime,
    SurfaceRole,
};
use bk::platform::RunError;
use freya_core::integration::AppComponent;
use freya_core::prelude::State;
use limitless::client::arrange::limitless_arrange_v1::limitless_arrange_v1::LimitlessArrangeV1;
use limitless::client::effects::limitless_effects_v1::limitless_effects_v1::LimitlessEffectsV1;
use limitless::client::effects::limitless_effects_v1::limitless_glass_effect_v1::{
    LimitlessGlassEffectV1, Style,
};
use limitless::client::effects::limitless_effects_v1::limitless_visual_effect_v1::LimitlessVisualEffectV1;
use limitless::client::expansion::limitless_expansion_v1::limitless_expansion_v1::{
    self, LimitlessExpansionV1,
};
use limitless::client::focus::limitless_focus_v1::limitless_focus_manager_v1::LimitlessFocusManagerV1;
use wayland_client::globals::GlobalList;
use wayland_client::protocol::wl_compositor::{self, WlCompositor};
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_region::{self, WlRegion};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols::xdg::shell::client::xdg_popup::XdgPopup;
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{self, ZwlrLayerShellV1};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};

use crate::menubar::{GtkAddress, MenuAddress};
use crate::toplevels::Toplevel;

pub struct Shell;

#[derive(Clone, Copy)]
pub struct Followed {
    pub menu: State<MenuAddress>,
    pub gtk: State<GtkAddress>,
    pub pid: State<u32>,
    pub toplevels: State<Vec<Toplevel>>,
    pub over_full_screen: State<bool>,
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
    pub arrange: Option<LimitlessArrangeV1>,
    pub expansion: Option<LimitlessExpansionV1>,
    layer: ZwlrLayerSurfaceV1,
    pub surface: WlSurface,
    plate: Option<(LimitlessVisualEffectV1, u32, u32)>,
    glass: Option<LimitlessGlassEffectV1>,
    no_input: WlRegion,
    input: WlRegion,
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

    pub fn place(&self, anchor: Anchor, (width, height): (u32, u32), exclusive: (i32, Anchor)) {
        self.layer.set_anchor(anchor);
        self.layer.set_size(width, height);
        self.layer.set_exclusive_zone(exclusive.0);
        if self.layer.version() >= 5 {
            self.layer.set_exclusive_edge(exclusive.1);
        }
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
        if let Some(glass) = &self.glass {
            let edges = rects.iter().flatten().flat_map(|edge| edge.to_ne_bytes());
            glass.set_shape(radius, edges.collect());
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

    pub fn show(&self, shown: bool) {
        let keyboard = match shown {
            true => KeyboardInteractivity::Exclusive,
            false => KeyboardInteractivity::None,
        };
        self.layer.set_keyboard_interactivity(keyboard);
        self.surface
            .set_input_region((!shown).then_some(&self.no_input));
        self.surface.commit();
    }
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
    let (conn, event_queue, mut rt, opener) = connect(strip, hooks)?;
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
        .bind(&qh, 1..=1, Shell)
        .map_err(|_| RunError::MissingGlobal("zwlr_foreign_toplevel_manager_v1"))?;
    let followed = Followed {
        menu: State::create_global(MenuAddress::default()),
        gtk: State::create_global(GtkAddress::default()),
        pid: State::create_global(0),
        toplevels: State::create_global(Vec::new()),
        over_full_screen: State::create_global(false),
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
        if let Ok(focus) = globals.bind::<LimitlessFocusManagerV1, _, _>(qh, 7..=7, ()) {
            focus.get_focus_surface(&surface, qh, Shell);
        }
        let plate = strip.plate.and_then(|(radius, height)| {
            let effects: LimitlessEffectsV1 = globals.bind(qh, 1..=4, ()).ok()?;
            Some((
                effects.create_visual_effect(&surface, qh, ()),
                radius,
                height,
            ))
        });
        let glass = strip.glass.then(|| {
            let effects: LimitlessEffectsV1 = globals.bind(qh, 7..=7, ()).ok()?;
            let glass = effects.create_glass_effect(&surface, qh, ());
            glass.set_style(Style::Regular);
            glass.set_mask(1);
            Some(glass)
        });
        let no_input = self.compositor.create_region(qh, Shell);
        let input = self.compositor.create_region(qh, Shell);
        let handle = StripHandle {
            seat: self.seat.clone(),
            arrange: globals.bind(qh, 1..=1, Shell).ok(),
            expansion: globals.bind(qh, 2..=3, Shell).ok(),
            layer: layer.clone(),
            surface: surface.clone(),
            plate,
            glass: glass.flatten(),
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

#[derive(Debug)]
struct LayerRole {
    layer: ZwlrLayerSurfaceV1,
    surface: WlSurface,
    no_input: WlRegion,
    input: WlRegion,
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
}

impl Dispatch<LimitlessExpansionV1, Shell> for Runtime {
    fn event(
        _: &mut Self,
        _: &LimitlessExpansionV1,
        _: limitless_expansion_v1::Event,
        _: &Shell,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlCompositor, Shell> for Runtime {
    fn event(
        _: &mut Self,
        _: &WlCompositor,
        _: wl_compositor::Event,
        _: &Shell,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlRegion, Shell> for Runtime {
    fn event(
        _: &mut Self,
        _: &WlRegion,
        _: wl_region::Event,
        _: &Shell,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrLayerShellV1, Shell> for Runtime {
    fn event(
        _: &mut Self,
        _: &ZwlrLayerShellV1,
        _: zwlr_layer_shell_v1::Event,
        _: &Shell,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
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
