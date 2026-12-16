use std::collections::HashMap;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use futures_channel::oneshot;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::solid::SolidColorRenderElement;
use smithay::backend::renderer::element::texture::TextureRenderElement;
use smithay::backend::renderer::element::{Id, Kind};
use smithay::backend::renderer::gles::{GlesError, GlesRenderer, GlesTexture};
use smithay::backend::renderer::utils::{CommitCounter, draw_render_elements};
use smithay::backend::renderer::{Bind, ExportMem, Frame, Offscreen, Renderer, Texture};
use smithay::input::pointer::CursorImageStatus;
use smithay::output::Output;
use smithay::reexports::calloop::channel::Sender;
use smithay::utils::{Logical, Physical, Point, Rectangle, Size, Transform};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Structure, Value};

use crate::effects::Effects;
use crate::screenshot::Destination;
use crate::state::{Backend, Element, State};

const LOUPE_PIXELS: i32 = 15;
const LOUPE_CELL: i32 = 8;
const LOUPE_RIM: i32 = 2;
const LOUPE_RIM_COLOR: ctdesign::Rgba = ctdesign::Rgba::rgba8(255, 255, 255, 1.0);
const LOUPE_GRID_COLOR: ctdesign::Rgba = ctdesign::Rgba::rgba8(0, 0, 0, 0.15);

const SUCCESS: u32 = 0;
const CANCELLED: u32 = 1;

pub type Reply = oneshot::Sender<Option<[u8; 3]>>;

pub enum Request {
    Start(OwnedObjectPath, Reply),
    Close(OwnedObjectPath),
    Screenshot(oneshot::Sender<Option<PathBuf>>, bool),
}

pub struct Pick {
    handle: OwnedObjectPath,
    reply: Reply,
    pub pressed: bool,
    screen: Option<GlesTexture>,
    middle: Option<Point<i32, Physical>>,
}

struct Portal(Sender<Request>);

struct Interaction(Sender<Request>, OwnedObjectPath);

