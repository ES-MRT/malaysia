use std::cell::RefCell;

use ctappearance::traffic::{
    ButtonLayout, ButtonVisual, TrafficInput, button_rect, rounded, visual,
};
use ctdesign::{
    ButtonKind, FocusPair, HAIRLINE, Rgba, Segment, TAB_BAR, TITLEBAR, TRAFFIC_GLOW,
    TRAFFIC_GLYPHS, TRAFFIC_MARGIN, TRAFFIC_PRESS, TRAFFIC_RING_WIDTH, TrafficLooks, Triangle,
};
use smithay::backend::renderer::element::solid::SolidColorRenderElement;
use smithay::backend::renderer::element::utils::CropRenderElement;
use smithay::backend::renderer::element::{Id, Kind};
use smithay::backend::renderer::gles::{
    GlesError, GlesPixelProgram, GlesRenderer, Uniform, UniformName, UniformType,
};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::utils::{Logical, Physical, Point, Rectangle, Size};

use super::shaded::Shaded;
use super::tabs::Band;
use super::{Badge, Cut, Effects, Placement, blur, material_area, pixels, placed};
use crate::state::Element;
use crate::windows::frame::{Window, buttons};
use crate::windows::mosaic::tabs;
use crate::windows::title_bar::{LightsFade, lights_fade};
use crate::workspaces::full_screen::is_full_screen;

pub type Light = Shaded<22>;

type Corners = [(f32, f32); 3];

struct Ink {
    shapes: [Corners; 2],
    radius: f32,
    square_ends: bool,
}

pub struct Look {
    fill: Rgba,
    band: Rgba,
    separator: Rgba,
    pub(super) ring: Rgba,
    pub(super) tab: Rgba,
    pub(super) tab_hover: Rgba,
    tab_title: Rgba,
    title: FocusPair,
    lights: TrafficLooks,
    pub(super) layout: ButtonLayout,
    glyphs_always_shown: bool,
}

pub struct Bar {
    pub look: Look,
    light: GlesPixelProgram,
    close: Ink,
    minimize: Ink,
    zoom: Ink,
}

struct Drawn {
    lights: [Id; 3],
    separator: Id,
    fill: Id,
    thumbnail: Id,
    seen: Option<(TrafficInput, CommitCounter, LightsFade)>,
    commit: CommitCounter,
    tinted: Option<((u32, CommitCounter), Look)>,
}

impl Default for Drawn {
    fn default() -> Drawn {
        Drawn {
            lights: std::array::from_fn(|_| Id::new()),
            separator: Id::new(),
            fill: Id::new(),
            thumbnail: Id::new(),
            seen: None,
            commit: CommitCounter::default(),
            tinted: None,
        }
    }
}

fn arc_centres(triangle: &Triangle) -> Corners {
    rounded(triangle).map(|corner| {
        let (x, y) = corner.vertex;
        let (enter_x, enter_y) = (corner.enter.0 - x, corner.enter.1 - y);
        let (exit_x, exit_y) = (corner.exit.0 - x, corner.exit.1 - y);
        let reach = enter_x * enter_x + enter_y * enter_y;
        let share = reach / (reach + enter_x * exit_x + enter_y * exit_y);
        (
            x + (enter_x + exit_x) * share,
            y + (enter_y + exit_y) * share,
        )
    })
}

fn strokes(segments: &[Segment]) -> Ink {
    Ink {
        shapes: std::array::from_fn(|index| {
            let segment = segments[index % segments.len()];
            [segment.a, segment.b, segment.b]
        }),
        radius: TRAFFIC_GLYPHS.stroke / 2.0,
        square_ends: false,
    }
}

fn straight(color: Rgba) -> [f32; 4] {
    [color.r, color.g, color.b, color.a]
}

impl Look {
    pub fn new(appearance: &ctappearance::Resolved) -> Look {
        let surfaces = &appearance.surfaces;
        let line = surfaces.toolbar_line;
        let dark = appearance.scheme.is_dark();
        let muted = appearance.palette().ink_muted;
        let (band, lift, tab_hover) = match dark {
            true => (
                surfaces.toolbar,
                design::TILING_TAB_LIFT_DARK,
                TAB_BAR.hover_dark,
            ),
            false => (
                surfaces.window,
                design::TILING_TAB_LIFT_LIGHT,
                TAB_BAR.hover_light,
            ),
        };
        Look {
            fill: surfaces.toolbar,
            band,
            separator: surfaces.window.mix(line, line.a),
            ring: surfaces.line,
            tab: band.mix(lift, lift.a),
            tab_hover,
            tab_title: band.mix(muted, muted.a),
            title: appearance.palette().row_title,
            lights: appearance.traffic_lights,
            layout: appearance.button_layout,
            glyphs_always_shown: appearance.differentiate_without_color,
        }
    }

