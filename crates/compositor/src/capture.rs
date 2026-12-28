use std::error::Error;
use std::time::Duration;

use smithay::backend::allocator::Fourcc;
use smithay::backend::allocator::dmabuf::{Dmabuf, WeakDmabuf};
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::gles::{GlesError, GlesMapping, GlesRenderer, GlesTexture};
use smithay::backend::renderer::sync::SyncPoint;
use smithay::backend::renderer::{Bind, ExportMem, Offscreen, Texture};
use smithay::output::{Output, WeakOutput};
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::{Interest, LoopHandle, Mode, PostAction};
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::reexports::wayland_server::protocol::wl_shm;
use smithay::utils::{Buffer, Logical, Physical, Rectangle, Size, Transform};
use smithay::wayland::dmabuf::get_dmabuf;
use smithay::wayland::image_capture_source::{
    ImageCaptureSource, ImageCaptureSourceHandler, OutputCaptureSourceHandler,
    OutputCaptureSourceState,
};
use smithay::wayland::image_copy_capture::{
    BufferConstraints, CaptureFailureReason, DmabufConstraints, Frame, FrameRef,
    ImageCopyCaptureHandler, ImageCopyCaptureState, Session, SessionRef,
};
use smithay::wayland::shm::{with_buffer_contents, with_buffer_contents_mut};

use crate::frames::monotonic_now;
use crate::render_node;
use crate::screenshot::{Destination, Picture, Shot, deliver};
use crate::shell_call::PLAY_SHUTTER;
use crate::state::{Element, State};
use crate::windows::frame::Window;
use crate::windows::hide::executable_of;
use crate::windows::sheet::main_window;

const SHM_FORMATS: [(wl_shm::Format, Fourcc); 2] = [
    (wl_shm::Format::Xrgb8888, Fourcc::Xrgb8888),
    (wl_shm::Format::Argb8888, Fourcc::Argb8888),
];

pub struct Capture {
    session: Session,
    frame: Option<Frame>,
    screen: Option<Screen>,
    swapchain: Option<Swapchain>,
}

impl Capture {
    fn shows(&self, output: &Output) -> bool {
        self.session
            .source()
            .user_data()
            .get::<WeakOutput>()
            .is_some_and(|source| source == output)
    }

    pub fn program(&self, display: &DisplayHandle) -> String {
        let client = self.session.client();
        client
            .and_then(|client| executable_of(&client, display))
            .unwrap_or_default()
    }
}

struct Screen {
    texture: GlesTexture,
    damage: OutputDamageTracker,
    scale: f64,
}

struct Swapchain {
    newest_first: [Option<WeakDmabuf>; 2],
    damage: OutputDamageTracker,
    size: Size<i32, Physical>,
    scale: f64,
}

impl Swapchain {
    fn age_of(&self, dmabuf: &WeakDmabuf) -> usize {
        self.newest_first
            .iter()
            .position(|drawn| drawn.as_ref() == Some(dmabuf))
            .map_or(0, |newer| newer + 1)
    }
}

struct Answer {
    frame: Frame,
    damage: Vec<Rectangle<i32, Buffer>>,
    presented: Duration,
}

impl Answer {
    fn new(frame: Frame, damage: &[Rectangle<i32, Physical>], presented: Duration) -> Answer {
        let in_buffer = |rect: &Rectangle<i32, Physical>| {
            Rectangle::new(
                (rect.loc.x, rect.loc.y).into(),
                (rect.size.w, rect.size.h).into(),
            )
        };
        Answer {
            frame,
            damage: damage.iter().map(in_buffer).collect(),
            presented,
        }
    }

    fn send(self) {
        self.frame
            .success(Transform::Normal, self.damage, self.presented);
    }
}

pub struct Readback {
    mapping: GlesMapping,
    target: Target,
}

enum Target {
    Frame(Answer),
    Picture(Destination),
}

pub fn dmabuf_constraints(renderer: &GlesRenderer) -> Option<DmabufConstraints> {
    let node = render_node(renderer).ok()?;
    let drawable = renderer.egl_context().dmabuf_render_formats();
    let modifiers = |code: Fourcc| {
        drawable
            .iter()
            .filter(|format| format.code == code)
            .map(|format| format.modifier)
            .collect()
    };
    Some(DmabufConstraints {
        node,
        formats: SHM_FORMATS
            .map(|(_, code)| (code, modifiers(code)))
            .to_vec(),
    })
}

