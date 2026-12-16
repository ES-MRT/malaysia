use std::collections::BTreeMap;
use std::error::Error;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::sync::Mutex;

use smithay::backend::allocator::Fourcc;
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use smithay::backend::drm::compositor::{DrmCompositor, FrameFlags, PrimaryPlaneElement};
use smithay::backend::drm::exporter::gbm::{GbmFramebufferExporter, NodeFilter};
use smithay::backend::drm::{
    VrrSupport,
    DrmDevice, DrmDeviceFd, DrmEvent, DrmEventMetadata, DrmEventTime,
};
use smithay::backend::egl::{EGLContext, EGLDisplay};
use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
use smithay::backend::renderer::element::memory::MemoryRenderBufferRenderElement;
use smithay::backend::renderer::element::solid::{SolidColorBuffer, SolidColorRenderElement};
use smithay::backend::renderer::element::surface::render_elements_from_surface_tree;
use smithay::backend::renderer::element::{Kind, RenderElementStates};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::session::libseat::LibSeatSession;
use smithay::backend::session::{Event as SessionEvent, Session};
use smithay::backend::udev::primary_gpu;
use smithay::input::pointer::{CursorIcon, CursorImageAttributes, CursorImageStatus};
use smithay::output::{Mode, Output, PhysicalProperties, Scale};
use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::drm::control::{self, Device, ModeTypeFlags, connector};
use smithay::reexports::input::{ClickMethod, Device as InputDevice, Libinput};
use smithay::reexports::rustix::fs::OFlags;
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::desktop::utils::OutputPresentationFeedback;
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind as PresentationKind;
use smithay::utils::{DeviceFd, IsAlive, Logical, Monotonic, Point, Rectangle, Time};
use smithay::wayland::presentation::Refresh;
use smithay::wayland::compositor::with_states;
use smithay::wayland::drm_syncobj::{DrmSyncobjState, supports_syncobj_eventfd};

use malaysia_config::{Displays, Offer, SecondaryClick, Trackpad};

use crate::backend::refresh;
use crate::backend::scale::{automatic_scale, supported_scales};
use crate::cursor::Cursors;
use crate::effects::Effects;
use crate::frames::monotonic_now;
use crate::state::{Backend, Element, Row, State, elements};

type Compositor = DrmCompositor<
    GbmAllocator<DrmDeviceFd>,
    GbmFramebufferExporter<DrmDeviceFd>,
    OutputPresentationFeedback,
    DrmDeviceFd,
>;

const BUILT_IN_PANELS: [connector::Interface; 3] = [
    connector::Interface::EmbeddedDisplayPort,
    connector::Interface::LVDS,
    connector::Interface::DSI,
];

pub struct Drm {
    device: DrmDevice,
    renderer: GlesRenderer,
    pub effects: Effects,
    compositor: Compositor,
    session: LibSeatSession,
    libinput: Libinput,
    touchpads: Vec<InputDevice>,
    cursors: Cursors,
    cursor_fallback: SolidColorBuffer,
    connector_modes: Vec<control::Mode>,
    modes: Vec<Mode>,
    preferred: usize,
    variable_supported: bool,
    chosen: (usize, bool),
    pub scales: Vec<f64>,
    pub automatic_scale: f64,
    asleep: bool,
}

impl Drm {
    pub fn renderer(&mut self) -> &mut GlesRenderer {
        &mut self.renderer
    }

    pub fn renderer_and_effects(&mut self) -> (&mut GlesRenderer, &Effects) {
        (&mut self.renderer, &self.effects)
    }

