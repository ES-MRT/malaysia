mod agent;
mod assisted_keys;
mod backend;
mod capture;
mod capture_bus;
mod clamshell;
mod compose;
mod config;
mod cursor;
mod dictation;
mod display_filter;
mod displays;
mod dock;
mod effects;
mod frames;
mod game;
mod handlers;
mod idle;
mod input;
mod keyboard_light;
mod keys;
mod layers;
mod lock;
mod logind;
mod localize {
    ctappearance::localize!();
}
mod mouse_buttons;
mod mouse_feed;
mod mouse_hardware;
mod mouse_keys;
mod nap;
mod open_files;
mod pacing;
mod pick;
mod pointer_constraints;
mod protocols;
mod raster;
mod screensaver;
mod screenshot;
mod security;
mod shake;
mod shell_call;
mod spaces_bus;
mod spring;
mod state;
mod text_replacements;
mod theme_fade;
mod tools;
mod virtual_keyboard;
mod virtual_pointer;
mod wallpaper;
mod window_buttons;
mod windows;
mod workspaces;
mod xwayland;
mod zoom;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use limitless::server::arrange::limitless_arrange_v1::limitless_arrange_v1::LimitlessArrangeV1;
use limitless::server::backdrop::limitless_backdrop_v1::limitless_backdrop_manager_v1::LimitlessBackdropManagerV1;
use limitless::server::effects::limitless_effects_v1::limitless_effects_v1::LimitlessEffectsV1;
use limitless::server::expansion::limitless_expansion_v1::limitless_expansion_v1::LimitlessExpansionV1;
use limitless::server::focus::limitless_focus_v1::limitless_focus_manager_v1::LimitlessFocusManagerV1;
use limitless::server::style::limitless_window_style_v1::limitless_window_style_v1::LimitlessWindowStyleV1;
use ::config::{Accessibility, Keyboard};
use smithay::backend::drm::DrmNode;
use smithay::backend::egl::EGLDevice;
use smithay::backend::renderer::ImportDma;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::desktop::{PopupManager, Space};
use smithay::input::pointer::CursorImageStatus;
use smithay::input::{SeatState, keyboard::XkbConfig};
use smithay::reexports::calloop::channel;
use smithay::reexports::calloop::signals::{Signal, Signals};
use smithay::reexports::calloop::{EventLoop, Interest, Mode, PostAction, generic::Generic};
use smithay::reexports::wayland_protocols::wp::color_management::v1::server::wp_color_manager_v1::WpColorManagerV1;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::WmCapabilities;
use smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration_manager::Mode as KdeDefaultMode;
use smithay::reexports::wayland_protocols_wlr::foreign_toplevel::v1::server::zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1;
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::{Display, DisplayHandle};
use smithay::utils::{Clock, Monotonic};
use smithay::wayland::commit_timing::CommitTimingManagerState;
use smithay::wayland::compositor::CompositorState;
use smithay::wayland::cursor_shape::CursorShapeManagerState;
use smithay::wayland::presentation::PresentationState;
use smithay::wayland::dmabuf::{DmabufFeedbackBuilder, DmabufState};
use smithay::wayland::fifo::FifoManagerState;
use smithay::wayland::fixes::FixesState;
use smithay::wayland::fractional_scale::FractionalScaleManagerState;
use smithay::wayland::foreign_toplevel_list::ForeignToplevelListState;
use smithay::wayland::image_capture_source::{
    OutputCaptureSourceState, ToplevelCaptureSourceState,
};
use smithay::wayland::image_copy_capture::ImageCopyCaptureState;
use smithay::wayland::output::OutputManagerState;
use smithay::wayland::input_method::InputMethodManagerState;
use smithay::wayland::pointer_constraints::PointerConstraintsState;
use smithay::wayland::pointer_gestures::PointerGesturesState;
use smithay::wayland::relative_pointer::RelativePointerManagerState;
use smithay::wayland::security_context::SecurityContextState;
use smithay::wayland::selection::primary_selection::PrimarySelectionState;
use smithay::wayland::text_input::{TextInputManagerState, TextInputSeat};
use smithay::wayland::virtual_keyboard::VirtualKeyboardManagerState;
use smithay::wayland::virtual_pointer::VirtualPointerManagerState;
use smithay::wayland::selection::data_device::DataDeviceState;
use smithay::wayland::shell::kde::decoration::KdeDecorationState;
use smithay::wayland::shell::wlr_layer::WlrLayerShellState;
use smithay::wayland::shell::xdg::XdgShellState;
use smithay::wayland::shell::xdg::decoration::XdgDecorationState;
use smithay::wayland::shell::xdg::dialog::XdgDialogState;
use smithay::wayland::shm::ShmState;
use smithay::wayland::single_pixel_buffer::SinglePixelBufferState;
use smithay::wayland::socket::ListeningSocketSource;
use smithay::wayland::viewporter::ViewporterState;
use smithay::wayland::xdg_activation::XdgActivationState;
use smithay::wayland::xdg_foreign::XdgForeignState;
use tracing_subscriber::{filter::Targets, fmt, prelude::*};
use wayland_protocols_plasma::appmenu::server::org_kde_kwin_appmenu_manager::OrgKdeKwinAppmenuManager;