pub fn transformed_size(output: &Output) -> Option<Size<i32, Physical>> {
    let mode = output.current_mode()?;
    Some(output.current_transform().transform_size(mode.size))
}

fn captured_size(source: &ImageCaptureSource) -> Option<Size<i32, Buffer>> {
    let output = source.user_data().get::<WeakOutput>()?.upgrade()?;
    let size = transformed_size(&output)?;
    Some(Size::from((size.w, size.h)))
}

fn draw_picture(
    renderer: &mut GlesRenderer,
    elements: &[Element],
    size: Size<i32, Physical>,
    scale: f64,
    area: Option<Rectangle<f64, Logical>>,
) -> Result<GlesMapping, Box<dyn Error>> {
    let whole = Rectangle::from_size(size);
    let area = match area {
        Some(area) => area
            .to_physical_precise_round(scale)
            .intersection(whole)
            .ok_or("the screenshot area is off the display")?,
        None => whole,
    };
    let buffer_size = Size::from((size.w, size.h));
    let mut texture: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, buffer_size)?;
    let mut framebuffer = renderer.bind(&mut texture)?;
    OutputDamageTracker::new(size, scale, Transform::Normal).render_output(
        renderer,
        &mut framebuffer,
        0,
        elements,
        design::DESKTOP_BACKGROUND.premultiplied(),
    )?;
    let area = Rectangle::new(
        (area.loc.x, area.loc.y).into(),
        (area.size.w, area.size.h).into(),
    );
    Ok(renderer.copy_framebuffer(&framebuffer, area, Fourcc::Abgr8888)?)
}

fn read_texture(
    renderer: &mut GlesRenderer,
    texture: &mut GlesTexture,
) -> Result<GlesMapping, GlesError> {
    let whole = Rectangle::from_size(texture.size());
    let framebuffer = renderer.bind(texture)?;
    renderer.copy_framebuffer(&framebuffer, whole, Fourcc::Abgr8888)
}

fn shm_fourcc(frame: &Frame) -> Option<Fourcc> {
    let format = with_buffer_contents(&frame.buffer(), |_, _, data| data.format).ok()?;
    SHM_FORMATS
        .iter()
        .find(|(shm, _)| *shm == format)
        .map(|(_, fourcc)| *fourcc)
}

impl Capture {
    fn draw(
        &mut self,
        renderer: &mut GlesRenderer,
        elements: &[Element],
        size: Size<i32, Physical>,
        scale: f64,
        presented: Duration,
    ) -> Result<Option<Readback>, Box<dyn Error>> {
        let fourcc = self
            .frame
            .as_ref()
            .and_then(shm_fourcc)
            .ok_or("the capture buffer is not wl_shm XRGB8888 or ARGB8888")?;
        let buffer_size = Size::from((size.w, size.h));
        let fits = |screen: &Screen| screen.texture.size() == buffer_size && screen.scale == scale;
        let (mut screen, age) = match self.screen.take().filter(fits) {
            Some(screen) => (screen, 1),
            None => (
                Screen {
                    texture: renderer.create_buffer(Fourcc::Abgr8888, buffer_size)?,
                    damage: OutputDamageTracker::new(size, scale, Transform::Normal),
                    scale,
                },
                0,
            ),
        };
        let mut framebuffer = renderer.bind(&mut screen.texture)?;
        let result = screen.damage.render_output(
            renderer,
            &mut framebuffer,
            age,
            elements,
            design::DESKTOP_BACKGROUND.premultiplied(),
        )?;
        let readback = match (result.damage, self.frame.take()) {
            (Some(damage), Some(frame)) => Some(Readback {
                mapping: renderer.copy_framebuffer(
                    &framebuffer,
                    Rectangle::from_size(buffer_size),
                    fourcc,
                )?,
                target: Target::Frame(Answer::new(frame, damage, presented)),
            }),
            (_, frame) => {
                self.frame = frame;
                None
            }
        };
        drop(framebuffer);
        self.screen = Some(screen);
        Ok(readback)
    }

