use std::collections::BTreeMap;
use std::error::Error;
use std::os::fd::OwnedFd;
use std::path::PathBuf;

use smithay::backend::allocator::Fourcc;
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use smithay::backend::drm::compositor::{DrmCompositor, FrameFlags, PrimaryPlaneElement};
use smithay::backend::drm::exporter::gbm::{GbmFramebufferExporter, NodeFilter};
use smithay::backend::drm::{
    DrmSurface, VrrSupport,
    DrmDevice, DrmDeviceFd, DrmEvent, DrmEventMetadata, DrmEventTime,
};
use smithay::backend::egl::{EGLContext, EGLDisplay};
use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
use smithay::backend::renderer::ImportDma;
use smithay::backend::renderer::element::RenderElementStates;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::session::libseat::LibSeatSession;
use smithay::backend::session::{Event as SessionEvent, Session};
use smithay::backend::udev::{UdevBackend, UdevEvent};
use smithay::output::{Mode, Output, PhysicalProperties, Scale};
use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::drm::control::{self, Device, ModeTypeFlags, connector, crtc};
use smithay::reexports::input::{
    AccelProfile, ClickMethod, Device as InputDevice, DeviceCapability, Libinput,
};
use smithay::reexports::rustix::fs::OFlags;
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::desktop::utils::OutputPresentationFeedback;
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind as PresentationKind;
use smithay::reexports::wayland_protocols::wp::linux_dmabuf::zv1::server::zwp_linux_dmabuf_feedback_v1::TrancheFlags;
use smithay::utils::{DeviceFd, Monotonic, Time};
use smithay::wayland::dmabuf::DmabufFeedback;
use smithay::wayland::presentation::Refresh;
use smithay::wayland::drm_syncobj::{DrmSyncobjState, supports_syncobj_eventfd};
use smithay_drm_extras::drm_scanner::{DrmScanEvent, DrmScanner};

use config::{
    ColorProfile, ColorRange, Displays, Hdr, Mouse, Offer, SecondaryButton, SecondaryClick,
    Trackpad,
};

use crate::backend::gpu::{self, Driver};
use crate::backend::scale::{automatic_scale, supported_scales};
use crate::backend::signal::{Carried, HighRange, Signal};
use crate::backend::{edid, refresh};
use crate::clamshell::UNDOCKED_GRACE;
use crate::displays::{identity, publish, tell_twins_apart};
use crate::dmabuf_feedback;
use crate::effects::Effects;
use crate::frames::monotonic_now;
use crate::state::{Backend, Element, State};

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

struct Monitor {
    output: Output,
    crtc: crtc::Handle,
    compositor: Compositor,
    connector_modes: Vec<control::Mode>,
    modes: Vec<Mode>,
    preferred: usize,
    chosen: (usize, bool),
    varies_in_full_screen: bool,
    offer: Offer,
    built_in: bool,
    scanout_feedback: Option<DmabufFeedback>,
    color_profile: Option<ColorProfile>,
    signal: Signal,
    format: Fourcc,
    hdr_peak: Option<u16>,
    high_range: Option<HighRange>,
    promised: Option<HighRange>,
    carried: Carried,
}