    pub fn init(
        path: Option<PathBuf>,
        display_handle: &DisplayHandle,
        loop_handle: &LoopHandle<'static, State>,
    ) -> Result<(Drm, Output), Box<dyn Error>> {
        let (mut session, session_notifier) = LibSeatSession::new()?;
        if !session.is_active() {
            return Err("session is not active".into());
        }
        let path = match path {
            Some(path) => path,
            None => primary_gpu(session.seat())?.ok_or("no GPU found")?,
        };
        tracing::info!(path = %path.display(), "drm backend");
        let fd = session.open(
            &path,
            OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
        )?;
        let fd = DrmDeviceFd::new(DeviceFd::from(fd));
        let (mut drm, notifier) = DrmDevice::new(fd.clone(), true)?;
        let gbm = GbmDevice::new(fd)?;
        let egl = unsafe { EGLDisplay::new(gbm.clone())? };
        let mut renderer = unsafe { GlesRenderer::new(EGLContext::new(&egl)?)? };
        let effects = Effects::new(&mut renderer, loop_handle)?;

        let resources = drm.resource_handles()?;
        let connector = resources
            .connectors()
            .iter()
            .map(|handle| drm.get_connector(*handle, false))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter(|info| info.state() == connector::State::Connected && !info.modes().is_empty())
            .min_by_key(|info| !BUILT_IN_PANELS.contains(&info.interface()))
            .ok_or("no connected connector")?;
        let modes = connector.modes().to_vec();
        let preferred = modes
            .iter()
            .position(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED))
            .unwrap_or_default();
        let mode = *modes.get(preferred).ok_or("connector has no mode")?;
        let (width_mm, height_mm) = connector.size().unwrap_or((0, 0));
        let output_mode = Mode::from(mode);
        let scale = automatic_scale((width_mm as i32, height_mm as i32).into(), output_mode.size);
        tracing::info!(
            connector = ?connector.interface(),
            id = connector.interface_id(),
            width = mode.size().0,
            height = mode.size().1,
            width_mm,
            height_mm,
            scale,
            "native mode"
        );
        let crtc = connector
            .encoders()
            .iter()
            .filter_map(|handle| drm.get_encoder(*handle).ok())
            .find_map(|encoder| {
                resources
                    .filter_crtcs(encoder.possible_crtcs())
                    .first()
                    .copied()
            })
            .ok_or("no crtc for the connector")?;

        let output = Output::new(
            format!(
                "{}-{}",
                connector.interface().as_str(),
                connector.interface_id()
            ),
            PhysicalProperties {
                size: (width_mm as i32, height_mm as i32).into(),
                subpixel: connector.subpixel().into(),
                make: String::new(),
                model: String::new(),
                serial_number: String::new(),
            },
        );
        output.set_preferred(output_mode);
        output.change_current_state(
            Some(output_mode),
            None,
            Some(Scale::Fractional(scale)),
            Some((0, 0).into()),
        );
        output.create_global::<State>(display_handle);

        let surface = drm.create_surface(crtc, mode, &[connector.handle()])?;
        let compositor = Compositor::new(
            &output,
            surface,
            None,
            GbmAllocator::new(
                gbm.clone(),
                GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
            ),
            GbmFramebufferExporter::new(gbm.clone(), NodeFilter::None),
            [Fourcc::Argb8888, Fourcc::Xrgb8888],
            renderer.egl_context().dmabuf_render_formats().clone(),
            drm.cursor_size(),
            Some(gbm),
        )?;
        let variable_supported = compositor
            .vrr_supported(connector.handle())
            .is_ok_and(|support| support != VrrSupport::NotSupported);
        let output_modes: Vec<Mode> = modes.iter().copied().map(Mode::from).collect();
        let scales = supported_scales(output_mode.size);
        let offer = Offer {
            rates: refresh::native_rates(&output_modes, preferred),
            variable: variable_supported,
            variable_minimum: edid(&drm, connector.handle())
                .and_then(|edid| refresh::variable_minimum(&edid)),
            width: output_mode.size.w,
            height: output_mode.size.h,
            scales: scales.clone(),
            automatic_scale: scale,
        };
        tracing::info!(?offer, "refresh offered");
        if let Err(error) =
            malaysia_config::publish_offers(&BTreeMap::from([(output.name(), offer)]))
        {
            tracing::warn!(%error, "refresh offer not published");
        }