    pub(super) fn tab_title(&self, focused: bool) -> Rgba {
        match focused {
            true => self.tab_title,
            false => self.title.unfocused,
        }
    }

    pub fn title(&self, focused: bool) -> Rgba {
        if focused {
            self.title.focused
        } else {
            self.title.unfocused
        }
    }
}

impl Bar {
    pub fn new(renderer: &mut GlesRenderer) -> Result<Bar, GlesError> {
        let light = renderer.compile_custom_pixel_shader(
            include_str!("light.frag"),
            &[
                UniformName::new("fill_0", UniformType::_4f),
                UniformName::new("fill_1", UniformType::_4f),
                UniformName::new("fill_2", UniformType::_4f),
                UniformName::new("fill_3", UniformType::_4f),
                UniformName::new("ring_0", UniformType::_4f),
                UniformName::new("ring_1", UniformType::_4f),
                UniformName::new("ring_2", UniformType::_4f),
                UniformName::new("glow_0", UniformType::_4f),
                UniformName::new("glow_1", UniformType::_4f),
                UniformName::new("glow_shape", UniformType::_3f),
                UniformName::new("halo", UniformType::_4f),
                UniformName::new("halo_blur", UniformType::_1f),
                UniformName::new("halo_drop", UniformType::_1f),
                UniformName::new("backdrop", UniformType::_4f),
                UniformName::new("metrics", UniformType::_3f),
                UniformName::new("press", UniformType::_2f),
                UniformName::new("glyph", UniformType::_4f),
                UniformName::new("glyph_darker", UniformType::_4f),
                UniformName::new("glyph_stroke", UniformType::_2f),
                UniformName::new("glyph_starts", UniformType::_4f),
                UniformName::new("glyph_middles", UniformType::_4f),
                UniformName::new("glyph_ends", UniformType::_4f),
            ],
        )?;
        let appearance = ctappearance::resolve(&Default::default(), None, false);
        Ok(Bar {
            look: Look::new(&appearance),
            light,
            close: strokes(TRAFFIC_GLYPHS.close),
            minimize: Ink {
                square_ends: true,
                ..strokes(TRAFFIC_GLYPHS.minimize)
            },
            zoom: Ink {
                shapes: std::array::from_fn(|index| arc_centres(&TRAFFIC_GLYPHS.zoom[index])),
                radius: TRAFFIC_GLYPHS.zoom_corner,
                square_ends: false,
            },
        })
    }

    fn light(
        &self,
        id: Id,
        commit: CommitCounter,
        area: Rectangle<i32, Physical>,
        visual: &ButtonVisual,
        ink: &Ink,
    ) -> Light {
        let lights = &self.look.lights;
        let halo = if visual.lit {
            lights.halo.color
        } else {
            Rgba::TRANSPARENT
        };
        let [fill_0, fill_1, fill_2, fill_3] = visual.fill.map(straight);
        let [ring_0, ring_1, ring_2] = visual.ring.map(straight);
        let [glow_0, glow_1] = visual.glow.map(straight);
        let glyph_darker = visual
            .glyph
            .map_or(Rgba::TRANSPARENT, |_| visual.glyph_darker);
        let corners = |index: usize| {
            let [first, second] = ink.shapes.map(|shape| shape[index]);
            [first.0, first.1, second.0, second.1]
        };
        Shaded {
            id,
            commit,
            area,
            opacity: 1.0,
            program: self.light.clone(),
            uniforms: [
                Uniform::new("fill_0", fill_0),
                Uniform::new("fill_1", fill_1),
                Uniform::new("fill_2", fill_2),
                Uniform::new("fill_3", fill_3),
                Uniform::new("ring_0", ring_0),
                Uniform::new("ring_1", ring_1),
                Uniform::new("ring_2", ring_2),
                Uniform::new("glow_0", glow_0),
                Uniform::new("glow_1", glow_1),
                Uniform::new(
                    "glow_shape",
                    [
                        TRAFFIC_GLOW.center_y,
                        TRAFFIC_GLOW.radius,
                        TRAFFIC_GLOW.middle,
                    ],
                ),
                Uniform::new("halo", straight(halo)),
                Uniform::new("halo_blur", lights.halo.blur),
                Uniform::new("halo_drop", lights.halo.dy),
                Uniform::new("backdrop", straight(lights.backdrop)),
                Uniform::new(
                    "metrics",
                    [
                        TITLEBAR.buttons.diameter as f32,
                        TRAFFIC_MARGIN,
                        TRAFFIC_RING_WIDTH,
                    ],
                ),
                Uniform::new("press", [visual.scale, visual.dodge]),
                Uniform::new("glyph", straight(visual.glyph.unwrap_or(Rgba::TRANSPARENT))),
                Uniform::new("glyph_darker", straight(glyph_darker)),
                Uniform::new(
                    "glyph_stroke",
                    [ink.radius, f32::from(u8::from(ink.square_ends))],
                ),
                Uniform::new("glyph_starts", corners(0)),
                Uniform::new("glyph_middles", corners(1)),
                Uniform::new("glyph_ends", corners(2)),
            ],
            hollow: Default::default(),
        }
    }
}

