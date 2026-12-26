use std::error::Error;
use std::iter;
use std::os::fd::OwnedFd;

use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::RenderElementStates;
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture, ffi};
use smithay::backend::renderer::{Bind, Frame, Offscreen, Renderer, Texture};
use smithay::backend::winit::{self, WinitEvent, WinitGraphicsBackend};
use smithay::desktop::utils::OutputPresentationFeedback;
use smithay::output::{Mode, Output, PhysicalProperties, Subpixel};
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind as PresentationKind;
use smithay::reexports::calloop::{LoopHandle, LoopSignal};
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::utils::{Monotonic, Physical, Rectangle, Size, Time, Transform};
use smithay::wayland::presentation::Refresh;

use malaysia_config::Offer;

use crate::backend::scale::supported_scales;
use crate::displays::{identity, publish};
use crate::effects::Effects;
use crate::frames::monotonic_now;
use crate::state::{Backend, Element, State};

const FALLBACK_REFRESH: i32 = 60_000;
const SECOND_OUTPUT: &str = "MALAYSIA_NESTED_SECOND_OUTPUT";

struct Unseen {
    output: Output,
    damage_tracker: OutputDamageTracker,
    texture: GlesTexture,
}

pub struct Winit {
    backend: WinitGraphicsBackend<GlesRenderer>,
    unseen: Option<Unseen>,
    pub effects: Effects,
    damage_tracker: OutputDamageTracker,
    screen: Option<GlesTexture>,
    pub host_scale: f64,
}

struct StopLoopOnDrop(LoopSignal);

impl Drop for StopLoopOnDrop {
    fn drop(&mut self) {
        tracing::info!("the winit backend ended");
        self.0.stop();
    }
}

fn mode(size: Size<i32, Physical>, refresh: i32) -> Mode {
    Mode { size, refresh }
}

fn host_refresh(backend: &WinitGraphicsBackend<GlesRenderer>) -> i32 {
    backend
        .window()
        .current_monitor()
        .and_then(|monitor| monitor.current_video_mode())
        .and_then(|mode| mode.refresh_rate_millihertz())
        .and_then(|refresh| i32::try_from(refresh.get()).ok())
        .unwrap_or(FALLBACK_REFRESH)
}

fn nested_output(name: &str, mode: Mode, display_handle: &DisplayHandle) -> Output {
    let output = Output::new(
        name.to_string(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: String::new(),
            model: String::new(),
            serial_number: String::new(),
        },
    );
    output.set_preferred(mode);
    output.change_current_state(Some(mode), None, None, None);
    publish(&output, display_handle);
    output
}

fn unseen(renderer: &mut GlesRenderer, display_handle: &DisplayHandle) -> Option<Unseen> {
    let size = std::env::var(SECOND_OUTPUT).ok()?;
    let (width, height) = size.split_once('x')?;
    let size = Size::from((width.parse().ok()?, height.parse().ok()?));
    let output = nested_output("unseen", mode(size, FALLBACK_REFRESH), display_handle);
    let texture = renderer
        .create_buffer(Fourcc::Abgr8888, (size.w, size.h).into())
        .inspect_err(|error| tracing::warn!(%error, "no unseen output"))
        .ok()?;
    Some(Unseen {
        damage_tracker: OutputDamageTracker::from_output(&output),
        output,
        texture,
    })
}

fn publish_offers<'a>(outputs: impl Iterator<Item = &'a Output>) {
    let offers = outputs
        .filter_map(|output| {
            let mode = output.current_mode()?;
            let offer = Offer {
                rates: vec![u32::try_from(mode.refresh).unwrap_or_default()],
                width: mode.size.w,
                height: mode.size.h,
                scales: supported_scales(mode.size),
                automatic_scale: 1.0,
                sizes: vec![(mode.size.w, mode.size.h)],
                identity: identity(output),
                ..Offer::default()
            };
            Some((output.name(), offer))
        })
        .collect();
    if let Err(error) = malaysia_config::publish_offers(&offers) {
        tracing::warn!(%error, "nested displays not offered");
    }
}

impl Winit {
    pub fn init(
        display_handle: &DisplayHandle,
        loop_handle: &LoopHandle<'static, State>,
        loop_signal: LoopSignal,
    ) -> Result<(Winit, Vec<Output>), Box<dyn Error>> {
        let (mut backend, event_loop) = winit::init::<GlesRenderer>()?;
        backend.window().set_cursor_visible(false);
        let effects = Effects::new(backend.renderer(), loop_handle)?;
        let output = nested_output(
            "winit",
            mode(backend.window_size(), host_refresh(&backend)),
            display_handle,
        );
        output.change_current_state(None, Some(Transform::Flipped180), None, None);
        let unseen = unseen(backend.renderer(), display_handle);

        let stop_loop_on_drop = StopLoopOnDrop(loop_signal);
        let window_output = output.clone();
        loop_handle.insert_source(event_loop, move |event, _, state| {
            let _ = &stop_loop_on_drop;
            match event {
                WinitEvent::Resized { size, scale_factor } => {
                    state.follow_host(&window_output, size);
                    if let Backend::Winit(winit) = &mut state.backend {
                        winit.host_scale = scale_factor;
                    }
                    state.rescale(&window_output, state.chosen_scale(&window_output));
                }
                WinitEvent::Redraw => state.host_ready(&window_output),
                WinitEvent::CloseRequested => {
                    tracing::info!("stopping: the host closed the window");
                    state.loop_signal.stop();
                }
                WinitEvent::Input(event) => state.process_input_event(event),
                WinitEvent::Focus(false) => state.release_keys(),
                WinitEvent::Focus(true) => {
                    if let Some(mode) = window_output.current_mode() {
                        state.follow_host(&window_output, mode.size);
                    }
                }
            }
        })?;
        let outputs: Vec<Output> = iter::once(output.clone())
            .chain(unseen.as_ref().map(|unseen| unseen.output.clone()))
            .collect();
        publish_offers(outputs.iter());
        Ok((
            Winit {
                unseen,
                damage_tracker: OutputDamageTracker::from_output(&output),
                screen: None,
                host_scale: backend.window().scale_factor(),
                effects,
                backend,
            },
            outputs,
        ))
    }

