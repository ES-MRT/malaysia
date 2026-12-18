use std::error::Error;
use std::iter;
use std::os::fd::OwnedFd;
use std::time::Duration;

use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::RenderElementStates;
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Bind, Offscreen};
use smithay::backend::winit::{self, WinitEvent, WinitGraphicsBackend};
use smithay::desktop::utils::OutputPresentationFeedback;
use smithay::output::{Mode, Output, PhysicalProperties, Subpixel};
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind as PresentationKind;
use smithay::reexports::calloop::{LoopHandle, LoopSignal};
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::utils::{Monotonic, Physical, Size, Time, Transform};
use smithay::wayland::presentation::Refresh;

use malaysia_config::Offer;

use crate::backend::scale::supported_scales;
use crate::displays::{identity, publish};
use crate::effects::Effects;
use crate::frames::monotonic_now;
use crate::state::{Backend, Element, State};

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
    age: usize,
    pub host_scale: f64,
}

struct StopLoopOnDrop(LoopSignal);

impl Drop for StopLoopOnDrop {
    fn drop(&mut self) {
        tracing::info!("the winit backend ended");
        self.0.stop();
    }
}

fn mode(size: Size<i32, Physical>) -> Mode {
    Mode {
        size,
        refresh: 60_000,
    }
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
    let output = nested_output("unseen", mode(size), display_handle);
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

fn publish_offers(outputs: &[Output]) {
    let offers = outputs
        .iter()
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
        let output = nested_output("winit", mode(backend.window_size()), display_handle);
        output.change_current_state(None, Some(Transform::Flipped180), None, None);
        let unseen = unseen(backend.renderer(), display_handle);

        let stop_loop_on_drop = StopLoopOnDrop(loop_signal);
        let window_output = output.clone();
        loop_handle.insert_source(event_loop, move |event, _, state| {
            let _ = &stop_loop_on_drop;
            match event {
                WinitEvent::Resized { size, scale_factor } => {
                    window_output.change_current_state(Some(mode(size)), None, None, None);
                    if let Backend::Winit(winit) = &mut state.backend {
                        winit.host_scale = scale_factor;
                    }
                    state.rescale(&window_output, state.chosen_scale(&window_output));
                }
                WinitEvent::Redraw => {
                    for index in 0..state.frames.len() {
                        state.render(index, Duration::ZERO);
                    }
                }
                WinitEvent::CloseRequested => {
                    tracing::info!("stopping: the host closed the window");
                    state.loop_signal.stop();
                }
                WinitEvent::Input(event) => state.process_input_event(event),
                WinitEvent::Focus(false) => state.release_keys(),
                _ => {}
            }
        })?;
        let outputs: Vec<Output> = iter::once(output.clone())
            .chain(unseen.as_ref().map(|unseen| unseen.output.clone()))
            .collect();
        publish_offers(&outputs);
        Ok((
            Winit {
                unseen,
                damage_tracker: OutputDamageTracker::from_output(&output),
                age: 0,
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

    pub fn request_redraw(&self) {
        self.backend.window().request_redraw();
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
        let (renderer, mut framebuffer) = self.backend.bind()?;
        let result = self.damage_tracker.render_output(
            renderer,
            &mut framebuffer,
            self.age,
            frame,
            malaysia_design::DESKTOP_BACKGROUND.premultiplied(),
        )?;
        drop(framebuffer);
        let mut feedback = scanout(&result.states);
        let Some(damage) = result.damage else {
            feedback.discarded();
            return Ok((false, None));
        };
        self.backend.submit(Some(damage))?;
        self.age = self.backend.buffer_age().unwrap_or(0);
        feedback.presented(
            Time::<Monotonic>::from(monotonic_now()),
            Refresh::Unknown,
            0,
            PresentationKind::empty(),
        );
        Ok((true, None))
    }
}

impl State {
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