        let mut libinput = Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(
            session.clone().into(),
        );
        libinput
            .udev_assign_seat(&session.seat())
            .map_err(|()| "libinput: udev_assign_seat failed")?;
        loop_handle.insert_source(
            LibinputInputBackend::new(libinput.clone()),
            |event, _, state| state.process_input_event(event),
        )?;
        loop_handle.insert_source(notifier, move |event, metadata, state| match event {
            DrmEvent::VBlank(_) => vblank(state, *metadata),
            DrmEvent::Error(error) => tracing::error!(%error, "drm error"),
        })?;
        loop_handle.insert_source(session_notifier, |event, _, state| {
            tracing::info!(?event, "session");
            let Backend::Drm(drm) = &mut state.backend else {
                return;
            };
            match event {
                SessionEvent::PauseSession => {
                    drm.pause();
                    state.release_keys();
                }
                SessionEvent::ActivateSession => {
                    if let Err(error) = drm.activate() {
                        tracing::error!(%error, "session resume failed");
                    }
                    state.frames.in_flight = 0;
                    state.needs_redraw = true;
                }
            }
        })?;
        let mut drm = Drm {
            device: drm,
            renderer,
            effects,
            compositor,
            session,
            libinput,
            touchpads: Vec::new(),
            cursors: Cursors::load(),
            cursor_fallback: SolidColorBuffer::new(
                (
                    ctdesign::CURSOR_FALLBACK_SIZE,
                    ctdesign::CURSOR_FALLBACK_SIZE,
                ),
                ctdesign::CURSOR_FALLBACK_COLOR.premultiplied(),
            ),
            connector_modes: modes,
            modes: output_modes,
            preferred,
            variable_supported,
            chosen: (usize::MAX, false),
            scales,
            automatic_scale: scale,
            asleep: false,
        };
        drm.apply_refresh(&output);
        Ok((drm, output))
    }

    pub fn apply_refresh(&mut self, output: &Output) -> Option<bool> {
        let wanted = Displays::load().refresh.get(&output.name()).copied();
        let chosen = refresh::choose(&self.modes, self.preferred, wanted, self.variable_supported);
        if chosen == self.chosen {
            return None;
        }
        let (index, variable) = chosen;
        let mode = self.modes[index];
        if let Err(error) = self.compositor.use_mode(self.connector_modes[index]) {
            tracing::warn!(%error, "refresh not changed");
            return None;
        }
        if let Err(error) = self.compositor.use_vrr(variable) {
            tracing::warn!(%error, "adaptive sync refused");
        }
        self.chosen = chosen;
        let variable = self.variable_refresh();
        output.change_current_state(Some(mode), None, None, None);
        tracing::info!(
            width = mode.size.w,
            height = mode.size.h,
            refresh = mode.refresh,
            variable,
            "refresh chosen"
        );
        Some(variable)
    }

    pub fn variable_refresh(&self) -> bool {
        self.compositor.vrr_enabled()
    }

    pub fn flip_completed(&mut self) -> Option<OutputPresentationFeedback> {
        self.compositor
            .frame_submitted()
            .inspect_err(|error| tracing::error!(%error, "frame submit failed"))
            .ok()
            .flatten()
    }

    pub fn is_active(&self) -> bool {
        self.device.is_active() && !self.asleep
    }

    pub fn syncobj_state(&self, display: &DisplayHandle) -> Option<DrmSyncobjState> {
        let device = self.device.device_fd().clone();
        supports_syncobj_eventfd(&device).then(|| DrmSyncobjState::new::<State>(display, device))
    }

    pub fn asleep(&self) -> bool {
        self.asleep
    }

    pub fn sleep(&mut self) {
        match self.compositor.clear() {
            Ok(()) => self.asleep = true,
            Err(error) => tracing::warn!(%error, "the display did not turn off"),
        }
    }

    pub fn wake(&mut self) {
        self.asleep = false;
        if let Err(error) = self.compositor.reset_state() {
            tracing::warn!(%error, "the display state was not reset");
        }
    }

    pub fn change_vt(&mut self, vt: i32) {
        tracing::info!(vt, "switching vt");
        if let Err(error) = self.session.change_vt(vt) {
            tracing::error!(%error, vt, "vt switch failed");
        }
    }

    pub fn add_input_device(&mut self, mut device: InputDevice) {
        if device.config_tap_finger_count() == 0 {
            return;
        }
        configure_touchpad(&mut device, &Trackpad::load());
        self.touchpads.push(device);
    }

    pub fn remove_input_device(&mut self, device: &InputDevice) {
        self.touchpads.retain(|touchpad| touchpad != device);
    }

    pub fn apply_trackpad(&mut self) {
        let trackpad = Trackpad::load();
        for touchpad in &mut self.touchpads {
            configure_touchpad(touchpad, &trackpad);
        }
    }

    pub fn pause(&mut self) {
        self.libinput.suspend();
        self.device.pause();
    }

    fn activate(&mut self) -> Result<(), Box<dyn Error>> {
        if self.libinput.resume().is_err() {
            tracing::error!("libinput resume failed");
        }
        self.device.activate(false)?;
        self.compositor.reset_state()?;
        if let Err(error) = self.compositor.frame_submitted() {
            tracing::warn!(%error, "frame submit after resume failed");
        }
        Ok(())
    }

    pub fn render(
        &mut self,
        row: Row,
        output: &Output,
        frame: &mut Vec<Element>,
        scanout: impl FnOnce(&RenderElementStates) -> OutputPresentationFeedback,
    ) -> Result<(bool, Option<OwnedFd>), Box<dyn Error>> {
        elements(&mut self.renderer, &self.effects, row, output, frame);
        let result = self.compositor.render_frame(
            &mut self.renderer,
            frame,
            ctdesign::DESKTOP_BACKGROUND.premultiplied(),
            FrameFlags::DEFAULT,
        )?;
        let mut feedback = scanout(&result.states);
        if result.is_empty {
            feedback.discarded();
            return Ok((false, None));
        }
        let fence = match &result.primary_element {
            PrimaryPlaneElement::Swapchain(element) if result.needs_sync() => {
                element.sync.wait()?;
                None
            }
            PrimaryPlaneElement::Swapchain(element) => element.sync.export(),
            PrimaryPlaneElement::Element(_) => None,
        };
        self.compositor.queue_frame(feedback)?;
        Ok((true, fence))
    }

    pub fn push_cursor(
        &mut self,
        output: &Output,
        cursor: &CursorImageStatus,
        pointer: Point<f64, Logical>,
        boost: f64,
        frame: &mut Vec<Element>,
    ) {
        let scale = output.current_scale().fractional_scale();
        let icon = match cursor {
            CursorImageStatus::Hidden => return,
            CursorImageStatus::Surface(surface) if surface.alive() => {
                let hotspot = with_states(surface, |states| {
                    states
                        .data_map
                        .get::<Mutex<CursorImageAttributes>>()
                        .unwrap()
                        .lock()
                        .unwrap()
                        .hotspot
                });
                let location = (pointer - hotspot.to_f64().upscale(boost))
                    .to_physical(scale)
                    .to_i32_round();
                frame.extend(render_elements_from_surface_tree::<_, Element>(
                    &mut self.renderer,
                    surface,
                    location,
                    scale * boost,
                    1.0,
                    Kind::Cursor,
                ));
                return;
            }
            CursorImageStatus::Named(icon) => *icon,
            CursorImageStatus::Surface(_) => CursorIcon::Default,
        };
        let Some((image, factor)) = self.cursors.frame(icon, scale * boost) else {
            frame.push(Element::Solid(SolidColorRenderElement::from_buffer(
                &self.cursor_fallback,
                pointer.to_physical(scale).to_i32_round(),
                scale,
                1.0,
                Kind::Cursor,
            )));
            return;
        };
        match MemoryRenderBufferRenderElement::from_buffer(
            &mut self.renderer,
            (pointer - image.hotspot(factor * boost)).to_physical(scale),
            &image.buffer,
            None,
            Some(Rectangle::from_size(image.size(1.0).to_f64())),
            Some(image.size(factor * boost)),
            Kind::Cursor,
        ) {
            Ok(element) => frame.push(Element::Cursor(element)),
            Err(error) => tracing::warn!(%error, "cursor image not uploaded"),
        }
    }
}

