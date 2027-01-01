use std::collections::HashMap;
use std::io::Cursor;
use std::sync::mpsc;

use design::STAGE_ICON;
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::ImportMem;
use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::texture::{TextureBuffer, TextureRenderElement};
use smithay::backend::renderer::gles::GlesTexture;
use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::calloop::channel::{Event, channel};
use smithay::utils::{Logical, Physical, Point, Size, Transform};

use crate::state::{Element, State};

const NAME: &str = "org.malaysia.Dock";
const PATH: &str = "/org/malaysia/Dock";
pub(super) const MOST_ICONS: usize = 3;

type Asked = (String, u32);

#[derive(Default)]
pub(super) struct Icons {
    known: HashMap<String, Option<TextureBuffer<GlesTexture>>>,
    asks: Option<mpsc::Sender<Asked>>,
}

impl Icons {
    pub(super) fn element(
        &self,
        app: &str,
        at: Point<f64, Physical>,
        size: Size<f64, Logical>,
        opacity: f32,
    ) -> Option<Element> {
        let icon = self.known.get(app)?.as_ref().filter(|_| opacity > 0.0)?;
        Some(Element::Faded(TextureRenderElement::from_texture_buffer(
            at,
            icon,
            Some(opacity),
            None,
            Some(size.to_i32_round()),
            Kind::Unspecified,
        )))
    }
}

fn ask(bus: &zbus::blocking::Connection, (app, pixels): &Asked) -> zbus::Result<Vec<u8>> {
    let answer = bus.call_method(Some(NAME), PATH, Some(NAME), "Icon", &(app, pixels))?;
    answer.body().deserialize()
}

fn serve(loop_handle: &LoopHandle<'static, State>) -> Option<mpsc::Sender<Asked>> {
    let (asks, asked) = mpsc::channel::<Asked>();
    let (answers, answered) = channel::<(String, Option<Vec<u8>>)>();
    loop_handle
        .insert_source(answered, |event, _, state| {
            if let Event::Msg((app, png)) = event {
                state.receive_icon(app, png);
            }
        })
        .inspect_err(|error| tracing::error!(%error, "the strip has no icons"))
        .ok()?;
    std::thread::spawn(move || {
        let bus = zbus::blocking::Connection::session();
        for wanted in asked {
            let png = bus
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|bus| ask(bus, &wanted))
                .inspect_err(|error| tracing::warn!(%error, app = wanted.0, "no icon"))
                .ok();
            if answers.send((wanted.0, png)).is_err() {
                return;
            }
        }
    });
    Some(asks)
}

fn decoded(png: &[u8]) -> Result<(Vec<u8>, Size<i32, smithay::utils::Buffer>), png::DecodingError> {
    let mut decoder = png::Decoder::new(Cursor::new(png));
    decoder.set_transformations(png::Transformations::ALPHA | png::Transformations::EXPAND);
    let mut reader = decoder.read_info()?;
    let mut pixels = vec![0; reader.output_buffer_size().unwrap_or_default()];
    let info = reader.next_frame(&mut pixels)?;
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = (u16::from(*channel) * alpha / 255) as u8;
        }
    }
    Ok((pixels, (info.width as i32, info.height as i32).into()))
}

impl State {
    pub fn forget_icons(&mut self) {
        self.stage.icons.known.clear();
        for at in 0..self.stage.scenes.len() {
            self.ask_icons(at);
        }
    }

    pub(super) fn ask_icons(&mut self, at: usize) {
        let scale = self.stage.scenes[at]
            .display
            .current_scale()
            .fractional_scale();
        let stage = &mut self.stage;
        for app in stage.scenes[at].piles.iter().flat_map(|pile| &pile.apps) {
            if stage.icons.known.contains_key(app) {
                continue;
            }
            if stage.icons.asks.is_none() {
                stage.icons.asks = serve(&self.loop_handle);
            }
            if let Some(asks) = &stage.icons.asks {
                stage.icons.known.insert(app.clone(), None);
                let _ = asks.send((app.clone(), (STAGE_ICON * scale).ceil() as u32));
            }
        }
    }

    fn receive_icon(&mut self, app: String, png: Option<Vec<u8>>) {
        let Some(png) = png.filter(|png| !png.is_empty()) else {
            self.stage.icons.known.remove(&app);
            return;
        };
        let (pixels, size) = match decoded(&png) {
            Ok(decoded) => decoded,
            Err(error) => return tracing::warn!(%error, app, "the icon was not read"),
        };
        let renderer = self.backend.renderer();
        match renderer.import_memory(&pixels, Fourcc::Abgr8888, size, false) {
            Ok(texture) => {
                let icon =
                    TextureBuffer::from_texture(renderer, texture, 1, Transform::Normal, None);
                self.stage.icons.known.insert(app, Some(icon));
                self.needs_redraw = true;
            }
            Err(error) => tracing::warn!(%error, app, "the icon was not loaded"),
        }
    }
}