    pub fn renderer(&mut self) -> &mut GlesRenderer {
        self.backend.renderer()
    }

    pub fn renderer_and_effects(&mut self) -> (&mut GlesRenderer, &Effects) {
        (self.backend.renderer(), &self.effects)
    }

    pub fn is_unseen(&self, output: &Output) -> bool {
        self.unseen
            .as_ref()
            .is_some_and(|unseen| unseen.output == *output)
    }

    pub fn render(
        &mut self,
        output: &Output,
        frame: &[Element],
        scanout: impl FnOnce(&RenderElementStates) -> OutputPresentationFeedback,
    ) -> Result<(bool, Option<OwnedFd>), Box<dyn Error>> {
        if let Some(unseen) = self
            .unseen
            .as_mut()
            .filter(|unseen| unseen.output == *output)
        {
            let renderer = self.backend.renderer();
            let mut framebuffer = renderer.bind(&mut unseen.texture)?;
            let result = unseen.damage_tracker.render_output(
                renderer,
                &mut framebuffer,
                0,
                frame,
                malaysia_design::DESKTOP_BACKGROUND.premultiplied(),
            )?;
            scanout(&result.states).presented(
                Time::<Monotonic>::from(monotonic_now()),
                Refresh::Unknown,
                0,
                PresentationKind::empty(),
            );
            return Ok((true, None));
        }
        let size = self.backend.window_size();
        let buffer_size = size.to_logical(1).to_buffer(1, Transform::Normal);
        let renderer = self.backend.renderer();
        let kept = self
            .screen
            .take()
            .filter(|screen| screen.size() == buffer_size);
        let age = usize::from(kept.is_some());
        let screen = self.screen.insert(match kept {
            Some(screen) => screen,
            None => renderer.create_buffer(Fourcc::Abgr8888, buffer_size)?,
        });
        let mut framebuffer = renderer.bind(screen)?;
        let result = self.damage_tracker.render_output(
            renderer,
            &mut framebuffer,
            age,
            frame,
            malaysia_design::DESKTOP_BACKGROUND.premultiplied(),
        )?;
        let mut feedback = scanout(&result.states);
        let Some(damage) = result.damage else {
            feedback.discarded();
            return Ok((false, None));
        };
        drop(framebuffer);
        let whole = Rectangle::from_size(size);
        let (renderer, mut window) = self.backend.bind()?;
        let mut copy = renderer.render(&mut window, size, Transform::Normal)?;
        copy.with_context(|gl| unsafe { gl.DrawBuffers(1, &ffi::BACK) })?;
        Frame::render_texture_from_to(
            &mut copy,
            screen,
            Rectangle::from_size(buffer_size.to_f64()),
            whole,
            &[whole],
            &[whole],
            Transform::Normal,
            1.0,
        )?;
        let fence = copy.finish()?.export();
        drop(window);
        self.backend.submit(Some(damage))?;
        self.backend.window().request_redraw();
        feedback.presented(
            Time::<Monotonic>::from(monotonic_now()),
            Refresh::Unknown,
            0,
            PresentationKind::empty(),
        );
        Ok((true, fence))
    }
}

impl State {
    fn follow_host(&mut self, output: &Output, size: Size<i32, Physical>) {
        let Backend::Winit(winit) = &self.backend else {
            return;
        };
        let before = output.current_mode();
        let now = mode(size, host_refresh(&winit.backend));
        if before == Some(now) {
            return;
        }
        output.change_current_state(Some(now), None, None, None);
        if before.is_none_or(|before| before.refresh != now.refresh)
            && let Some(index) = self.frames_index(output)
        {
            self.frames[index].retune(false);
        }
        publish_offers(self.frames.iter().map(|frames| &frames.output));
        self.publish_places();
    }

    fn host_ready(&mut self, output: &Output) {
        let Some(index) = self.frames_index(output) else {
            return;
        };
        let frames = &mut self.frames[index];
        if frames.in_flight == 0 {
            frames.needs_redraw = true;
            return;
        }
        frames.clock.presented(monotonic_now());
        self.flip_finished(index);
    }

    pub fn toggle_unseen_output(&mut self) {
        let Backend::Winit(winit) = &self.backend else {
            return;
        };
        let Some(output) = winit.unseen.as_ref().map(|unseen| unseen.output.clone()) else {
            return;
        };
        match self.frames_index(&output) {
            Some(_) => self.remove_output(&output),
            None => {
                publish(&output, &self.display_handle);
                self.add_output(output, false);
            }
        }
    }
}
