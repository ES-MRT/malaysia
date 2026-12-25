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
use smithay::output::Output;
use smithay::reexports::calloop::channel::Sender;
use smithay::utils::{Logical, Physical, Point, Rectangle, Size, Transform};
use zbus::fdo;
use zbus::message::Header;
use zbus::names::WellKnownName;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Structure, Value};

use crate::capture::transformed_size;
use crate::effects::Effects;
use crate::screenshot::Destination;
use crate::shell_call::OPEN_SCREENSHOT;
use crate::state::{Element, State};

const LOUPE_PIXELS: i32 = 15;
const LOUPE_CELL: i32 = 8;
const LOUPE_RIM: i32 = 2;
const LOUPE_RIM_COLOR: ctdesign::Rgba = ctdesign::Rgba::rgba8(255, 255, 255, 1.0);
const LOUPE_GRID_COLOR: ctdesign::Rgba = ctdesign::Rgba::rgba8(0, 0, 0, 0.15);
const LOUPE_GRID_LINES: usize = 2 * (LOUPE_PIXELS as usize - 1);

const FRONTEND: WellKnownName<'static> =
    WellKnownName::from_static_str_unchecked("org.freedesktop.portal.Desktop");

const SUCCESS: u32 = 0;
const CANCELLED: u32 = 1;
const ASKS_THE_PERMISSION_STORE: u32 = 2;

pub type Reply = oneshot::Sender<Option<[u8; 3]>>;

pub enum Request {
    Start(OwnedObjectPath, Reply),
    Close(OwnedObjectPath),
    Screenshot(OwnedObjectPath, oneshot::Sender<Option<PathBuf>>, bool),
}

pub struct Pick {
    handle: OwnedObjectPath,
    reply: Reply,
    pub pressed: bool,
    screen: Option<GlesTexture>,
    middle: Option<Point<i32, Physical>>,
    ids: [Id; 5],
    grid: [Id; LOUPE_GRID_LINES],
    commit: CommitCounter,
}

struct Portal(Sender<Request>);

struct Interaction(Sender<Request>, OwnedObjectPath);

