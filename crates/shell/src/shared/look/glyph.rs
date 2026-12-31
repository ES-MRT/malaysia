use bk::prelude::*;
use bk::symbol::{Image, Symbol, SymbolRenderingMode, TemplateRenderingMode};
use ctdesign::{BODY, Font, Rgba};
use design::{
    MENUBAR_BATTERY_ICON, MENUBAR_STATUS_BLUETOOTH, MENUBAR_STATUS_GLYPH, MENUBAR_STATUS_IDLE_INK,
    MENUBAR_STATUS_ITEM_OPEN_OUTSET_X, MENUBAR_STATUS_ITEM_WIDTH, MENUBAR_STATUS_SYMBOL,
    MENUBAR_TRAY_ICON,
};

pub(crate) const MALAYSIA: &[u8] = include_bytes!("malaysia.svg");
pub(crate) const MASK: Rgba = Rgba::rgba8(255, 255, 255, ctdesign::GLASS_MASK_ALPHA);

#[derive(Clone, PartialEq)]
pub(crate) enum Glyph {
    Symbol(Symbol),
    Layered(Symbol),
    Idle(Symbol),
    Svg(&'static [u8]),
    Wide(&'static [u8]),
    Bar(Bytes),
    Owned(Bytes, TemplateRenderingMode),
    Pixels(u32, u32, Bytes),
    Battery(Bytes),
}

impl Glyph {
    pub(crate) fn image(&self, ink: Rgba, font: Font) -> Image {
        let image = match self {
            Glyph::Symbol(symbol) | Glyph::Idle(symbol) => Image::system(*symbol),
            Glyph::Layered(symbol) => {
                Image::system(*symbol).symbol_rendering_mode(SymbolRenderingMode::Hierarchical)
            }
            Glyph::Svg(svg) | Glyph::Wide(svg) => {
                Image::data(*svg).rendering_mode(TemplateRenderingMode::Template)
            }
            Glyph::Bar(svg) => {
                Image::data(svg.clone()).rendering_mode(TemplateRenderingMode::Template)
            }
            Glyph::Owned(bytes, mode) => Image::data(bytes.clone()).rendering_mode(*mode),
            Glyph::Pixels(width, height, pixels) => Image::rgba(*width, *height, pixels.clone()),
            Glyph::Battery(svg) => Image::data(svg.clone()),
        };
        let ink = match self {
            Glyph::Idle(_) => Rgba {
                a: ink.a * MENUBAR_STATUS_IDLE_INK,
                ..ink
            },
            _ => ink,
        };
        let image = image.font(font).color(ink);
        match self {
            Glyph::Bar(_) => image.size(MENUBAR_STATUS_GLYPH),
            Glyph::Battery(_) => image.frame(MENUBAR_BATTERY_ICON[0], MENUBAR_BATTERY_ICON[1]),
            Glyph::Wide(_) => {
                image.size(MENUBAR_STATUS_ITEM_WIDTH - 2.0 * MENUBAR_STATUS_ITEM_OPEN_OUTSET_X)
            }
            _ => image,
        }
    }

    pub(crate) fn in_bar(&self, ink: Rgba) -> Image {
        let image = self.image(ink, BODY);
        match self {
            Glyph::Symbol(Symbol::Bluetooth) => image.font_size(MENUBAR_STATUS_BLUETOOTH),
            Glyph::Symbol(_) | Glyph::Layered(_) | Glyph::Idle(_) => {
                image.font_size(MENUBAR_STATUS_SYMBOL)
            }
            Glyph::Owned(..) | Glyph::Pixels(..) => image.size(MENUBAR_TRAY_ICON),
            _ => image,
        }
    }
}