    fn draw_on(
        &mut self,
        mut dmabuf: Dmabuf,
        renderer: &mut GlesRenderer,
        elements: &[Element],
        size: Size<i32, Physical>,
        scale: f64,
        presented: Duration,
    ) -> Result<Option<(SyncPoint, Answer)>, Box<dyn Error>> {
        let fits = |chain: &Swapchain| chain.size == size && chain.scale == scale;
        let mut chain = self.swapchain.take().filter(fits).unwrap_or(Swapchain {
            newest_first: [None, None],
            damage: OutputDamageTracker::new(size, scale, Transform::Normal),
            size,
            scale,
        });
        let drawn = dmabuf.weak();
        let age = chain.age_of(&drawn);
        let mut framebuffer = renderer.bind(&mut dmabuf)?;
        let result = chain.damage.render_output(
            renderer,
            &mut framebuffer,
            age,
            elements,
            design::DESKTOP_BACKGROUND.premultiplied(),
        )?;
        let answer = match (result.damage, self.frame.take()) {
            (Some(damage), Some(frame)) => {
                let [newest, _] = chain.newest_first;
                chain.newest_first = [Some(drawn), newest];
                Some((result.sync, Answer::new(frame, damage, presented)))
            }
            (_, frame) => {
                self.frame = frame;
                None
            }
        };
        self.swapchain = Some(chain);
        Ok(answer)
    }
}

fn copy_into_shm(frame: &Frame, pixels: &[u8], mapping_width: usize) -> Result<(), Box<dyn Error>> {
    with_buffer_contents_mut(&frame.buffer(), |pool, length, data| {
        let pool = unsafe { std::slice::from_raw_parts_mut(pool, length) };
        let row_bytes = data.width as usize * 4;
        let source_row_bytes = mapping_width * 4;
        pool[data.offset as usize..]
            .chunks_mut(data.stride as usize)
            .zip(pixels.chunks_exact(source_row_bytes))
            .take(data.height as usize)
            .for_each(|(row, line)| {
                let copied = row_bytes.min(source_row_bytes);
                row[..copied].copy_from_slice(&line[..copied])
            });
    })?;
    Ok(())
}

fn answer_when_drawn(loop_handle: &LoopHandle<'static, State>, sync: &SyncPoint, answer: Answer) {
    let Some(fence) = sync.export() else {
        let _ = sync.wait();
        return answer.send();
    };
    let mut answer = Some(answer);
    let drawn = Generic::new(fence, Interest::READ, Mode::OneShot);
    if let Err(error) = loop_handle.insert_source(drawn, move |_, _, _| {
        answer.take().into_iter().for_each(Answer::send);
        Ok(PostAction::Remove)
    }) {
        tracing::warn!(%error, "a screen capture could not wait for its picture");
    }
}

impl State {
    pub fn render_captures(&mut self, output: &Output, cursor_elements: usize) {
        let locked = self.lock.locked();
        let captured =
            |capture: &Capture| !locked && capture.frame.is_some() && capture.shows(output);
        let shot = |shot: &Shot| shot.output == *output;
        if !self.shots.iter().any(shot) && !self.captures.iter().any(captured) {
            return;
        }
        let Some(size) = transformed_size(output) else {
            return;
        };
        let scale = output.current_scale().fractional_scale();
        let presented = monotonic_now();
        let renderer = self.backend.renderer();
        for capture in &mut self.captures {
            if !captured(capture) {
                continue;
            }
            let elements = match capture.session.draw_cursor() {
                true => &self.frame_elements[..],
                false => &self.frame_elements[cursor_elements..],
            };
            let dmabuf = capture
                .frame
                .as_ref()
                .and_then(|frame| get_dmabuf(&frame.buffer()).ok().cloned());
            let drawn = match dmabuf {
                Some(dmabuf) => capture
                    .draw_on(dmabuf, renderer, elements, size, scale, presented)
                    .map(|drawn| {
                        if let Some((sync, answer)) = drawn {
                            answer_when_drawn(&self.loop_handle, &sync, answer);
                        }
                    }),
                None => capture
                    .draw(renderer, elements, size, scale, presented)
                    .map(|readback| self.readbacks.extend(readback)),
            };
            if let Err(error) = drawn {
                tracing::warn!(%error, "a screen capture could not be drawn");
                capture.frame = None;
            }
        }
        for Shot {
            destination,
            area,
            pointer,
            ..
        } in self.shots.extract_if(.., |held| held.output == *output)
        {
            let elements = match pointer {
                true => &self.frame_elements[..],
                false => &self.frame_elements[cursor_elements..],
            };
            match draw_picture(renderer, elements, size, scale, area) {
                Ok(mapping) => self.readbacks.push(Readback {
                    mapping,
                    target: Target::Picture(destination),
                }),
                Err(error) => tracing::warn!(%error, "a screenshot could not be drawn"),
            }
        }
        if !self.readbacks.is_empty() {
            self.loop_handle
                .insert_idle(|state| state.finish_readbacks());
        }
    }

