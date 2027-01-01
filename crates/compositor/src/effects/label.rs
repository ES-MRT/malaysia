use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write;
use std::ops::Range;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

use config::{MAX_DESKTOPS, SpaceLayout};
use cosmic_text::{
    Align, Attrs, Buffer, Color, Ellipsize, EllipsizeHeightLimit, Family, FontSystem, Metrics,
    Shaping, SwashCache, Weight, Wrap,
};
use ctappearance::desktop_entry::DesktopEntry;
use ctappearance::{language, xdg};
use ctdesign::{Font, Rgba, TITLEBAR};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::texture::{TextureBuffer, TextureRenderElement};
use smithay::backend::renderer::element::utils::{CropRenderElement, RescaleRenderElement};
use smithay::backend::renderer::element::{Id, Kind};
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::calloop::ping::{Ping, make_ping};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Physical, Point, Rectangle, Size, Transform};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::{XdgToplevelSurfaceData, XdgToplevelSurfaceRoleAttributes};

use super::{Badge, Cut, Effects, pixels};
use crate::localize::tr;
use crate::raster::{Canvas, symbol};
use crate::state::{Element, State};
use crate::windows::frame::{Window, buttons};

pub enum Name<'a> {
    Desktop(usize),
    App(&'a WlSurface),
    Split(&'a WlSurface, &'a WlSurface),
}

pub struct Text {
    texture: TextureBuffer<GlesTexture>,
    size: Size<i32, Logical>,
    pub pixels: Size<i32, Physical>,
}

#[derive(Default)]
pub struct Label {
    text: String,
    made_for: Option<(f64, Rgba, Font)>,
    fits: Range<i32>,
    drawn: Option<Text>,
}

#[derive(Default)]
struct BarTitle(RefCell<Label>);

pub(super) struct BarText<'a> {
    pub surface: &'a WlSurface,
    pub style: (Font, Rgba),
    pub room: (f64, f64),
    pub centred: bool,
    pub corner: Point<i32, Physical>,
    pub clip: Rectangle<i32, Physical>,
}

struct Fonts {
    loading: Option<JoinHandle<FontSystem>>,
    system: Option<FontSystem>,
    cache: SwashCache,
}

const KNOWN_LIMIT: usize = 256;

struct AppNames {
    known: HashMap<String, String>,
    found: Receiver<(String, String)>,
    finder: Sender<(String, String)>,
    loaded: Ping,
}

pub struct Labels {
    fonts: Fonts,
    names: [[Label; MAX_DESKTOPS + 2]; 2],
    layouts: [[Option<(f64, Rgba, Text)>; SpaceLayout::ALL.len()]; 2],
    app_names: AppNames,
    title: Label,
    empty: Label,
    sticky_keys: [[Label; 2]; 4],
    game_figures: Label,
}

fn fit(pixels: i32, scale: f64) -> (i32, i32) {
    let logical = (f64::from(pixels) / scale).ceil() as i32;
    (logical, (f64::from(logical) * scale).round() as i32)
}

fn names_desktop(text: &str, number: usize) -> bool {
    text.strip_prefix(tr!("desktop"))
        .and_then(|rest| rest.trim_start().parse().ok())
        == Some(number)
}

fn names_pair(text: &str, left: &str, right: &str) -> bool {
    text.strip_prefix(left)
        .and_then(|rest| rest.strip_prefix(tr!("joined")))
        == Some(right)
}

pub fn with_text<T>(
    surface: &WlSurface,
    pick: fn(&XdgToplevelSurfaceRoleAttributes) -> Option<&str>,
    then: impl FnOnce(&str) -> T,
) -> Option<T> {
    with_states(surface, |states| {
        let data = states
            .data_map
            .get::<XdgToplevelSurfaceData>()?
            .lock()
            .unwrap();
        pick(&data).filter(|text| !text.is_empty()).map(then)
    })
}

fn copy_text(
    label: &mut Label,
    surface: &WlSurface,
    pick: fn(&XdgToplevelSurfaceRoleAttributes) -> Option<&str>,
) -> Option<()> {
    with_text(surface, pick, |text| set_text(label, text))
}

fn set_text(label: &mut Label, text: &str) {
    if label.text != text {
        label.text.clear();
        label.text.push_str(text);
        label.made_for = None;
    }
}