pub struct Drm {
    device: DrmDevice,
    driver: Driver,
    gbm: GbmDevice<DrmDeviceFd>,
    scanner: DrmScanner,
    monitors: Vec<Monitor>,
    renderer: GlesRenderer,
    pub effects: Effects,
    session: LibSeatSession,
    libinput: Libinput,
    pointers: Vec<InputDevice>,
    asleep: bool,
    pub lid_closed: bool,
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
    ) -> Result<Drm, Box<dyn Error>> {
        let (mut session, session_notifier) = LibSeatSession::new()?;
        if !session.is_active() {
            return Err("session is not active".into());
        }
        let path = match path {
            Some(path) => path,
            None => gpu::card(&session.seat())?.ok_or("no GPU found")?,
        };
        tracing::info!(path = %path.display(), "drm backend");
        let fd = session.open(
            &path,
            OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
        )?;
        let fd = DrmDeviceFd::new(DeviceFd::from(fd));
        let (drm, notifier) = DrmDevice::new(fd.clone(), true)?;
        let driver = Driver::of(&drm)?;
        let gbm = GbmDevice::new(fd)?;
        let egl = unsafe { EGLDisplay::new(gbm.clone())? };
        let mut renderer = driver.renderer(EGLContext::new(&egl)?)?;
        let effects = Effects::new(&mut renderer, loop_handle)?;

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
            DrmEvent::VBlank(crtc) => vblank(state, crtc, *metadata),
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
                    state.forget_frames_in_flight();
                    state.needs_redraw = true;
                    state.note_activity();
                    rescan(state);
                }
            }
        })?;
        let mut drm = Drm {
            device: drm,
            driver,
            gbm,
            scanner: DrmScanner::new(),
            monitors: Vec::new(),
            renderer,
            effects,
            session,
            libinput,
            pointers: Vec::new(),
            asleep: false,
            lid_closed: false,
        };
        drm.scan(display_handle)?;
        if drm.monitors.is_empty() {
            return Err("no connected connector".into());
        }
        let device_id = drm.device.device_fd().dev_id()?;
        loop_handle.insert_source(
            UdevBackend::new(drm.session.seat())?,
            move |event, _, state| {
                if let UdevEvent::Changed { device_id: changed } = event
                    && changed == device_id
                {
                    rescan(state);
                }
            },
        )?;
        Ok(drm)
    }

    pub fn outputs(&self) -> impl Iterator<Item = &Output> {
        self.monitors.iter().map(|monitor| &monitor.output)
    }

    fn scan(&mut self, display_handle: &DisplayHandle) -> Result<Vec<Output>, Box<dyn Error>> {
        let mut added = Vec::new();
        for event in self.scanner.scan_connectors(&self.device)? {
            if let DrmScanEvent::Disconnected {
                crtc: Some(crtc), ..
            } = event
            {
                self.monitors.retain(|monitor| monitor.crtc != crtc);
            }
        }
        let mut unlit = self
            .scanner
            .connectors()
            .values()
            .filter(|connector| {
                connector.state() == connector::State::Connected && !connector.modes().is_empty()
            })
            .map(|connector| {
                (
                    connector.clone(),
                    self.scanner.crtc_for_connector(&connector.handle()),
                )
            })
            .filter(|(_, crtc)| {
                !self
                    .monitors
                    .iter()
                    .any(|monitor| Some(monitor.crtc) == *crtc)
            })
            .collect::<Vec<_>>();
        unlit.sort_by_key(|(connector, _)| BUILT_IN_PANELS.contains(&connector.interface()));
        for (connector, crtc) in unlit {
            if self.closed_display() && BUILT_IN_PANELS.contains(&connector.interface()) {
                continue;
            }
            let Some(crtc) = crtc else {
                tracing::warn!(display = %display_name(&connector), "display not lit: no free CRTC");
                continue;
            };
            match self.light(&connector, crtc, display_handle) {
                Ok(monitor) => {
                    added.push(monitor.output.clone());
                    self.monitors.push(monitor);
                }
                Err(error) => tracing::warn!(%error, ?crtc, "display not lit"),
            }
        }
        if self.closed_display() {
            self.monitors.retain(|monitor| !monitor.built_in);
        }
        self.monitors
            .sort_by_key(|monitor| (!monitor.built_in, monitor.output.name()));
        tell_twins_apart(&self.outputs().collect::<Vec<_>>());
        for monitor in &mut self.monitors {
            monitor.offer.identity = identity(&monitor.output);
        }
        self.publish_offers();
        Ok(added)
    }

    pub fn publish_offers(&self) {
        let offers = self
            .monitors
            .iter()
            .map(|monitor| (monitor.output.name(), monitor.offer.clone()))
            .collect::<BTreeMap<_, _>>();
        if let Err(error) = config::publish_offers(&offers) {
            tracing::warn!(%error, "refresh offer not published");
        }
    }

    pub fn has_external(&self) -> bool {
        self.monitors.iter().any(|monitor| !monitor.built_in)
    }

    fn closed_display(&self) -> bool {
        self.lid_closed && self.has_external()
    }

    fn light(
        &mut self,
        connector: &connector::Info,
        crtc: crtc::Handle,
        display_handle: &DisplayHandle,
    ) -> Result<Monitor, Box<dyn Error>> {
        let modes: Vec<_> = connector
            .modes()
            .iter()
            .copied()
            .filter(|mode| {
                mode.hsync().2 != 0 && mode.vsync().2 != 0 && Mode::from(*mode).refresh > 0
            })
            .collect();
        let preferred = modes
            .iter()
            .position(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED))
            .unwrap_or_default();
        let Some(&mode) = modes.get(preferred) else {
            return Err("the display lists no usable mode".into());
        };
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
        let edid = edid(&self.device, connector.handle());
        let names = edid.as_deref().and_then(edid::names);
        let output = Output::new(
            display_name(connector),
            PhysicalProperties {
                size: (width_mm as i32, height_mm as i32).into(),
                subpixel: connector.subpixel().into(),
                make: names
                    .as_ref()
                    .map(|names| names.make.clone())
                    .unwrap_or_default(),
                model: names
                    .as_ref()
                    .map(|names| names.model.clone())
                    .unwrap_or_default(),
                serial_number: names.map(|names| names.serial).unwrap_or_default(),
            },
        );
        output.set_preferred(output_mode);
        output.change_current_state(
            Some(output_mode),
            None,
            Some(Scale::Fractional(scale)),
            None,
        );
        let surface = self
            .device
            .create_surface(crtc, mode, &[connector.handle()])?;
        let compositor = Compositor::new(
            &output,
            surface,
            None,
            GbmAllocator::new(
                self.gbm.clone(),
                GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
            ),
            GbmFramebufferExporter::new(self.gbm.clone(), NodeFilter::All),
            [Fourcc::Argb8888, Fourcc::Xrgb8888],
            self.driver
                .swapchain_formats(self.renderer.egl_context().dmabuf_render_formats()),
            self.device.cursor_size(),
            Some(self.gbm.clone()),
        )?;
        let scanout_feedback = self
            .scanout_tranche(compositor.surface())
            .inspect_err(|error| tracing::warn!(error, "no dmabuf feedback for direct scanout"))
            .ok();
        let variable_supported = compositor
            .vrr_supported(connector.handle())
            .is_ok_and(|support| support != VrrSupport::NotSupported);
        let output_modes: Vec<Mode> = modes.iter().copied().map(Mode::from).collect();
        let color_profile = edid
            .as_deref()
            .and_then(|edid| ColorProfile::of_display(edid, &output.physical_properties().model));
        let signal = Signal::of(&self.device, connector.handle());
        let hdr_peak = edid
            .as_deref()
            .and_then(edid::hdr_peak)
            .filter(|_| signal.has_hdr());
        let offer = Offer {
            name: edid.as_deref().and_then(edid::name).unwrap_or_default(),
            television: edid.as_deref().is_some_and(edid::television),
            color_range: signal.has_color_range(),
            color_depths: signal.depths.clone(),
            hdr: hdr_peak.is_some(),
            image_fits: signal.image_fits(),
            game_content: signal.has_content_type(),
            rates: refresh::native_rates(&output_modes, preferred),
            variable: variable_supported,
            variable_minimum: edid.and_then(|edid| refresh::variable_minimum(&edid)),
            width: output_mode.size.w,
            height: output_mode.size.h,
            scales: supported_scales(output_mode.size),
            automatic_scale: scale,
            sizes: refresh::sizes(&output_modes),
            identity: identity(&output),
            own_color_profile: color_profile
                .as_ref()
                .map(|profile| profile.name.clone())
                .unwrap_or_default(),
            ..Offer::default()
        };
        tracing::info!(?offer, "refresh offered");
        publish(&output, display_handle);
        let mut monitor = Monitor {
            output,
            crtc,
            compositor,
            connector_modes: modes,
            modes: output_modes,
            preferred,
            chosen: (usize::MAX, false),
            varies_in_full_screen: false,
            offer,
            built_in: BUILT_IN_PANELS.contains(&connector.interface()),
            scanout_feedback,
            color_profile,
            signal,
            format: Fourcc::Argb8888,
            hdr_peak,
            high_range: None,
            promised: None,
            carried: Carried::DESKTOP,
        };
        monitor.format = monitor.compositor.format();
        monitor.apply_refresh();
        Ok(monitor)
    }

    fn scanout_tranche(&self, surface: &DrmSurface) -> Result<DmabufFeedback, String> {
        let device = surface
            .device_fd()
            .dev_id()
            .map_err(|error| error.to_string())?;
        let rendered = self.renderer.dmabuf_formats();
        let formats = surface.plane_info().formats.intersection(&rendered);
        dmabuf_feedback(&self.renderer)?
            .add_preference_tranche(device, TrancheFlags::Scanout, formats.copied(), 4..=6)
            .build()
            .map_err(|error| error.to_string())
    }

    pub fn scanout_feedback(&self, output: &Output) -> Option<&DmabufFeedback> {
        self.shown_on(output)?.scanout_feedback.as_ref()
    }

    fn shown_on(&self, output: &Output) -> Option<&Monitor> {
        self.monitors
            .iter()
            .find(|monitor| monitor.output == *output)
    }

    fn monitor(&mut self, output: &Output) -> Option<&mut Monitor> {
        self.monitors
            .iter_mut()
            .find(|monitor| monitor.output == *output)
    }

    pub fn offer(&self, output: &Output) -> Option<&Offer> {
        self.shown_on(output).map(|monitor| &monitor.offer)
    }

    pub fn color_profile(&self, output: &Output) -> Option<&ColorProfile> {
        self.shown_on(output)?.color_profile.as_ref()
    }

    pub fn sent(&self, output: &Output) -> (Option<u8>, ColorRange) {
        self.shown_on(output)
            .map_or((None, ColorRange::Automatic), |monitor| {
                (monitor.signal.bits(), monitor.signal.sent_range())
            })
    }

    pub fn high_range(&self, output: &Output) -> Option<HighRange> {
        self.shown_on(output)?.high_range
    }

    pub fn promised(&self, output: &Output) -> Option<HighRange> {
        self.shown_on(output)?.promised
    }

    pub fn carry(&mut self, output: &Output, carried: Carried) -> bool {
        let changed = self
            .monitor(output)
            .is_some_and(|monitor| std::mem::replace(&mut monitor.carried, carried) != carried);
        if changed {
            self.apply_signal();
        }
        changed
    }

    pub fn apply_refresh(&mut self, output: &Output) -> Option<bool> {
        self.monitor(output)?.apply_refresh()
    }

    pub fn follow_full_screen(&mut self, output: &Output, full_screen: bool) -> Option<bool> {
        self.monitor(output)
            .filter(|monitor| monitor.varies_in_full_screen)?
            .follow_full_screen(full_screen)
    }

    pub fn apply_signal(&mut self) {
        let displays = Displays::load();
        for monitor in &mut self.monitors {
            let (identity, connector) = (&monitor.offer.identity, monitor.output.name());
            let range = displays.color_range_of(identity, &connector);
            monitor.signal.choose_range(&self.device, range);
            let depth = displays.color_depth_of(identity, &connector);
            let fit = displays.image_fit_of(identity, &connector);
            monitor.signal.choose_image_fit(&self.device, fit);
            let Carried {
                high_range,
                hdr_of_game,
                told_as_game,
            } = monitor.carried;
            monitor.signal.tell_game(&self.device, told_as_game);
            let hdr = displays.hdr_of(identity, &connector).for_game(hdr_of_game);
            let offered = monitor.hdr_peak.map(|peak| HighRange {
                white: displays.sdr_brightness_of(identity, &connector),
                peak,
            });
            monitor.promised = offered.filter(|_| hdr == Hdr::Automatic);
            let hdr_peak = monitor.hdr_peak.filter(|_| hdr.shows(high_range));
            let depth = hdr_peak.map_or(depth, |_| Some(10));
            monitor.signal.choose_depth(&self.device, depth);
            monitor.high_range = monitor
                .signal
                .choose_hdr(&self.device, hdr_peak)
                .and(offered);
            let code = match depth {
                Some(10) => Fourcc::Xrgb2101010,
                _ => monitor.format,
            };
            if monitor.compositor.format() == code {
                continue;
            }
            let formats = self
                .driver
                .swapchain_formats(self.renderer.egl_context().dmabuf_render_formats());
            let modifiers: Vec<_> = formats
                .iter()
                .filter(|format| format.code == code)
                .map(|format| format.modifier)
                .collect();
            let allocator = GbmAllocator::new(
                self.gbm.clone(),
                GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
            );
            if let Err(error) = monitor.compositor.set_format(allocator, code, modifiers) {
                tracing::warn!(%error, ?code, "display format not changed");
            }
        }
    }

    pub fn variable_refresh(&self, output: &Output) -> bool {
        self.monitors
            .iter()
            .any(|monitor| monitor.output == *output && monitor.compositor.vrr_enabled())
    }

    fn flip_completed(&mut self, crtc: crtc::Handle) -> Option<OutputPresentationFeedback> {
        self.monitors
            .iter_mut()
            .find(|monitor| monitor.crtc == crtc)?
            .flip_completed()
    }

    pub fn forget_flip(&mut self, output: &Output) {
        if let Some(monitor) = self.monitor(output) {
            drop(monitor.flip_completed());
        }
    }

    pub fn lit(&self) -> bool {
        self.device.is_active() && !self.asleep && !self.monitors.is_empty()
    }

    pub fn draws(&self, output: &Output) -> bool {
        self.lit() && self.shown_on(output).is_some()
    }

    pub fn syncobj_state(&self, display: &DisplayHandle) -> Option<DrmSyncobjState> {
        let device = self.device.device_fd().clone();
        supports_syncobj_eventfd(&device).then(|| DrmSyncobjState::new::<State>(display, device))
    }

    pub fn asleep(&self) -> bool {
        self.asleep
    }

    pub fn sleep(&mut self) {
        for monitor in &mut self.monitors {
            match monitor.compositor.clear() {
                Ok(()) => self.asleep = true,
                Err(error) => tracing::warn!(%error, "the display did not turn off"),
            }
        }
    }

    pub fn wake(&mut self) {
        self.asleep = false;
        for monitor in &mut self.monitors {
            if let Err(error) = monitor.compositor.reset_state() {
                tracing::warn!(%error, "the display state was not reset");
            }
        }
    }

    pub fn change_vt(&mut self, vt: i32) {
        tracing::info!(vt, "switching vt");
        if let Err(error) = self.session.change_vt(vt) {
            tracing::error!(%error, vt, "vt switch failed");
        }
    }

    pub fn add_input_device(&mut self, mut device: InputDevice) {
        if !device.has_capability(DeviceCapability::Pointer) {
            return;
        }
        configure_pointer(&mut device, &Mouse::load(), &Trackpad::load());
        self.pointers.push(device);
    }

    pub fn remove_input_device(&mut self, device: &InputDevice) {
        self.pointers.retain(|pointer| pointer != device);
    }

    pub fn configure_pointers(&mut self, mouse: &Mouse, trackpad: &Trackpad) {
        for pointer in &mut self.pointers {
            configure_pointer(pointer, mouse, trackpad);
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
        self.device.activate(true)?;
        for monitor in &mut self.monitors {
            if let Err(error) = monitor.compositor.reset_state() {
                tracing::warn!(%error, "the display state was not reset");
            }
            if let Err(error) = monitor.compositor.frame_submitted() {
                tracing::warn!(%error, "frame submit after resume failed");
            }
            monitor.signal.forget_hdr();
        }
        self.apply_signal();
        Ok(())
    }

    pub fn render(
        &mut self,
        output: &Output,
        frame: &[Element],
        scanout: impl FnOnce(&RenderElementStates) -> OutputPresentationFeedback,
    ) -> Result<(bool, Option<OwnedFd>), Box<dyn Error>> {
        let compositor = &mut self
            .monitors
            .iter_mut()
            .find(|monitor| monitor.output == *output)
            .ok_or("the display is gone")?
            .compositor;
        let result = compositor.render_frame(
            &mut self.renderer,
            frame,
            design::DESKTOP_BACKGROUND.premultiplied(),
            FrameFlags::DEFAULT | FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT_ANY,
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
        compositor.queue_frame(feedback)?;
        Ok((true, fence))
    }
}

impl Monitor {
    fn apply_refresh(&mut self) -> Option<bool> {
        let displays = Displays::load();
        let (identity, connector) = (&self.offer.identity, self.output.name());
        let base = refresh::base(
            &self.modes,
            self.preferred,
            displays.mode_of(identity, &connector),
        );
        let wanted = displays.refresh_of(identity, &connector);
        let variable;
        (self.varies_in_full_screen, variable) = refresh::variable(
            self.offer.variable,
            wanted,
            self.varies_in_full_screen,
            self.chosen.1,
        );
        let chosen = refresh::choose(&self.modes, base, wanted, variable);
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
        self.offer.rates = refresh::native_rates(&self.modes, base);
        (self.offer.width, self.offer.height) = (mode.size.w, mode.size.h);
        self.offer.scales = supported_scales(mode.size);
        self.offer.automatic_scale =
            automatic_scale(self.output.physical_properties().size, mode.size);
        let variable = self.compositor.vrr_enabled();
        self.output
            .change_current_state(Some(mode), None, None, None);
        tracing::info!(
            output = self.output.name(),
            width = mode.size.w,
            height = mode.size.h,
            refresh = mode.refresh,
            variable,
            "refresh chosen"
        );
        Some(variable)
    }

    fn follow_full_screen(&mut self, full_screen: bool) -> Option<bool> {
        if self.chosen.1 == full_screen {
            return None;
        }
        if let Err(error) = self.compositor.use_vrr(full_screen) {
            tracing::warn!(%error, "adaptive sync refused");
            self.varies_in_full_screen = false;
        }
        self.chosen.1 = full_screen;
        Some(self.compositor.vrr_enabled())
    }

    fn flip_completed(&mut self) -> Option<OutputPresentationFeedback> {
        self.compositor
            .frame_submitted()
            .inspect_err(|error| tracing::error!(%error, "frame submit failed"))
            .ok()
            .flatten()
    }
}

fn configure_pointer(device: &mut InputDevice, mouse: &Mouse, trackpad: &Trackpad) {
    match device.config_tap_finger_count() {
        0 => configure_mouse(device, mouse),
        _ => configure_touchpad(device, trackpad),
    }
}

fn configure_mouse(device: &mut InputDevice, mouse: &Mouse) {
    let profile = match mouse.acceleration {
        true => AccelProfile::Adaptive,
        false => AccelProfile::Flat,
    };
    let left_handed = mouse.secondary_click == SecondaryButton::Left;
    let accelerated = device.config_accel_set_profile(profile);
    let speed = device.config_accel_set_speed(mouse.tracking_speed.into());
    let natural = device.config_scroll_set_natural_scroll_enabled(
        mouse.natural_scrolling_of(device.id_vendor() as u16, device.id_product() as u16),
    );
    let click = device.config_left_handed_set(left_handed);
    tracing::info!(
        name = %device.name(),
        ?mouse,
        ?accelerated,
        ?speed,
        ?natural,
        ?click,
        "mouse configured"
    );
}

fn configure_touchpad(device: &mut InputDevice, trackpad: &Trackpad) {
    let method = match trackpad.secondary_click {
        SecondaryClick::TwoFingers => ClickMethod::Clickfinger,
        SecondaryClick::BottomRightCorner => ClickMethod::ButtonAreas,
    };
    let speed = device.config_accel_set_speed(trackpad.tracking_speed.into());
    let tap = device.config_tap_set_enabled(trackpad.tap_to_click);
    let natural = device.config_scroll_set_natural_scroll_enabled(trackpad.natural_scrolling);
    let click = device.config_click_set_method(method);
    tracing::info!(
        name = %device.name(),
        ?trackpad,
        ?speed,
        ?tap,
        ?natural,
        ?click,
        "touchpad configured"
    );
}

fn display_name(connector: &connector::Info) -> String {
    format!(
        "{}-{}",
        connector.interface().as_str(),
        connector.interface_id()
    )
}

pub fn rescan(state: &mut State) {
    let Backend::Drm(drm) = &mut state.backend else {
        return;
    };
    if !drm.device.is_active() {
        return;
    }
    let added = match drm.scan(&state.display_handle) {
        Ok(added) => added,
        Err(error) => return tracing::warn!(%error, "displays not scanned"),
    };
    let gone: Vec<_> = state
        .frames
        .iter()
        .map(|frames| &frames.output)
        .filter(|output| drm.shown_on(output).is_none())
        .cloned()
        .collect();
    let plugged_in = !added.is_empty() && !drm.asleep;
    let added: Vec<_> = added
        .into_iter()
        .map(|output| {
            let variable = drm.variable_refresh(&output);
            (output, variable)
        })
        .collect();
    for (output, variable) in added {
        state.add_output(output, variable);
    }
    for output in &gone {
        state.remove_output(output);
    }
    state.apply_displays();
    state.publish_places();
    state.judge_lid(UNDOCKED_GRACE);
    if plugged_in {
        state.note_activity();
    }
}

fn vblank(state: &mut State, crtc: crtc::Handle, metadata: Option<DrmEventMetadata>) {
    let (time, flags) = match metadata.map(|metadata| metadata.time) {
        Some(DrmEventTime::Monotonic(time)) if !time.is_zero() => (
            time,
            PresentationKind::Vsync | PresentationKind::HwClock | PresentationKind::HwCompletion,
        ),
        _ => (monotonic_now(), PresentationKind::Vsync),
    };
    let sequence = metadata.map_or(0, |metadata| u64::from(metadata.sequence));
    let Backend::Drm(drm) = &mut state.backend else {
        return;
    };
    let feedback = drm.flip_completed(crtc);
    let Some(output) = drm
        .monitors
        .iter()
        .find(|monitor| monitor.crtc == crtc)
        .map(|monitor| monitor.output.clone())
    else {
        return;
    };
    let Some(index) = state.frames_index(&output) else {
        return;
    };
    let clock = &mut state.frames[index].clock;
    let refresh = match clock.variable {
        true => Refresh::variable(clock.refresh),
        false => Refresh::fixed(clock.refresh),
    };
    if let Some(mut feedback) = feedback {
        feedback.presented(Time::<Monotonic>::from(time), refresh, sequence, flags);
    }
    clock.presented(time);
    state.flip_finished(index);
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