fn fading(
    visual: ButtonVisual,
    hovered: ButtonVisual,
    kind: ButtonKind,
    fade: LightsFade,
) -> ButtonVisual {
    if !visual.lit {
        return visual;
    }
    let shown = visual.glyph.map_or(fade.glyphs, |_| 1.0);
    let faded = |color: Rgba| Rgba {
        a: color.a * shown,
        ..color
    };
    let glyph = hovered.glyph.filter(|_| shown > 0.0).map(faded);
    let held = fade
        .press
        .filter(|(pressed, _)| *pressed == kind && visual.dodge == 0.0)
        .map_or(0.0, |(_, held)| held);
    ButtonVisual {
        glyph,
        glyph_darker: faded(visual.glyph_darker),
        scale: visual.scale + (TRAFFIC_PRESS.scale - 1.0) * held,
        dodge: visual.dodge + TRAFFIC_PRESS.dodge * held,
        ..visual
    }
}

fn strip(window: &Window) -> Option<Rectangle<i32, Logical>> {
    let strip = window.bar_in(window.geometry());
    (!strip.is_empty()).then_some(strip)
}

impl Effects {
    pub(super) fn push_bar(
        &self,
        renderer: &mut GlesRenderer,
        window: &Window,
        surface: Point<i32, Physical>,
        cut: &Cut,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let (Some(shape), Some(strip)) = (cut.window, strip(window)) else {
            return;
        };
        let bounds = shape.bounds;
        let strip = placed(strip, surface, bounds.loc, scale, cut.expansion);
        let tabs = tabs(window);
        let below = tabs.as_ref().is_some_and(|tabs| tabs.below);
        let far = bounds.loc + bounds.size.to_point();
        let bottom = strip.loc.y + strip.size.h;
        let (top, bottom) = match &tabs {
            Some(_) if below => (strip.loc.y, far.y),
            Some(_) => (bounds.loc.y.min(strip.loc.y), bottom),
            None => (bounds.loc.y, bottom),
        };
        let corner = Point::from((bounds.loc.x, top));
        let Some(bar) = Rectangle::from_extremities(corner, (far.x, bottom))
            .intersection(bounds)
            .filter(|bar| !bar.is_empty())
        else {
            return;
        };
        let mut drawn = window
            .user_data()
            .get_or_insert(RefCell::<Drawn>::default)
            .borrow_mut();
        let drawn = &mut *drawn;
        let made_for = cut.wallpaper.map(|wallpaper| (wallpaper, self.style));
        if drawn.tinted.as_ref().map(|(kept, _)| *kept) != made_for {
            drawn.tinted = made_for.zip(self.appearance).map(|(made_for, appearance)| {
                let tinted = appearance.behind_window(blur::wallpaper_color(made_for.0));
                (made_for, Look::new(&tinted))
            });
        }
        let look = drawn
            .tinted
            .as_ref()
            .map_or(&self.bar.look, |(_, look)| look);
        let pointer = window.lights().get();
        let input = TrafficInput {
            focused: cut.main,
            group_hovered: pointer.hovered() || (cut.main && look.glyphs_always_shown),
            pressed: pointer.pressed_visual(),
            zoom_supported: window.resizable(),
            fullscreen: is_full_screen(window),
            close_blocked: window.close_blocked().get(),
        };
        let fade = lights_fade(window);
        let seen = Some((input, cut.commit, fade));
        if drawn.seen != seen {
            drawn.seen = seen;
            drawn.commit.increment();
        }
        let point_size = scale * cut.expansion;
        let margin = f64::from(TRAFFIC_MARGIN);
        let hovered = visual(
            &look.lights,
            TrafficInput {
                group_hovered: true,
                ..input
            },
        );
        let visuals = visual(&look.lights, input);
        let width = f64::from(window.geometry().size.w);
        let layout = buttons(window, &look.layout);
        let (lights_left, lights_room) = match &tabs {
            Some(tabs) => tabs.lights_in(width, layout).unwrap_or_default(),
            None => (0.0, width),
        };
        let kinds = layout.kinds().iter().filter(|_| lights_room > 0.0);
        for (slot, &kind) in kinds.enumerate() {
            let index = TITLEBAR
                .buttons
                .order
                .iter()
                .position(|button| button.kind == kind)
                .expect("the layout only names buttons of the title bar's order");
            let visual = &fading(visuals[index], hovered[index], kind, fade);
            let (_, y, diameter) = button_rect(slot);
            let x = lights_left + layout.button_x(slot, lights_room);
            let side = pixels(diameter + 2.0 * margin, point_size);
            let light = Point::from((x - margin, y - margin)).upscale(point_size);
            let area = Rectangle::new(corner + light.to_i32_round(), Size::from((side, side)));
            let ink = match kind {
                ButtonKind::Maximize => &self.bar.zoom,
                ButtonKind::Minimize => &self.bar.minimize,
                ButtonKind::Close => &self.bar.close,
            };
            let light = self
                .bar
                .light(drawn.lights[slot].clone(), drawn.commit, area, visual, ink);
            frame.extend(CropRenderElement::from_element(light, scale, bar).map(Element::Light));
        }
        if let Some(tabs) = &tabs {
            let band = Band {
                corner,
                clip: bar,
                width,
                layout,
                look,
            };
            self.push_tabs(renderer, tabs, band, cut, scale, frame);
        } else if !is_full_screen(window) {
            self.push_bar_title(renderer, window, bar, cut, scale, frame);
        }
        let line = pixels(f64::from(HAIRLINE), point_size);
        let seam = if below { top } else { bottom - line };
        frame.push(Element::Solid(SolidColorRenderElement::new(
            drawn.separator.clone(),
            Rectangle::new((bar.loc.x, seam).into(), (bar.size.w, line).into()),
            cut.commit,
            look.separator.premultiplied(),
            Kind::Unspecified,
        )));
        let mut fill = Badge::new(
            drawn.fill.clone(),
            shape,
            match &tabs {
                Some(_) => look.band.premultiplied(),
                None => look.fill.premultiplied(),
            },
            Rgba::TRANSPARENT.premultiplied(),
            0.0,
            0.0,
            self.badge.clone(),
        );
        fill.commit = cut.commit;
        frame.extend(CropRenderElement::from_element(fill, scale, bar).map(Element::Veil));
    }