use crate::assisted_keys::AssistedKeys;
use crate::backend::drm::Drm;
use crate::backend::winit::Winit;
use crate::cursor::Cursors;
use crate::display_filter::DisplayFilter;
use crate::displays::map_outputs;
use crate::frames::Frames;
use crate::idle::Idle;
use crate::layers::BarReveal;
use crate::lock::Lock;
use crate::mouse_keys::MouseKeys;
use crate::protocols::appmenu::AppmenuManager;
use crate::protocols::arrange::Arrange;
use crate::protocols::backdrop::Backdrop;
use crate::protocols::color::ColorManager;
use crate::protocols::effects::EffectsManager;
use crate::protocols::expansion_toggle::ExpansionToggle;
use crate::protocols::focus::{FocusManager, GlobalMenu};
use crate::protocols::gtk_shell::GtkShell;
use crate::protocols::gtk_shell::generated::gtk_shell1::GtkShell1;
use crate::protocols::toplevels::ToplevelManager;
use crate::protocols::window_style::WindowStyle;
use crate::security::unsandboxed;
use crate::shake::Shake;
use crate::state::{Backend, ClientState, State};
use crate::workspaces::expansion::Expansion;
use crate::zoom::Zoom;

const CLIENTS_END_WITHIN: Duration = Duration::from_millis(500);

fn render_node(renderer: &GlesRenderer) -> Result<DrmNode, String> {
    let device = EGLDevice::device_for_display(renderer.egl_context().display())
        .map_err(|error| error.to_string())?;
    if device.is_software() {
        return Err("the EGL device is software".into());
    }
    device
        .try_get_render_node()
        .map_err(|error| error.to_string())?
        .ok_or("the EGL device has no render node".into())
}

