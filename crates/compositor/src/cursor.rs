use std::sync::Mutex;
use std::time::Instant;

use config::Accessibility;
use ctdesign::Rgba;
use design::pointers::{self, Pointer};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::memory::{
    MemoryRenderBuffer, MemoryRenderBufferRenderElement,
};
use smithay::backend::renderer::element::surface::render_elements_from_surface_tree;
use smithay::backend::renderer::element::utils::RescaleRenderElement;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::input::pointer::{CursorIcon, CursorImageAttributes, CursorImageStatus};
use smithay::output::Output;
use smithay::utils::{IsAlive, Logical, Point, Rectangle, Size, Transform};
use smithay::wayland::compositor::with_states;

use crate::raster::{Canvas, draw};
use crate::shake::Shake;
use crate::state::Element;

pub struct Cursors {
    recolored: Option<[Rgba; 2]>,
    pictures: Vec<Picture>,
    started: Instant,
}

struct Picture {
    pointer: &'static Pointer,
    step: u32,
    detail: f64,
    scale: f64,
    size: Size<f64, Logical>,
    whole: Rectangle<f64, Logical>,
    buffer: MemoryRenderBuffer,
}

impl Cursors {
    pub fn new(accessibility: &Accessibility) -> Cursors {
        Cursors {
            recolored: recolored(accessibility),
            pictures: Vec::new(),
            started: Instant::now(),
        }
    }

    pub fn follow(&mut self, accessibility: &Accessibility) {
        self.recolored = recolored(accessibility);
        self.pictures.clear();
    }

    pub fn push(
        &mut self,
        renderer: &mut GlesRenderer,
        output: &Output,
        cursor: &CursorImageStatus,
        at: Point<f64, Logical>,
        shake: &Shake,
        frame: &mut Vec<Element>,
    ) -> bool {
        let pointer = match cursor {
            CursorImageStatus::Hidden => return false,
            CursorImageStatus::Surface(surface) if surface.alive() => {
                let scale = output.current_scale().fractional_scale();
                let hotspot = with_states(surface, |states| {
                    states
                        .data_map
                        .get::<Mutex<CursorImageAttributes>>()
                        .unwrap()
                        .lock()
                        .unwrap()
                        .hotspot
                });
                let at = at.to_physical(scale);
                let location = (at - hotspot.to_f64().to_physical(scale)).to_i32_round();
                let elements = render_elements_from_surface_tree(
                    renderer,
                    surface,
                    location,
                    scale,
                    1.0,
                    Kind::Cursor,
                );
                frame.extend(elements.into_iter().map(|element| {
                    Element::Rescaled(RescaleRenderElement::from_element(
                        element,
                        at.to_i32_round(),
                        shake.scale(),
                    ))
                }));
                return false;
            }
            CursorImageStatus::Named(icon) => named(*icon),
            CursorImageStatus::Surface(_) => &pointers::ARROW,
        };
        self.push_drawn(renderer, output, pointer, at, shake, frame)
    }

