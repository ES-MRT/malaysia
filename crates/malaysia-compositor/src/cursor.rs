use std::sync::Mutex;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::memory::{
    MemoryRenderBuffer, MemoryRenderBufferRenderElement,
};
use smithay::backend::renderer::element::solid::{SolidColorBuffer, SolidColorRenderElement};
use smithay::backend::renderer::element::surface::render_elements_from_surface_tree;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::input::pointer::{CursorIcon, CursorImageAttributes, CursorImageStatus};
use smithay::output::Output;
use smithay::utils::{IsAlive, Logical, Point, Rectangle, Size, Transform};
use smithay::wayland::compositor::with_states;
use xcursor::CursorTheme;
use xcursor::parser::{Image, parse_xcursor};

use crate::state::Element;

const DEFAULT_SIZE: u32 = 24;
const FALLBACK_THEME: &str = "Adwaita";

pub struct Cursors {
    themes: Vec<CursorTheme>,
    size: u32,
    icons: Vec<(CursorIcon, Vec<Frame>)>,
    fallback: SolidColorBuffer,
}

pub struct Frame {
    nominal: u32,
    width: u32,
    height: u32,
    hotspot: (u32, u32),
    pub buffer: MemoryRenderBuffer,
}

impl Cursors {
    pub fn load() -> Cursors {
        let mut names: Vec<String> = std::env::var("XCURSOR_THEME")
            .ok()
            .filter(|name| !name.is_empty())
            .into_iter()
            .collect();
        if !names.iter().any(|name| name == FALLBACK_THEME) {
            names.push(FALLBACK_THEME.into());
        }
        let size = std::env::var("XCURSOR_SIZE")
            .ok()
            .and_then(|size| size.parse().ok())
            .filter(|size| *size > 0)
            .unwrap_or(DEFAULT_SIZE);
        tracing::info!(?names, size, "cursor theme");
        Cursors {
            themes: names.iter().map(|name| CursorTheme::load(name)).collect(),
            size,
            icons: Vec::new(),
            fallback: SolidColorBuffer::new(
                (
                    malaysia_design::CURSOR_FALLBACK_SIZE,
                    malaysia_design::CURSOR_FALLBACK_SIZE,
                ),
                malaysia_design::CURSOR_FALLBACK_COLOR.premultiplied(),
            ),
        }
    }

    pub fn push(
        &mut self,
        renderer: &mut GlesRenderer,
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
                    renderer,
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
        let Some((image, factor)) = self.frame(icon, scale * boost) else {
            frame.push(Element::Solid(SolidColorRenderElement::from_buffer(
                &self.fallback,
                pointer.to_physical(scale).to_i32_round(),
                scale,
                1.0,
                Kind::Cursor,
            )));
            return;
        };
        match MemoryRenderBufferRenderElement::from_buffer(
            renderer,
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

    fn frame(&mut self, icon: CursorIcon, scale: f64) -> Option<(&Frame, f64)> {
        let target = f64::from(self.size) * scale;
        let index = match self.loaded(icon) {
            Some(index) => index,
            None => self.loaded(CursorIcon::Default)?,
        };
        let frame = nearest(&self.icons[index].1, target)?;
        Some((frame, f64::from(self.size) / f64::from(frame.nominal)))
    }

    fn loaded(&mut self, icon: CursorIcon) -> Option<usize> {
        let index = match self.icons.iter().position(|(loaded, _)| *loaded == icon) {
            Some(index) => index,
            None => {
                let frames = self.read(icon);
                if frames.is_empty() {
                    tracing::warn!(icon = icon.name(), "no cursor image in the theme");
                }
                self.icons.push((icon, frames));
                self.icons.len() - 1
            }
        };
        (!self.icons[index].1.is_empty()).then_some(index)
    }

    fn read(&self, icon: CursorIcon) -> Vec<Frame> {
        std::iter::once(icon.name())
            .chain(icon.alt_names().iter().copied())
            .flat_map(|name| {
                self.themes
                    .iter()
                    .filter_map(move |theme| theme.load_icon(name))
            })
            .find_map(|path| parse_xcursor(&std::fs::read(path).ok()?))
            .map(frames)
            .unwrap_or_default()
    }
}

impl Frame {
    pub fn size(&self, factor: f64) -> Size<i32, Logical> {
        Size::from((self.width, self.height))
            .to_f64()
            .upscale(factor)
            .to_i32_round()
    }

    pub fn hotspot(&self, factor: f64) -> Point<f64, Logical> {
        Point::from((self.hotspot.0, self.hotspot.1))
            .to_f64()
            .upscale(factor)
    }
}

fn frames(images: Vec<Image>) -> Vec<Frame> {
    let mut frames: Vec<Frame> = Vec::new();
    for image in images {
        if frames.iter().any(|frame| frame.nominal == image.size) {
            continue;
        }
        frames.push(Frame {
            nominal: image.size,
            width: image.width,
            height: image.height,
            hotspot: (image.xhot, image.yhot),
            buffer: MemoryRenderBuffer::from_slice(
                &image.pixels_rgba,
                Fourcc::Argb8888,
                (image.width as i32, image.height as i32),
                1,
                Transform::Normal,
                None,
            ),
        });
    }
    frames
}

fn nearest(frames: &[Frame], target: f64) -> Option<&Frame> {
    frames
        .iter()
        .min_by(|a, b| distance(a, target).total_cmp(&distance(b, target)))
}

fn distance(frame: &Frame, target: f64) -> f64 {
    (f64::from(frame.nominal) - target).abs()
}
