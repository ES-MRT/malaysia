use std::collections::HashMap;
use std::sync::mpsc;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::solid::SolidColorRenderElement;
use smithay::backend::renderer::element::texture::TextureRenderElement;
use smithay::backend::renderer::element::{Id, Kind};
use smithay::backend::renderer::gles::{GlesError, GlesRenderer, GlesTexture};
use smithay::backend::renderer::utils::{CommitCounter, draw_render_elements};
use smithay::backend::renderer::{
    Bind, Color32F, ExportMem, Frame, Offscreen, Renderer, Texture, TextureFilter,
};
use smithay::input::pointer::CursorImageStatus;
use smithay::output::Output;
use smithay::reexports::calloop::channel::Sender;
use smithay::utils::{Logical, Physical, Point, Rectangle, Size, Transform};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Structure, Value};

use crate::state::{Backend, Element, State};

const LOUPE_PIXELS: i32 = 15;
const LOUPE_CELL: i32 = 8;
const LOUPE_RIM: i32 = 2;

const SUCCESS: u32 = 0;
const CANCELLED: u32 = 1;

pub type Reply = mpsc::Sender<Option<[u8; 3]>>;

pub struct Pick {
    reply: Reply,
    screen: Option<GlesTexture>,
    middle: Option<Point<i32, Physical>>,
}

struct Portal(Sender<Reply>);

#[zbus::interface(name = "org.freedesktop.impl.portal.Screenshot")]
impl Portal {
    fn pick_color(
        &self,
        _handle: OwnedObjectPath,
        _app_id: &str,
        _parent_window: &str,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let (reply, picked) = mpsc::channel();
        let color = self.0.send(reply).ok().and_then(|()| picked.recv().ok());
        response(color.flatten())
    }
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

pub fn serve(requests: Sender<Reply>) -> zbus::Result<zbus::blocking::Connection> {
    zbus::blocking::connection::Builder::session()?
        .name("org.freedesktop.impl.portal.desktop.malaysia.compositor")?
        .allow_name_replacements(true)
        .replace_existing_names(true)
        .serve_at("/org/freedesktop/portal/desktop", Portal(requests))?
        .build()
}

impl Pick {
    pub fn push_loupe(
        &mut self,
        renderer: &mut GlesRenderer,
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
            Element::Loupe(TextureRenderElement::from_static_texture(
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
            ))
        };
        let solid = |area: Rectangle<i32, Physical>, color: Color32F| {
            Element::Solid(SolidColorRenderElement::new(
                Id::new(),
                area,
                CommitCounter::default(),
                color,
                Kind::Unspecified,
            ))
        };
        let grown = |area: Rectangle<i32, Physical>, by: i32| {
            Rectangle::new(
                area.loc - Point::from((by, by)),
                area.size + Size::from((2 * by, 2 * by)),
            )
        };
        let white = ctdesign::CURSOR_FALLBACK_COLOR.premultiplied().into();
        let loupe_elements = [
            magnified(Rectangle::new(middle, (1, 1).into()), centre),
            solid(grown(centre, 1), white),
            magnified(area, loupe),
            solid(grown(loupe, rim), white),
            solid(grown(loupe, rim + 1), Color32F::BLACK),
        ];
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
    pub fn start_pick(&mut self, reply: Reply) {
        let pick = Pick {
            reply,
            screen: None,
            middle: None,
        };
        if let Some(earlier) = self.pick.replace(pick) {
            let _ = earlier.reply.send(None);
        }
        let _ = self
            .backend
            .renderer()
            .upscale_filter(TextureFilter::Nearest);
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
        let _ = renderer.upscale_filter(TextureFilter::Linear);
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