    pub fn push_drawn(
        &mut self,
        renderer: &mut GlesRenderer,
        output: &Output,
        pointer: &'static Pointer,
        at: Point<f64, Logical>,
        shake: &Shake,
        frame: &mut Vec<Element>,
    ) -> bool {
        let scale = output.current_scale().fractional_scale();
        let (boost, detail) = (shake.scale(), shake.detail());
        self.pictures.retain(|picture| picture.detail <= detail);
        let picture = self.picture(pointer, detail, scale);
        let hotspot = Point::from(pointer.hotspot).upscale(boost);
        match MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            (at - hotspot)
                .to_physical(scale)
                .to_i32_round::<i32>()
                .to_f64(),
            &picture.buffer,
            None,
            Some(picture.whole),
            Some(picture.size.upscale(boost / detail).to_i32_round()),
            Kind::Cursor,
        ) {
            Ok(element) => frame.push(Element::Cursor(element)),
            Err(error) => tracing::warn!(%error, "pointer not uploaded"),
        }
        pointer.turn.is_some()
    }

    fn picture(&mut self, pointer: &'static Pointer, detail: f64, scale: f64) -> &Picture {
        let step = pointer.turn.as_ref().map_or(0, |turn| {
            let steps = self.started.elapsed().as_micros() / turn.every.as_micros();
            (steps % u128::from(turn.steps)) as u32
        });
        let drawn = self.pictures.iter().position(|picture| {
            std::ptr::eq(picture.pointer, pointer)
                && (picture.step, picture.detail, picture.scale) == (step, detail, scale)
        });
        let index = drawn.unwrap_or_else(|| {
            let size = Size::<f64, Logical>::from(pointer.size)
                .upscale(detail)
                .to_i32_ceil::<i32>();
            let pixels = size.to_f64().to_physical(scale).to_i32_round::<i32>();
            let canvas = Canvas {
                width: pixels.w as usize,
                height: pixels.h as usize,
                scale: (detail * scale) as f32,
            };
            self.pictures.push(Picture {
                pointer,
                step,
                detail,
                scale,
                size: size.to_f64(),
                whole: Rectangle::from_size((f64::from(pixels.w), f64::from(pixels.h)).into()),
                buffer: MemoryRenderBuffer::from_slice(
                    &draw(pointer, self.recolored, step, &canvas),
                    Fourcc::Argb8888,
                    (pixels.w, pixels.h),
                    1,
                    Transform::Normal,
                    None,
                ),
            });
            self.pictures.len() - 1
        });
        &self.pictures[index]
    }
}

fn recolored(accessibility: &Accessibility) -> Option<[Rgba; 2]> {
    accessibility
        .pointer_colors()
        .map(|colors| colors.map(|[r, g, b]| Rgba { r, g, b, a: 1.0 }))
}

fn named(icon: CursorIcon) -> &'static Pointer {
    match icon {
        CursorIcon::ContextMenu | CursorIcon::DndAsk => &pointers::CONTEXT_MENU,
        CursorIcon::Help => &pointers::HELP,
        CursorIcon::Pointer => &pointers::POINTING_HAND,
        CursorIcon::Progress => &pointers::PROGRESS,
        CursorIcon::Wait => &pointers::WAIT,
        CursorIcon::Cell => &pointers::CELL,
        CursorIcon::Crosshair => &pointers::CROSSHAIR,
        CursorIcon::Text => &pointers::TEXT,
        CursorIcon::VerticalText => &pointers::VERTICAL_TEXT,
        CursorIcon::Alias => &pointers::ALIAS,
        CursorIcon::Copy => &pointers::COPY,
        CursorIcon::Move | CursorIcon::AllScroll | CursorIcon::AllResize => &pointers::MOVE,
        CursorIcon::NoDrop | CursorIcon::NotAllowed => &pointers::NOT_ALLOWED,
        CursorIcon::Grab => &pointers::OPEN_HAND,
        CursorIcon::Grabbing => &pointers::CLOSED_HAND,
        CursorIcon::EResize => &pointers::RESIZE_EAST,
        CursorIcon::NResize => &pointers::RESIZE_NORTH,
        CursorIcon::NeResize => &pointers::RESIZE_NORTH_EAST,
        CursorIcon::NwResize => &pointers::RESIZE_NORTH_WEST,
        CursorIcon::SResize => &pointers::RESIZE_SOUTH,
        CursorIcon::SeResize => &pointers::RESIZE_SOUTH_EAST,
        CursorIcon::SwResize => &pointers::RESIZE_SOUTH_WEST,
        CursorIcon::WResize => &pointers::RESIZE_WEST,
        CursorIcon::EwResize => &pointers::RESIZE_EAST_WEST,
        CursorIcon::NsResize => &pointers::RESIZE_NORTH_SOUTH,
        CursorIcon::NeswResize => &pointers::RESIZE_NORTH_EAST_SOUTH_WEST,
        CursorIcon::NwseResize => &pointers::RESIZE_NORTH_WEST_SOUTH_EAST,
        CursorIcon::ColResize => &pointers::COLUMN_RESIZE,
        CursorIcon::RowResize => &pointers::ROW_RESIZE,
        CursorIcon::ZoomIn => &pointers::ZOOM_IN,
        CursorIcon::ZoomOut => &pointers::ZOOM_OUT,
        _ => &pointers::ARROW,
    }
}