#[zbus::interface(name = "org.freedesktop.impl.portal.Request")]
impl Interaction {
    fn close(&self) {
        let _ = self.0.send(Request::Close(self.1.clone()));
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Screenshot")]
impl Portal {
    async fn pick_color(
        &self,
        #[zbus(object_server)] server: &zbus::ObjectServer,
        handle: OwnedObjectPath,
        _app_id: &str,
        _parent_window: &str,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let (reply, picked) = oneshot::channel();
        let served = server
            .at(&handle, Interaction(self.0.clone(), handle.clone()))
            .await;
        let color = match self.0.send(Request::Start(handle.clone(), reply)) {
            Ok(()) => picked.await.ok().flatten(),
            Err(_) => None,
        };
        if let Ok(true) = served {
            let _ = server.remove::<Interaction, _>(&handle).await;
        }
        response(color)
    }

    async fn screenshot(
        &self,
        _handle: OwnedObjectPath,
        _app_id: &str,
        _parent_window: &str,
        options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let option = |key| {
            options
                .get(key)
                .is_some_and(|value| value.downcast_ref::<bool>().unwrap_or(false))
        };
        let asks = option("interactive") || !option("permission_store_checked");
        let (reply, saved) = oneshot::channel();
        let saved = match self.0.send(Request::Screenshot(reply, asks)) {
            Ok(()) => saved.await.ok().flatten(),
            Err(_) => None,
        };
        match saved.and_then(|path| Value::from(file_uri(&path)).try_to_owned().ok()) {
            Some(uri) => (SUCCESS, HashMap::from([("uri".to_owned(), uri)])),
            None => (CANCELLED, HashMap::new()),
        }
    }
}

fn file_uri(path: &Path) -> String {
    path.as_os_str()
        .as_bytes()
        .iter()
        .fold(String::from("file://"), |mut uri, &byte| {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'.' | b'_' | b'~' => {
                    uri.push(char::from(byte))
                }
                _ => uri.push_str(&format!("%{byte:02X}")),
            }
            uri
        })
}

fn response(color: Option<[u8; 3]>) -> (u32, HashMap<String, OwnedValue>) {
    let Some([r, g, b]) = color else {
        return (CANCELLED, HashMap::new());
    };
    let channel = |value: u8| f64::from(value) / 255.0;
    let color = Value::from(Structure::from((channel(r), channel(g), channel(b))));
    match color.try_to_owned() {
        Ok(color) => (SUCCESS, HashMap::from([("color".to_owned(), color)])),
        Err(_) => (CANCELLED, HashMap::new()),
    }
}

pub fn serve(requests: Sender<Request>) -> zbus::Result<zbus::blocking::Connection> {
    zbus::blocking::connection::Builder::session()?
        .name("org.freedesktop.impl.portal.desktop.malaysia.compositor")?
        .replace_existing_names(true)
        .serve_at("/org/freedesktop/portal/desktop", Portal(requests))?
        .build()
}

impl Pick {
    pub fn push_loupe(
        &mut self,
        renderer: &mut GlesRenderer,
        effects: &Effects,
        pointer: Point<f64, Logical>,
        output: &Output,
        frame: &mut Vec<Element>,
    ) {
        let scale = output.current_scale().fractional_scale();
        let Some(size) = output.current_mode().map(|mode| mode.size) else {
            return;
        };
        let middle = pointer.to_physical(scale).to_i32_floor();
        let half = Point::from((LOUPE_PIXELS / 2, LOUPE_PIXELS / 2));
        let area = Rectangle::new(middle - half, Size::from((LOUPE_PIXELS, LOUPE_PIXELS)));
        let screen = match self.draw(renderer, frame, size, area, scale) {
            Ok(screen) => screen,
            Err(error) => return tracing::warn!(%error, "the loupe could not sample the screen"),
        };
        self.middle = Some(middle);
        let points = |value: i32| (f64::from(value) * scale).round() as i32;
        let cell = points(LOUPE_CELL);
        let side = cell * LOUPE_PIXELS;
        let rim = points(LOUPE_RIM);
        let loupe = Rectangle::new(
            middle - Point::from((side / 2, side / 2)),
            (side, side).into(),
        );
        let centre = Rectangle::new(loupe.loc + half.upscale(cell), (cell, cell).into());
        let magnified = |source: Rectangle<i32, Physical>, at: Rectangle<i32, Physical>| {
            let element = TextureRenderElement::from_static_texture(
                Id::new(),
                renderer.context_id(),
                at.loc.to_f64(),
                screen.clone(),
                1,
                Transform::Normal,
                None,
                Some(
                    Rectangle::new(
                        (source.loc.x, source.loc.y).into(),
                        (source.size.w, source.size.h).into(),
                    )
                    .to_f64(),
                ),
                Some(at.size.to_f64().to_logical(scale).to_i32_round()),
                None,
                Kind::Unspecified,
            );
            (element, screen.clone())
        };
        let solid = |area: Rectangle<i32, Physical>, color: ctdesign::Rgba| {
            Element::Solid(SolidColorRenderElement::new(
                Id::new(),
                area,
                CommitCounter::default(),
                color.premultiplied(),
                Kind::Unspecified,
            ))
        };
        let grown = |area: Rectangle<i32, Physical>, by: i32| {
            Rectangle::new(
                area.loc - Point::from((by, by)),
                area.size + Size::from((2 * by, 2 * by)),
            )
        };
        let (pixel, pixel_texture) = magnified(Rectangle::new(middle, (1, 1).into()), centre);
        let (lens, lens_texture) = magnified(area, loupe);
        let radius = f64::from(side) / 2.0;
        let grid = (1..LOUPE_PIXELS).flat_map(|line| {
            let across = line * cell;
            let reach = (radius * radius - (f64::from(across) - radius).powi(2)).sqrt() as i32;
            let from = side / 2 - reach;
            [
                (Point::from((across, from)), Size::from((1, 2 * reach))),
                (Point::from((from, across)), Size::from((2 * reach, 1))),
            ]
            .map(|(at, size)| solid(Rectangle::new(loupe.loc + at, size), LOUPE_GRID_COLOR))
        });
        let loupe_elements = [
            effects.magnified(pixel, pixel_texture, centre, 0.0),
            solid(grown(centre, 1), LOUPE_RIM_COLOR),
        ]
        .into_iter()
        .chain(grid)
        .chain([effects.magnified(lens, lens_texture, loupe, radius as f32)])
        .chain(effects.loupe_frame(loupe, rim, LOUPE_RIM_COLOR, scale));
        frame.splice(0..0, loupe_elements);
    }