impl AppNames {
    fn remember(&mut self, surface: &WlSurface) {
        self.known.extend(self.found.try_iter());
        if self.known.len() > KNOWN_LIMIT {
            self.known.retain(|id, name| id != name);
        }
        let titled = with_text(surface, app_id, |_| ()).is_none();
        with_text(surface, app_name, |id| {
            if self.known.contains_key(id) {
                return;
            }
            self.known.insert(id.to_owned(), id.to_owned());
            if titled {
                return;
            }
            let (id, finder, loaded) = (id.to_owned(), self.finder.clone(), self.loaded.clone());
            thread::spawn(move || {
                if let Some(name) = display_name(&id)
                    && finder.send((id, name)).is_ok()
                {
                    loaded.ping();
                }
            });
        });
    }

    fn known(&self, surface: &WlSurface) -> Option<&str> {
        with_text(surface, app_name, |id| {
            self.known.get(id).map(String::as_str)
        })
        .flatten()
    }
}

fn display_name(app_id: &str) -> Option<String> {
    if app_id.contains('/') {
        return None;
    }
    let id = format!("{app_id}.desktop");
    let languages = language::requested_languages(None, language::locale_languages);
    xdg::data_home()
        .into_iter()
        .chain(xdg::data_dirs())
        .find_map(|dir| {
            let path = dir.join("applications").join(&id);
            let text = std::fs::read_to_string(&path).ok()?;
            DesktopEntry::parse(id.clone(), path, &text, &languages)
        })
        .map(|entry| entry.name)
        .filter(|name| !name.is_empty())
}

pub fn app_id(data: &XdgToplevelSurfaceRoleAttributes) -> Option<&str> {
    data.app_id.as_deref()
}

fn app_name(data: &XdgToplevelSurfaceRoleAttributes) -> Option<&str> {
    data.app_id
        .as_deref()
        .filter(|app_id| !app_id.is_empty())
        .or(data.title.as_deref())
}

pub fn centred(size: Size<i32, Physical>, area: Rectangle<i32, Physical>) -> Point<i32, Physical> {
    area.loc + Point::from(((area.size.w - size.w) / 2, (area.size.h - size.h) / 2))
}

fn blend(pixels: &mut [u8], width: i32, height: i32, (x, y): (i32, i32), color: Color) {
    if !(0..width).contains(&x) || !(0..height).contains(&y) {
        return;
    }
    let alpha = u32::from(color.a());
    let at = 4 * (y * width + x) as usize;
    for (channel, source) in
        pixels[at..at + 4]
            .iter_mut()
            .zip([color.r(), color.g(), color.b(), 255])
    {
        let source = u32::from(source) * alpha / 255;
        *channel = (source + u32::from(*channel) * (255 - alpha) / 255) as u8;
    }
}

impl Fonts {
    fn ready(&mut self) -> bool {
        if self.loading.as_ref().is_some_and(JoinHandle::is_finished) {
            self.system = self.loading.take().and_then(|loading| loading.join().ok());
        }
        self.system.is_some()
    }

    fn draw(
        &mut self,
        renderer: &mut GlesRenderer,
        text: &str,
        font: Font,
        color: Rgba,
        limit: i32,
        scale: f64,
    ) -> (Option<Text>, Range<i32>) {
        let mut fits = limit..limit + 1;
        let Some(system) = self
            .system
            .as_mut()
            .filter(|system| !system.db().is_empty())
        else {
            return (None, fits);
        };
        let line_height = font.line_height as f32 * scale as f32;
        let mut buffer = Buffer::new(
            system,
            Metrics::new(font.size as f32 * scale as f32, line_height),
        );
        buffer.set_wrap(Wrap::None);
        buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
        buffer.set_size(None, None);
        let attrs = Attrs::new()
            .family(Family::Name(font.family))
            .weight(Weight(font.weight));
        buffer.set_text(text, &attrs, Shaping::Advanced, Some(Align::Left));
        buffer.shape_until_scroll(system, false);
        let natural = buffer.layout_runs().next().map_or(0.0, |run| run.line_w);
        if natural <= limit as f32 {
            fits = natural.ceil() as i32..i32::MAX;
        } else {
            buffer.set_size(Some(limit as f32), None);
            buffer.shape_until_scroll(system, false);
        }
        (
            self.raster(renderer, &mut buffer, color, line_height, scale),
            fits,
        )
    }