fn dmabuf_feedback(renderer: &GlesRenderer) -> Result<DmabufFeedbackBuilder, String> {
    let node = render_node(renderer)?;
    tracing::info!(%node, "dmabuf feedback on the render node");
    Ok(DmabufFeedbackBuilder::new(
        node.dev_id(),
        renderer.dmabuf_formats(),
    ))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let filter = std::env::var("RUST_LOG")
        .ok()
        .and_then(|directives| {
            directives
                .parse()
                .map_err(|error| eprintln!("invalid RUST_LOG: {error}"))
                .ok()
        })
        .unwrap_or_else(|| Targets::new().with_default(tracing::Level::INFO));
    tracing_subscriber::registry()
        .with(fmt::layer())
        .with(filter)
        .init();
    open_files::raise_limit();
    LazyLock::force(&protocols::sibling::INSTALL_DIR);
    let device = std::env::args_os().nth(1).map(PathBuf::from);
    let nested = std::env::var_os("WAYLAND_DISPLAY").is_some();

    let mut event_loop = EventLoop::<State>::try_new()?;
    let signals = Signals::new(&[
        Signal::SIGTERM,
        Signal::SIGINT,
        Signal::SIGHUP,
        Signal::SIGUSR1,
    ])?;
    let display = Display::<State>::new()?;
    let display_handle = display.handle();
    let loop_handle = event_loop.handle();
    let (mut backend, outputs) = if device.is_none() && nested {
        tracing::info!("winit backend");
        let (winit, outputs) = Winit::init(&display_handle, &loop_handle, event_loop.get_signal())?;
        (Backend::Winit(Box::new(winit)), outputs)
    } else {
        let drm = Drm::init(device, &display_handle, &loop_handle)?;
        let outputs = drm.outputs().cloned().collect();
        (Backend::Drm(Box::new(drm)), outputs)
    };
    let output = outputs[0].clone();

    let socket = ListeningSocketSource::new_auto()?;
    let socket_name = socket.socket_name().to_os_string();
    loop_handle.insert_source(socket, |stream, _, state| {
        let data = Arc::new(ClientState::new(&stream, false));
        if let Err(error) = state.display_handle.insert_client(stream, data) {
            tracing::warn!(%error, "client insert failed");
        }
    })?;
    loop_handle.insert_source(
        Generic::new(display, Interest::READ, Mode::Level),
        |_, display, state| {
            unsafe { display.get_mut().dispatch_clients(state)? };
            Ok(PostAction::Continue)
        },
    )?;
    loop_handle.insert_source(signals, |event, _, state| {
        if event.signal() == Signal::SIGUSR1 {
            return state.toggle_unseen_output();
        }
        tracing::info!(signal = ?event.signal(), "stopping: signal");
        state.loop_signal.stop();
    })?;

    let xwayland = xwayland::start(socket_name.clone())
        .inspect_err(|error| tracing::warn!(%error, "X11 apps are unavailable"));
    tracing::info!(socket = %socket_name.to_string_lossy(), "listening");
    ::config::publish_session_display(
        &socket_name.to_string_lossy(),
        xwayland
            .as_ref()
            .map_or("", |xwayland| xwayland.display.as_str()),
    )
    .unwrap_or_else(|error| tracing::warn!(%error, "malaysia-session cannot go on"));

    let mut seat_state = SeatState::new();
    let mut seat = seat_state.new_wl_seat(&display_handle, "seat0");
    let keyboard = Keyboard::load();
    seat.add_keyboard(
        XkbConfig::default(),
        keyboard.repeat_delay.into(),
        keyboard.repeat_rate.into(),
    )?;
    seat.add_pointer();
    let keys = keys::Keys::new(&display_handle, &keyboard);

    FractionalScaleManagerState::new::<State>(&display_handle);
    OutputManagerState::new_with_xdg_output::<State>(&display_handle);
    ViewporterState::new::<State>(&display_handle);
    CursorShapeManagerState::new::<State>(&display_handle);
    XdgDialogState::new::<State>(&display_handle);
    XdgDecorationState::new::<State>(&display_handle);
    SecurityContextState::new::<State, _>(&display_handle, unsandboxed);
    PointerConstraintsState::new::<State>(&display_handle);
    PointerGesturesState::new::<State>(&display_handle);
    FixesState::new::<State>(&display_handle);
    SinglePixelBufferState::new::<State>(&display_handle);
    RelativePointerManagerState::new::<State>(&display_handle);
    TextInputManagerState::new::<State>(&display_handle);
    InputMethodManagerState::new::<State, _>(&display_handle, unsandboxed);
    VirtualKeyboardManagerState::new::<State, _>(&display_handle, unsandboxed);
    VirtualPointerManagerState::new::<State, _>(&display_handle, unsandboxed);
    display_handle.create_global::<State, LimitlessWindowStyleV1, _>(
        protocols::window_style::VERSION,
        WindowStyle,
    );
    display_handle
        .create_global::<State, LimitlessArrangeV1, _>(protocols::arrange::VERSION, Arrange);
    display_handle.create_global::<State, LimitlessBackdropManagerV1, _>(
        protocols::backdrop::VERSION,
        Backdrop,
    );
    display_handle.create_global::<State, LimitlessExpansionV1, _>(
        protocols::expansion_toggle::VERSION,
        ExpansionToggle,
    );
    display_handle.create_global::<State, LimitlessFocusManagerV1, _>(
        protocols::focus::VERSION,
        FocusManager,
    );
    display_handle
        .create_global::<State, LimitlessEffectsV1, _>(protocols::effects::VERSION, EffectsManager);
    display_handle
        .create_global::<State, WpColorManagerV1, _>(protocols::color::VERSION, ColorManager);
    display_handle.create_global::<State, OrgKdeKwinAppmenuManager, _>(
        protocols::appmenu::VERSION,
        AppmenuManager,
    );
    display_handle.create_global::<State, GtkShell1, _>(protocols::gtk_shell::VERSION, GtkShell);
    display_handle.create_global::<State, ZwlrForeignToplevelManagerV1, _>(
        protocols::toplevels::VERSION,
        ToplevelManager,
    );

    let mut dmabuf_state = DmabufState::new();
    let rendering_feedback = dmabuf_feedback(backend.renderer())
        .and_then(|feedback| feedback.build().map_err(|error| error.to_string()))
        .inspect_err(|reason| tracing::info!(reason, "no dmabuf global, wl_shm only"))
        .ok();
    if let Some(feedback) = &rendering_feedback {
        dmabuf_state.create_global_with_default_feedback::<State>(&display_handle, feedback);
    }
    let capture_dmabufs = rendering_feedback
        .as_ref()
        .and_then(|_| capture::dmabuf_constraints(backend.renderer()));

    PresentationState::new::<State>(&display_handle, Clock::<Monotonic>::new().id() as u32);
    FifoManagerState::new::<State>(&display_handle);
    CommitTimingManagerState::unmanaged::<State>(&display_handle);
    let frames = outputs
        .iter()
        .map(|output| {
            Frames::new(
                output,
                matches!(&backend, Backend::Drm(drm) if drm.variable_refresh(output)),
            )
        })
        .collect();
    let lock = Lock::new(&display_handle, socket_name);
    let idle = Idle::new(&display_handle, loop_handle.clone());
    let accessibility = Accessibility::load();
    let mut state = State {
        compositor_state: CompositorState::new::<State>(&display_handle),
        xdg_shell_state: XdgShellState::new_with_capabilities::<State>(
            &display_handle,
            [
                WmCapabilities::Fullscreen,
                WmCapabilities::Maximize,
                WmCapabilities::Minimize,
            ],
        ),
        kde_decoration_state: KdeDecorationState::new::<State>(
            &display_handle,
            KdeDefaultMode::Server,
        ),
        layer_shell_state: WlrLayerShellState::new_with_filter::<State, _>(
            &display_handle,
            unsandboxed,
        ),
        shm_state: ShmState::new::<State>(&display_handle, []),
        dmabuf_state,
        rendering_feedback,
        capture_dmabufs,
        output_capture_source_state: OutputCaptureSourceState::new_with_filter::<State, _>(
            &display_handle,
            unsandboxed,
        ),
        toplevel_capture_source_state: ToplevelCaptureSourceState::new_with_filter::<State, _>(
            &display_handle,
            unsandboxed,
        ),
        foreign_toplevel_list_state: ForeignToplevelListState::new_with_filter::<State>(
            &display_handle,
            unsandboxed,
        ),
        offered_window: None,
        image_copy_capture_state: ImageCopyCaptureState::new_with_filter::<State, _>(
            &display_handle,
            unsandboxed,
        ),
        captures: Vec::new(),
        readbacks: Vec::new(),
        shots: Vec::new(),
        capture_bus: None,
        spaces: Default::default(),
        portal_shot: None,
        selection: None,
        data_device_state: DataDeviceState::new::<State>(&display_handle),
        primary_selection_state: PrimarySelectionState::new::<State>(&display_handle),
        virtual_keymap: None,
        syncobj_state: match &backend {
            Backend::Drm(drm) => drm.syncobj_state(&display_handle),
            Backend::Winit(_) => None,
        },
        xdg_activation_state: XdgActivationState::new::<State>(&display_handle),
        xdg_foreign_state: XdgForeignState::new::<State>(&display_handle),
        seat_state,
        seat,
        display_handle,
        loop_handle,
        loop_signal: event_loop.get_signal(),
        start_time: Instant::now(),
        backend,
        output,
        desktops: vec![Space::default()],
        hidden_panels: Vec::new(),
        by_surface: HashMap::new(),
        swipe: None,
        growth: Vec::new(),
        last_press: None,
        app_double_clicked: false,
        expansion: Expansion::new(::config::Expansion::load().domains.into()),
        popups: PopupManager::default(),
        needs_redraw: true,
        popovers_unsettled: false,
        pointer_press: None,
        popup_return_focus: None,
        frames,
        suppressed_keys: Vec::new(),
        app_switcher: Default::default(),
        cursor_status: CursorImageStatus::default_named(),
        cursors: Cursors::new(&accessibility),
        shake: Shake::new(
            accessibility.shake_to_locate,
            f64::from(accessibility.pointer_size),
        ),
        dnd_icon: None,
        frame_elements: Vec::new(),
        pacing: Default::default(),
        closing: Vec::new(),
        theme_fade: None,
        display_filter: DisplayFilter::new(&accessibility),
        zoom: Zoom::new(&accessibility),
        assisted_keys: AssistedKeys::new(&accessibility),
        game: crate::game::Game::load(),
        mouse_keys: MouseKeys::new(&accessibility),
        look: None,
        popups_fading_until: Duration::ZERO,
        wallpaper_sample: None,
        wallpaper_reading: Default::default(),
        wallpaper_changed: false,
        greetings_pid: None,
        greetings_held: false,
        shown_desktop: None,
        windows_tinted: false,
        button_layout: Default::default(),
        global_menu: GlobalMenu::default(),
        toplevel_followers: Vec::new(),
        asking_attention: Vec::new(),
        toplevels_changed: false,
        backdrop_followers: Vec::new(),
        backdrop_pictures: Vec::new(),
        minimized: Vec::new(),
        hidden: Vec::new(),
        dock: ::config::Dock::load(),
        screen_frame: ::config::ScreenFrame::load(),
        frame_shown: spring::Spring::new(0.0, 0.0, Duration::ZERO),
        layouts_in_bar: ::config::MenuBar::load().tiling,
        keys,
        keyboard,
        mouse: ::config::Mouse::load(),
        wheel_rest: [0.0; 2],
        mouse_buttons: mouse_buttons::MouseButtons::default(),
        mouse_hardware: mouse_hardware::MouseHardware::start(),
        trackpad: ::config::Trackpad::load(),
        dock_push: None,
        lid: Default::default(),
        bar_reveal: BarReveal::default(),
        arrivals: Vec::new(),
        edit_space: Default::default(),
        tile_drag: Default::default(),
        mosaic: windows::mosaic::Mosaic::load(),
        stage: windows::stage::Stage::load(),
        pick: None,
        mirrors: Vec::new(),
        lock,
        idle,
        keyboard_light: Default::default(),
        typing: Default::default(),
        composer: compose::Composer::of_the_locale(),
        dictation: None,
        shell_calls: shell_call::spawn(),
        nap: nap::spawn(),
        window_buttons: window_buttons::spawn(),
        leaving_to_close: None,
        agent: Default::default(),
    };
    display_filter::follow_night_shift(&state.loop_handle);
    if let Backend::Drm(_) = state.backend {
        state.lock.logind = logind::watch(&state.loop_handle)
            .inspect_err(
                |error| tracing::warn!(%error, "logind's lock, unlock and sleep are not followed"),
            )
            .ok();
        if let Err(error) = keyboard_light::follow_ambient_light(&state.loop_handle) {
            tracing::warn!(%error, "the ambient light is not followed");
        }
        if let Err(error) = clamshell::watch_power(&state.loop_handle, &mut state.lid) {
            tracing::warn!(%error, "the power source is not followed");
        }
    }
    state.limit_games();
    state.watch_screen_on();
    state.apply_input_sources();
    state.seat.text_input().set_compositor_input_method(true);
    state.show_on_touch_bar();
    state.watch_idle();
    if let Err(error) = config::watch(&state.loop_handle) {
        tracing::warn!(%error, "the settings are not followed live");
    }
    state.restyle(false);
    state.apply_displays();
    map_outputs(&mut state.desktops[0], &state.frames);
    let (picks, pick_requests) = channel::channel();
    state
        .loop_handle
        .insert_source(pick_requests, |event, _, state| {
            if let channel::Event::Msg(request) = event {
                state.serve_pick(request);
            }
        })?;
    let _pick_portal = pick::serve(picks)
        .inspect_err(|error| tracing::warn!(%error, "no color picking portal"))
        .ok();
    let _screensaver = screensaver::serve(&state.loop_handle)
        .inspect_err(|error| tracing::warn!(%error, "apps cannot keep the display awake"))
        .ok();
    let (tool_calls, called_tools) = channel::channel();
    state
        .loop_handle
        .insert_source(called_tools, |event, _, state| {
            if let channel::Event::Msg(call) = event {
                state
                    .loop_handle
                    .insert_idle(|state| state.serve_tool(call));
            }
        })?;
    let _tools = tools::serve(tool_calls)
        .inspect_err(|error| tracing::warn!(%error, "no tools for agents"))
        .ok();
    let (agent_requests, agent_calls) = channel::channel();
    state
        .loop_handle
        .insert_source(agent_calls, |event, _, state| {
            if let channel::Event::Msg(request) = event {
                state.serve_agent(request);
            }
        })?;
    state.agent.bus = agent::serve(agent_requests)
        .inspect_err(|error| tracing::warn!(%error, "agents cannot control input"))
        .ok();
    let (capture_requests, capture_calls) = channel::channel();
    state
        .loop_handle
        .insert_source(capture_calls, |event, _, state| {
            if let channel::Event::Msg(request) = event {
                state.serve_capture(request);
            }
        })?;
    state.capture_bus = capture_bus::serve(capture_requests)
        .inspect_err(|error| tracing::warn!(%error, "the Screenshot toolbar cannot capture"))
        .ok();
    let (spaces_requests, spaces_calls) = channel::channel();
    state
        .loop_handle
        .insert_source(spaces_calls, |event, _, state| {
            if let channel::Event::Msg(request) = event {
                state.serve_spaces(request);
            }
        })?;
    state.spaces.bus = spaces_bus::serve(spaces_requests)
        .inspect_err(|error| tracing::warn!(%error, "the menu bar cannot show the layouts"))
        .ok();
    let _mouse_feed = mouse_feed::serve()
        .inspect_err(|error| tracing::warn!(%error, "Settings cannot hear the mouse"))
        .ok();
    ::config::follow_logs_setting();
    event_loop.run(None, &mut state, |state| {
        state.settle_stage();
        state.settle_mosaic();
        state.tell_layouts();
        if std::mem::take(&mut state.toplevels_changed) {
            state.refresh_desktops();
            state.refresh_toplevels();
        }
        state.redraw_if_needed();
        if let Err(error) = state.display_handle.flush_clients() {
            tracing::warn!(%error, "client flush failed");
        }
    })?;
    drop(xwayland);
    end_clients(&state.display_handle);
    let ended = Instant::now() + CLIENTS_END_WITHIN;
    while Instant::now() < ended && !connected(&state.display_handle).is_empty() {
        event_loop.dispatch(CLIENTS_END_WITHIN / 10, &mut state)?;
        state.display_handle.flush_clients()?;
    }
    if let Backend::Drm(drm) = &mut state.backend {
        drm.pause();
    }
    Ok(())
}

fn connected(display: &DisplayHandle) -> Vec<ClientId> {
    let mut clients = Vec::new();
    display
        .backend_handle()
        .with_all_clients(|client| clients.push(client));
    clients
}

fn end_clients(display: &DisplayHandle) {
    let own = std::process::id().cast_signed();
    for client in connected(display) {
        let data = display.backend_handle().get_client_data(client).ok();
        let pid = data.and_then(|data| data.downcast_ref::<ClientState>()?.pid);
        if let Some(pid) = pid.filter(|pid| *pid > 1 && *pid != own) {
            unsafe { libc::kill(pid, libc::SIGTERM) };
        }
    }
}