    fn draw(
        &mut self,
        renderer: &mut GlesRenderer,
        frame: &[Element],
        size: Size<i32, Physical>,
        area: Rectangle<i32, Physical>,
        scale: f64,
    ) -> Result<GlesTexture, GlesError> {
        let fits = |screen: &GlesTexture| screen.size() == Size::from((size.w, size.h));
        let mut screen = match self.screen.take().filter(fits) {
            Some(screen) => screen,
            None => renderer.create_buffer(Fourcc::Abgr8888, Size::from((size.w, size.h)))?,
        };
        let mut framebuffer = renderer.bind(&mut screen)?;
        let mut drawn = renderer.render(&mut framebuffer, size, Transform::Normal)?;
        drawn.clear(ctdesign::DESKTOP_BACKGROUND.premultiplied().into(), &[area])?;
        draw_render_elements::<GlesRenderer, _, _>(&mut drawn, scale, frame, &[area])?;
        drop(drawn.finish()?);
        drop(framebuffer);
        self.screen = Some(screen.clone());
        Ok(screen)
    }

    fn picked(&mut self, renderer: &mut GlesRenderer) -> Result<Option<[u8; 3]>, GlesError> {
        let (Some(screen), Some(middle)) = (&mut self.screen, self.middle) else {
            return Ok(None);
        };
        let framebuffer = renderer.bind(screen)?;
        let pixel = Rectangle::new((middle.x, middle.y).into(), (1, 1).into());
        let mapping = renderer.copy_framebuffer(&framebuffer, pixel, Fourcc::Abgr8888)?;
        Ok(match renderer.map_texture(&mapping)? {
            [r, g, b, _] => Some([*r, *g, *b]),
            _ => None,
        })
    }
}

impl State {
    pub fn serve_pick(&mut self, request: Request) {
        match request {
            Request::Start(handle, reply) => self.start_pick(handle, reply),
            Request::Close(handle) => {
                if self.pick.as_ref().is_some_and(|pick| pick.handle == handle) {
                    self.finish_pick(false);
                }
            }
            Request::Screenshot(..) if self.lock.locked() => {}
            Request::Screenshot(reply, true) => self.start_selection(Destination::Portal(reply)),
            Request::Screenshot(reply, false) => {
                self.take_screenshot(Destination::Portal(reply), None)
            }
        }
    }

    fn start_pick(&mut self, handle: OwnedObjectPath, reply: Reply) {
        if self.lock.locked() {
            let _ = reply.send(None);
            return;
        }
        let pick = Pick {
            handle,
            reply,
            pressed: false,
            screen: None,
            middle: None,
        };
        if let Some(earlier) = self.pick.replace(pick) {
            let _ = earlier.reply.send(None);
        }
        if let Backend::Winit(winit) = &self.backend {
            winit.show_cursor(&CursorImageStatus::Hidden);
        }
        self.needs_redraw = true;
    }

    pub fn finish_pick(&mut self, pick_middle: bool) {
        let Some(mut pick) = self.pick.take() else {
            return;
        };
        let renderer = self.backend.renderer();
        let color = match pick_middle {
            true => pick.picked(renderer).unwrap_or_else(|error| {
                tracing::warn!(%error, "the picked pixel could not be read");
                None
            }),
            false => None,
        };
        let _ = pick.reply.send(color);
        if let Backend::Winit(winit) = &self.backend {
            winit.show_cursor(&self.cursor_status);
        }
        self.needs_redraw = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_pixel_answers_its_colour_in_unit_channels_and_a_cancel_answers_nothing() {
        let (response, results) = response(Some([255, 0, 51]));
        assert_eq!(response, SUCCESS);
        let color = <(f64, f64, f64)>::try_from(results["color"].try_clone().unwrap()).unwrap();
        assert_eq!(color, (1.0, 0.0, 0.2));
        assert_eq!(super::response(None), (CANCELLED, HashMap::new()));
    }
}