    fn raster(
        &mut self,
        renderer: &mut GlesRenderer,
        buffer: &mut Buffer,
        color: Rgba,
        line_height: f32,
        scale: f64,
    ) -> Option<Text> {
        let system = self.system.as_mut()?;
        let width = buffer.layout_runs().next()?.line_w.ceil() as i32;
        if width <= 0 {
            return None;
        }
        let (logical_w, pixel_w) = fit(width, scale);
        let (logical_h, pixel_h) = fit(line_height.ceil() as i32, scale);
        let offset = (pixel_w - width) / 2;
        let mut pixels = vec![0; 4 * (pixel_w * pixel_h) as usize];
        let [r, g, b, _] = color.to_rgba8();
        buffer.draw(
            system,
            &mut self.cache,
            Color::rgb(r, g, b),
            |x, y, _, _, color| blend(&mut pixels, pixel_w, pixel_h, (x + offset, y), color),
        );
        Text::upload(
            renderer,
            &pixels,
            (logical_w, logical_h).into(),
            (pixel_w, pixel_h).into(),
        )
    }

    fn refresh<'a>(
        &mut self,
        label: &'a mut Label,
        renderer: &mut GlesRenderer,
        font: Font,
        color: Rgba,
        limit: i32,
        scale: f64,
    ) -> Option<&'a Text> {
        if !self.ready() {
            return None;
        }
        let wanted = Some((scale, color, font));
        if label.made_for != wanted || !label.fits.contains(&limit) {
            label.made_for = wanted;
            (label.drawn, label.fits) = self.draw(renderer, &label.text, font, color, limit, scale);
        }
        label.drawn.as_ref()
    }

    fn title<'a>(
        &mut self,
        label: &'a mut Label,
        renderer: &mut GlesRenderer,
        surface: &WlSurface,
        (font, color): (Font, Rgba),
        limit: i32,
        scale: f64,
    ) -> Option<&'a Text> {
        copy_text(label, surface, |data| data.title.as_deref())?;
        self.refresh(label, renderer, font, color, limit, scale)
    }
}

impl Labels {
    pub fn new(loop_handle: &LoopHandle<'static, State>) -> Labels {
        let (loaded, wake) = make_ping().unwrap();
        if let Err(error) = loop_handle.insert_source(wake, |_, _, state| state.needs_redraw = true)
        {
            tracing::warn!(%error, "label wake-up failed");
        }
        let fonts_loaded = loaded.clone();
        let (finder, found) = mpsc::channel();
        Labels {
            fonts: Fonts {
                loading: Some(thread::spawn(move || {
                    let system = FontSystem::new();
                    fonts_loaded.ping();
                    system
                })),
                system: None,
                cache: SwashCache::new(),
            },
            names: Default::default(),
            layouts: Default::default(),
            app_names: AppNames {
                known: HashMap::new(),
                found,
                finder,
                loaded,
            },
            title: Label::default(),
            empty: Label {
                text: tr!("no-windows").to_owned(),
                ..Label::default()
            },
            sticky_keys: Default::default(),
            game_figures: Label::default(),
        }
    }

    pub fn sticky_key(
        &mut self,
        renderer: &mut GlesRenderer,
        [index, locked]: [usize; 2],
        name: &str,
        ink: Rgba,
        scale: f64,
    ) -> Option<&Text> {
        let label = &mut self.sticky_keys[index][locked];
        set_text(label, name);
        self.fonts.refresh(
            label,
            renderer,
            design::STICKY_KEYS_FONT,
            ink,
            (f64::from(design::STICKY_KEYS_WIDTH) * scale) as i32,
            scale,
        )
    }

    pub fn game_figures(
        &mut self,
        renderer: &mut GlesRenderer,
        figures: &str,
        limit: i32,
        scale: f64,
    ) -> Option<&Text> {
        set_text(&mut self.game_figures, figures);
        self.fonts.refresh(
            &mut self.game_figures,
            renderer,
            design::STICKY_KEYS_FONT,
            design::STICKY_KEYS_INK,
            limit,
            scale,
        )
    }

    pub fn desktop_name(
        &mut self,
        renderer: &mut GlesRenderer,
        index: usize,
        (name, color): (Name, Rgba),
        grown: bool,
        limit: i32,
        scale: f64,
    ) -> Option<&Text> {
        let font = if grown {
            design::SPACES_EXPANDED_LABEL_FONT
        } else {
            design::SPACES_LABEL_FONT
        };
        let label = &mut self.names[usize::from(grown)][index];
        match name {
            Name::Desktop(number) if !names_desktop(&label.text, number) => {
                label.text.clear();
                let _ = write!(label.text, "{} {number}", tr!("desktop"));
                label.made_for = None;
            }
            Name::Desktop(_) => {}
            Name::App(surface) => {
                self.app_names.remember(surface);
                set_text(label, self.app_names.known(surface)?);
            }
            Name::Split(left, right) => {
                self.app_names.remember(left);
                self.app_names.remember(right);
                let left = self.app_names.known(left)?;
                let right = self.app_names.known(right)?;
                if !names_pair(&label.text, left, right) {
                    label.text.clear();
                    let _ = write!(label.text, "{left}{}{right}", tr!("joined"));
                    label.made_for = None;
                }
            }
        }
        self.fonts
            .refresh(label, renderer, font, color, limit, scale)
    }