async fn from_the_frontend(bus: &zbus::Connection, header: &Header<'_>) -> fdo::Result<()> {
    let frontend = fdo::DBusProxy::new(bus)
        .await?
        .get_name_owner(FRONTEND.into())
        .await?;
    match header.sender() == Some(frontend.inner()) {
        true => Ok(()),
        false => Err(fdo::Error::AccessDenied(
            "only the desktop portal may ask".to_owned(),
        )),
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Request")]
impl Interaction {
    async fn close(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<()> {
        from_the_frontend(bus, &header).await?;
        let _ = self.0.send(Request::Close(self.1.clone()));
        Ok(())
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Screenshot")]
impl Portal {
    async fn pick_color(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
        handle: OwnedObjectPath,
        _app_id: &str,
        _parent_window: &str,
        _options: HashMap<String, OwnedValue>,
    ) -> fdo::Result<(u32, HashMap<String, OwnedValue>)> {
        from_the_frontend(bus, &header).await?;
        let server = bus.object_server();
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
        Ok(response(color))
    }

    async fn screenshot(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
        handle: OwnedObjectPath,
        _app_id: &str,
        _parent_window: &str,
        options: HashMap<String, OwnedValue>,
    ) -> fdo::Result<(u32, HashMap<String, OwnedValue>)> {
        from_the_frontend(bus, &header).await?;
        let server = bus.object_server();
        let served = server
            .at(&handle, Interaction(self.0.clone(), handle.clone()))
            .await;
        let option = |key| {
            options
                .get(key)
                .is_some_and(|value| value.downcast_ref::<bool>().unwrap_or(false))
        };
        let asks = option("interactive") || !option("permission_store_checked");
        let (reply, saved) = oneshot::channel();
        let asked = Request::Screenshot(handle.clone(), reply, asks);
        let saved = match self.0.send(asked) {
            Ok(()) => saved.await.ok().flatten(),
            Err(_) => None,
        };
        if let Ok(true) = served {
            let _ = server.remove::<Interaction, _>(&handle).await;
        }
        match saved.and_then(|path| Value::from(file_uri(&path)).try_to_owned().ok()) {
            Some(uri) => Ok((SUCCESS, HashMap::from([("uri".to_owned(), uri)]))),
            None => Ok((CANCELLED, HashMap::new())),
        }
    }

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        ASKS_THE_PERMISSION_STORE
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
        let Some(size) = transformed_size(output) else {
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
        self.commit.increment();
        let commit = self.commit;
        let [pixel_id, lens_id, rim_id, lines_id, shadow_id] = &self.ids;
        let points = |value: i32| (f64::from(value) * scale).round() as i32;
        let cell = points(LOUPE_CELL);
        let side = cell * LOUPE_PIXELS;
        let rim = points(LOUPE_RIM);
        let loupe = Rectangle::new(
            middle - Point::from((side / 2, side / 2)),
            (side, side).into(),
        );
        let centre = Rectangle::new(loupe.loc + half.upscale(cell), (cell, cell).into());
        let magnified = |id: &Id, from: Rectangle<i32, Physical>, at: Rectangle<i32, Physical>| {
            let element = TextureRenderElement::from_static_texture(
                id.clone(),
                renderer.context_id(),
                at.loc.to_f64(),
                screen.clone(),
                1,
                Transform::Normal,
                None,
                Some(
                    Rectangle::new(
                        (from.loc.x, from.loc.y).into(),
                        (from.size.w, from.size.h).into(),
                    )
                    .to_f64(),
                ),
                Some(at.size.to_f64().to_logical(scale).to_i32_round()),
                None,
                Kind::Unspecified,
            );
            (element, screen.clone())
        };
        let solid = |id: &Id, area: Rectangle<i32, Physical>, color: ctdesign::Rgba| {
            Element::Solid(SolidColorRenderElement::new(
                id.clone(),
                area,
                commit,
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
        let (pixel, pixel_texture) =
            magnified(pixel_id, Rectangle::new(middle, (1, 1).into()), centre);
        let (lens, lens_texture) = magnified(lens_id, area, loupe);
        let radius = f64::from(side) / 2.0;
        let grid = (1..LOUPE_PIXELS)
            .flat_map(|line| {
                let across = line * cell;
                let reach = (radius * radius - (f64::from(across) - radius).powi(2)).sqrt() as i32;
                let from = side / 2 - reach;
                [
                    (Point::from((across, from)), Size::from((1, 2 * reach))),
                    (Point::from((from, across)), Size::from((2 * reach, 1))),
                ]
            })
            .zip(&self.grid)
            .map(|((at, size), id)| {
                solid(id, Rectangle::new(loupe.loc + at, size), LOUPE_GRID_COLOR)
            });
        let loupe_elements = [
            effects.magnified(pixel, pixel_texture, centre, 0.0, commit),
            solid(rim_id, grown(centre, 1), LOUPE_RIM_COLOR),
        ]
        .into_iter()
        .chain(grid)
        .chain([effects.magnified(lens, lens_texture, loupe, radius as f32, commit)])
        .chain(effects.loupe_frame(
            [lines_id, shadow_id],
            commit,
            loupe,
            rim,
            LOUPE_RIM_COLOR,
            scale,
        ));
        let scene = frame.len();
        frame.extend(loupe_elements);
        let loupe = frame.len() - scene;
        frame.rotate_right(loupe);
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
        drawn.clear(
            malaysia_design::DESKTOP_BACKGROUND.premultiplied().into(),
            &[area],
        )?;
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
                match self.pick.as_ref().is_some_and(|pick| pick.handle == handle) {
                    true => self.finish_pick(false),
                    false => drop(self.portal_shot.take_if(|(asked, _)| *asked == handle)),
                }
            }
            Request::Screenshot(..) if self.lock.locked() => {}
            Request::Screenshot(handle, reply, true) => {
                self.portal_shot = Some((handle, Destination::Portal(reply)));
                let _ = self.shell_calls.send(&OPEN_SCREENSHOT);
            }
            Request::Screenshot(_, reply, false) => {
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
            ids: std::array::from_fn(|_| Id::new()),
            grid: std::array::from_fn(|_| Id::new()),
            commit: CommitCounter::default(),
        };
        if let Some(earlier) = self.pick.replace(pick) {
            let _ = earlier.reply.send(None);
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