    pub fn push_thumbnail_bar(
        &self,
        window: &Window,
        placement: &Placement,
        thumbnail: Rectangle<i32, Physical>,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let origin = placement.desktop_offset;
        let surface = placement.geometry.loc.to_physical_precise_round(scale) + origin;
        let Some(area) = strip(window).and_then(|strip| {
            material_area(
                strip,
                surface,
                origin,
                thumbnail,
                scale,
                placement.expansion,
            )
        }) else {
            return;
        };
        let drawn = window
            .user_data()
            .get_or_insert(RefCell::<Drawn>::default)
            .borrow();
        frame.push(Element::Solid(SolidColorRenderElement::new(
            drawn.thumbnail.clone(),
            area,
            self.style,
            self.bar.look.fill.premultiplied(),
            Kind::Unspecified,
        )));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zoom_arrow_is_the_triangle_of_its_arc_centres_grown_by_the_corner_radius() {
        for triangle in TRAFFIC_GLYPHS.zoom {
            for (index, (x, y)) in arc_centres(triangle).into_iter().enumerate() {
                let (vertex_x, vertex_y) = triangle.0[index];
                for other in [1, 2] {
                    let (end_x, end_y) = triangle.0[(index + other) % 3];
                    let (side_x, side_y) = (end_x - vertex_x, end_y - vertex_y);
                    let across = side_x * (y - vertex_y) - side_y * (x - vertex_x);
                    let distance = across.abs() / side_x.hypot(side_y);
                    assert!((distance - TRAFFIC_GLYPHS.zoom_corner).abs() < 1e-4);
                }
            }
        }
    }
}