    pub fn layout_symbol(
        &mut self,
        renderer: &mut GlesRenderer,
        (layout, own): (SpaceLayout, bool),
        ink: Rgba,
        scale: f64,
    ) -> Option<&Text> {
        let kept = &mut self.layouts[usize::from(own)][layout as usize];
        if !matches!(kept, Some((at, made_in, _)) if *at == scale && *made_in == ink) {
            let side = design::SPACES_LAYOUT_SYMBOL_SIZE;
            let across = pixels(f64::from(side), scale);
            let canvas = Canvas {
                width: across as usize,
                height: across as usize,
                scale: scale as f32,
            };
            let drawn = symbol(layout.symbol(), ink, &canvas);
            let sizes = ((side, side).into(), (across, across).into());
            *kept = Text::upload(renderer, &drawn, sizes.0, sizes.1).map(|text| (scale, ink, text));
        }
        kept.as_ref().map(|(.., text)| text)
    }

    pub fn desktop_name_widths(&self, scale: f64) -> [f64; MAX_DESKTOPS] {
        std::array::from_fn(|index| {
            let drawn = self.names[1][index].drawn.as_ref();
            drawn.map_or(0.0, |text| f64::from(text.pixels.w) / scale)
        })
    }
}

impl Text {
    fn upload(
        renderer: &mut GlesRenderer,
        drawn: &[u8],
        size: Size<i32, Logical>,
        pixels: Size<i32, Physical>,
    ) -> Option<Text> {
        let texture = TextureBuffer::from_memory(
            renderer,
            drawn,
            Fourcc::Abgr8888,
            (pixels.w, pixels.h),
            false,
            1,
            Transform::Normal,
            None,
        )
        .inspect_err(|error| tracing::warn!(%error, "label upload failed"))
        .ok()?;
        Some(Text {
            texture,
            size,
            pixels,
        })
    }

    pub fn element(
        &self,
        location: Point<i32, Physical>,
        clip: Rectangle<i32, Physical>,
        opacity: f32,
        scale: f64,
    ) -> Option<Element> {
        CropRenderElement::from_element(self.placed(location, opacity), scale, clip)
            .map(Element::Text)
    }

    fn placed(
        &self,
        location: Point<i32, Physical>,
        opacity: f32,
    ) -> TextureRenderElement<GlesTexture> {
        let source = Rectangle::from_size(Size::from((self.pixels.w, self.pixels.h)).to_f64());
        TextureRenderElement::from_texture_buffer(
            location.to_f64(),
            &self.texture,
            Some(opacity),
            Some(source),
            Some(self.size),
            Kind::Unspecified,
        )
    }
}

impl Effects {
    pub fn push_title(
        &self,
        renderer: &mut GlesRenderer,
        surface: &WlSurface,
        window: Rectangle<i32, Physical>,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        self.push_capsule(&self.capsule, window, 1.0, scale, frame, |labels, limit| {
            labels.fonts.title(
                &mut labels.title,
                renderer,
                surface,
                (design::EXPANSION_TITLE_FONT, design::EXPANSION_TITLE_COLOR),
                limit,
                scale,
            )
        });
    }

    pub fn push_caption(
        &self,
        renderer: &mut GlesRenderer,
        window: &Window,
        bounds: Rectangle<i32, Physical>,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let mut caption = window
            .user_data()
            .get_or_insert(|| RefCell::new(Label::default()))
            .borrow_mut();
        let mut labels = self.labels.borrow_mut();
        let Some(text) = labels.fonts.title(
            &mut caption,
            renderer,
            window.toplevel().unwrap().wl_surface(),
            (
                design::EXPANSION_TITLE_FONT,
                design::EXPANSION_CAPTION_COLOR,
            ),
            bounds.size.w,
            scale,
        ) else {
            return;
        };
        let gap = pixels(f64::from(design::SPACES_LABEL_GAP), scale);
        let location = Point::from((
            bounds.loc.x + (bounds.size.w - text.pixels.w) / 2,
            bounds.loc.y + bounds.size.h + gap,
        ));
        frame.extend(text.element(location, Rectangle::new(location, text.pixels), 1.0, scale));
    }