fn configure_touchpad(device: &mut InputDevice, trackpad: &Trackpad) {
    let method = match trackpad.secondary_click {
        SecondaryClick::TwoFingers => ClickMethod::Clickfinger,
        SecondaryClick::BottomRightCorner => ClickMethod::ButtonAreas,
    };
    let tap = device.config_tap_set_enabled(trackpad.tap_to_click);
    let natural = device.config_scroll_set_natural_scroll_enabled(trackpad.natural_scrolling);
    let click = device.config_click_set_method(method);
    tracing::info!(
        name = %device.name(),
        ?trackpad,
        ?tap,
        ?natural,
        ?click,
        "touchpad configured"
    );
}

fn vblank(state: &mut State, metadata: Option<DrmEventMetadata>) {
    let (time, flags) = match metadata.map(|metadata| metadata.time) {
        Some(DrmEventTime::Monotonic(time)) if !time.is_zero() => (
            time,
            PresentationKind::Vsync | PresentationKind::HwClock | PresentationKind::HwCompletion,
        ),
        _ => (monotonic_now(), PresentationKind::Vsync),
    };
    let sequence = metadata.map_or(0, |metadata| u64::from(metadata.sequence));
    let refresh = match state.frames.clock.variable {
        true => Refresh::variable(state.frames.clock.refresh),
        false => Refresh::fixed(state.frames.clock.refresh),
    };
    if let Backend::Drm(drm) = &mut state.backend
        && let Some(mut feedback) = drm.flip_completed()
    {
        feedback.presented(Time::<Monotonic>::from(time), refresh, sequence, flags);
    }
    state.frames.clock.presented(time);
    state.flip_finished();
}

fn edid(device: &DrmDevice, connector: connector::Handle) -> Option<Vec<u8>> {
    let blob = device
        .get_properties(connector)
        .ok()?
        .iter()
        .find_map(|(property, value)| {
            let info = device.get_property(*property).ok()?;
            (info.name().to_bytes() == b"EDID").then_some(*value)
        })?;
    device.get_property_blob(blob).ok()
}