    pub fn shoot_window(&mut self, destination: Destination, window: &Window, shadowed: bool) {
        let Some(desktop) = self.shown_desktop_of(window) else {
            return;
        };
        let main = main_window(desktop) == Some(window);
        let Some(geometry) = desktop.element_geometry(window) else {
            return;
        };
        let output = self.window_output(window);
        let scale = output.current_scale().fractional_scale();
        let Some((mut texture, ..)) = self.picture(window, geometry, main, shadowed, scale) else {
            return;
        };
        match read_texture(self.backend.renderer(), &mut texture) {
            Ok(mapping) => {
                let _ = self.shell_calls.send(&PLAY_SHUTTER);
                self.readbacks.push(Readback {
                    mapping,
                    target: Target::Picture(destination),
                });
                self.loop_handle
                    .insert_idle(|state| state.finish_readbacks());
            }
            Err(error) => tracing::warn!(%error, "a window could not be read for its screenshot"),
        }
    }

    pub fn stop_captures(&mut self) {
        self.captures.clear();
        self.publish_capturing();
    }

    pub fn stop_captures_of(&mut self, output: &Output) {
        self.captures.retain(|capture| !capture.shows(output));
        self.publish_capturing();
    }

    fn finish_readbacks(&mut self) {
        let renderer = self.backend.renderer();
        for Readback { mapping, target } in self.readbacks.drain(..) {
            let pixels = match renderer.map_texture(&mapping) {
                Ok(pixels) => pixels,
                Err(error) => {
                    tracing::warn!(%error, "a screen capture could not be read");
                    continue;
                }
            };
            match target {
                Target::Frame(answer) => {
                    match copy_into_shm(&answer.frame, pixels, mapping.size().w as usize) {
                        Ok(()) => answer.send(),
                        Err(error) => {
                            tracing::warn!(%error, "a screen capture could not be copied");
                        }
                    }
                }
                Target::Picture(destination) => deliver(
                    destination,
                    Picture::new(mapping.size(), pixels.to_vec()),
                    &self.display_handle,
                    &self.seat,
                    self.capture_bus.clone(),
                ),
            }
        }
    }
}

impl ImageCaptureSourceHandler for State {}

impl OutputCaptureSourceHandler for State {
    fn output_capture_source_state(&mut self) -> &mut OutputCaptureSourceState {
        &mut self.output_capture_source_state
    }

    fn output_source_created(&mut self, source: ImageCaptureSource, output: &Output) {
        source.user_data().insert_if_missing(|| output.downgrade());
    }
}

impl ImageCopyCaptureHandler for State {
    fn image_copy_capture_state(&mut self) -> &mut ImageCopyCaptureState {
        &mut self.image_copy_capture_state
    }

    fn capture_constraints(&mut self, source: &ImageCaptureSource) -> Option<BufferConstraints> {
        Some(BufferConstraints {
            size: captured_size(source)?,
            shm: SHM_FORMATS.map(|(shm, _)| shm).to_vec(),
            dma: self.capture_dmabufs.clone(),
        })
    }

    fn new_session(&mut self, session: Session) {
        self.captures.push(Capture {
            session,
            frame: None,
            screen: None,
            swapchain: None,
        });
        self.publish_capturing();
    }

    fn frame(&mut self, session: &SessionRef, frame: Frame) {
        let source = session.source();
        let Some(size) = captured_size(&source) else {
            return frame.fail(CaptureFailureReason::Stopped);
        };
        if session.current_constraints().map(|current| current.size) != Some(size) {
            if let Some(constraints) = self.capture_constraints(&source) {
                session.update_constraints(constraints);
            }
            return frame.fail(CaptureFailureReason::BufferConstraints);
        }
        let Some(capture) = self
            .captures
            .iter_mut()
            .find(|capture| capture.session == *session)
        else {
            return frame.fail(CaptureFailureReason::Unknown);
        };
        capture.frame = Some(frame);
        self.needs_redraw = true;
    }

    fn frame_aborted(&mut self, frame: FrameRef) {
        for capture in &mut self.captures {
            if capture
                .frame
                .as_ref()
                .is_some_and(|pending| *pending == frame)
            {
                capture.frame = None;
            }
        }
    }

    fn session_destroyed(&mut self, session: SessionRef) {
        self.captures.retain(|capture| capture.session != session);
        self.image_copy_capture_state.cleanup();
        self.publish_capturing();
    }
}