    pub(super) fn push_bar_title(
        &self,
        renderer: &mut GlesRenderer,
        window: &Window,
        bar: Rectangle<i32, Physical>,
        cut: &Cut,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let width = f64::from(window.geometry().size.w);
        let padding = f64::from(ctdesign::TITLEBAR_PADDING_X);
        let gap = f64::from(ctdesign::TITLEBAR_EXPANDED_TITLE_GAP);
        let layout = buttons(window, &self.bar.look.layout);
        let (left, right) = match layout.span(width) {
            Some((_, lights_right)) if !layout.trailing => (lights_right + gap, width - padding),
            Some((lights_left, _)) => (padding, lights_left - gap),
            None => (padding, width - padding),
        };
        let mut title = window
            .user_data()
            .get_or_insert(BarTitle::default)
            .0
            .borrow_mut();
        let text = BarText {
            surface: window.toplevel().unwrap().wl_surface(),
            style: (TITLEBAR.font, self.bar.look.title(cut.main)),
            room: (left, right),
            centred: false,
            corner: bar.loc,
            clip: bar,
        };
        self.push_bar_text(renderer, &mut title, text, cut.expansion, scale, frame);
    }

    pub(super) fn push_bar_text(
        &self,
        renderer: &mut GlesRenderer,
        label: &mut Label,
        text: BarText,
        expansion: f64,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let (left, right) = text.room;
        let limit = ((right - left) * scale) as i32;
        if limit <= 0 {
            return;
        }
        let mut labels = self.labels.borrow_mut();
        let (surface, style) = (text.surface, text.style);
        let Some(drawn) = labels
            .fonts
            .title(label, renderer, surface, style, limit, scale)
        else {
            return;
        };
        let top = f64::from(TITLEBAR.thickness - style.0.line_height) / 2.0;
        let mut location =
            text.corner + Point::<f64, Logical>::from((left, top)).to_physical_precise_round(scale);
        if text.centred {
            location.x += (limit - drawn.pixels.w).max(0) / 2;
        }
        let scaled =
            RescaleRenderElement::from_element(drawn.placed(location, 1.0), text.corner, expansion);
        frame.extend(
            CropRenderElement::from_element(scaled, scale, text.clip).map(Element::BarTitle),
        );
    }

    pub fn push_no_windows(
        &self,
        renderer: &mut GlesRenderer,
        area: Rectangle<i32, Physical>,
        opacity: f32,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        self.push_capsule(
            &self.no_windows,
            area,
            opacity,
            scale,
            frame,
            |labels, limit| {
                labels.fonts.refresh(
                    &mut labels.empty,
                    renderer,
                    design::EXPANSION_TITLE_FONT,
                    design::EXPANSION_TITLE_COLOR,
                    limit,
                    scale,
                )
            },
        );
    }

    fn push_capsule(
        &self,
        id: &Id,
        area: Rectangle<i32, Physical>,
        opacity: f32,
        scale: f64,
        frame: &mut Vec<Element>,
        text: impl FnOnce(&mut Labels, i32) -> Option<&Text>,
    ) {
        let padding = pixels(f64::from(design::EXPANSION_TITLE_PADDING), scale);
        let limit = area.size.w - 2 * padding;
        if limit <= 0 {
            return;
        }
        let mut labels = self.labels.borrow_mut();
        let Some(text) = text(&mut labels, limit) else {
            return;
        };
        let height = pixels(f64::from(design::EXPANSION_TITLE_HEIGHT), scale);
        let size = Size::from(((text.pixels.w + 2 * padding).min(area.size.w), height));
        let capsule = Rectangle::new(centred(size, area), size);
        frame.extend(text.element(centred(text.pixels, capsule), area, opacity, scale));
        let mut badge = Badge::new(
            id.clone(),
            self.shape(capsule, height as f32 / 2.0),
            design::EXPANSION_TITLE_FILL.premultiplied(),
            Rgba::TRANSPARENT.premultiplied(),
            0.0,
            0.0,
            self.badge.clone(),
        );
        badge.opacity = opacity;
        frame.push(Element::Badge(badge));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_texture_holds_its_text_and_maps_one_to_one_onto_physical_pixels_at_every_scale() {
        for scale in [1.0, 1.25, 1.5, 5.0 / 3.0, 1.75, 2.0, 2.25, 2.5, 3.0] {
            for needed in 1..300 {
                let (logical, physical) = fit(needed, scale);
                assert!(physical >= needed, "{scale} {needed}");
                assert!(
                    f64::from(physical - needed) < scale + 0.5,
                    "{scale} {needed}"
                );
                let drawn = (f64::from(logical) * scale + 7.0).round() as i32 - 7;
                assert_eq!(drawn, physical, "{scale} {needed}");
            }
        }
    }
}
