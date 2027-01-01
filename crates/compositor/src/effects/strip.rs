use std::f32::consts::FRAC_1_SQRT_2;

use config::SpaceLayout;
use ctdesign::{BoxShadow, Rgba};
use smithay::backend::renderer::element::solid::SolidColorRenderElement;
use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use smithay::backend::renderer::element::utils::CropRenderElement;
use smithay::backend::renderer::element::{Id, Kind};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::utils::CommitCounter;
use smithay::desktop::Space;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{FrameExtents, Logical, Physical, Point, Rectangle, Size};
use smithay::wayland::compositor::with_states;

use super::label::{Name, centred};
use super::{
    Backdrop, Badge, Clipped, Effects, Lines, Lining, Placement, Shadow, blur, material_area,
    pixels, round_edges, shadow, solid,
};
use crate::localize::tr;
use crate::protocols::color;
use crate::protocols::effects::{MAX_RECTS, committed};
use crate::state::Element;
use crate::windows::frame::Window;
use crate::workspaces::axis::Axis;
use crate::workspaces::desktops::MAX_DESKTOPS;
use crate::workspaces::expansion::Expansion;

struct ThumbnailMaterials([Id; MAX_RECTS]);

pub struct Chrome {
    bar: Id,
    line: Id,
    shadow: Id,
    pill: Id,
    add: [Id; 2],
    ring: Id,
    pub hover_ring: Id,
    pub ring_color: Rgba,
    close: Id,
    backdrops: [Id; MAX_DESKTOPS + 1],
    shades: [Id; MAX_DESKTOPS],
    reveal_frame: Id,
    seen_frame: [Id; 2],
    layouts: [[Id; MAX_DESKTOPS]; 2],
    placeholders: [Id; 2],
    placeholder_plus: [[Id; 2]; 2],
}

pub struct LayoutButton {
    pub index: usize,
    pub area: Rectangle<i32, Physical>,
    pub layout: SpaceLayout,
    pub own: bool,
}

fn name_of(layout: SpaceLayout) -> &'static str {
    match layout {
        SpaceLayout::Floating => tr!("layout-floating"),
        SpaceLayout::MainAndStack => tr!("layout-main-and-stack"),
        SpaceLayout::Columns => tr!("layout-columns"),
        SpaceLayout::Grid => tr!("layout-grid"),
        SpaceLayout::Spiral => tr!("layout-spiral"),
        SpaceLayout::Ribbon => tr!("layout-ribbon"),
        SpaceLayout::Tabs => tr!("layout-tabs"),
        SpaceLayout::FloatingTabs => tr!("layout-floating-tabs"),
        SpaceLayout::OneAtATime => tr!("layout-one-at-a-time"),
    }
}

impl Chrome {
    pub fn new() -> Chrome {
        Chrome {
            bar: Id::new(),
            line: Id::new(),
            shadow: Id::new(),
            pill: Id::new(),
            add: [Id::new(), Id::new()],
            ring: Id::new(),
            hover_ring: Id::new(),
            ring_color: ctdesign::ACCENTS[0].colors(false, false).ring,
            close: Id::new(),
            backdrops: std::array::from_fn(|_| Id::new()),
            shades: std::array::from_fn(|_| Id::new()),
            reveal_frame: Id::new(),
            seen_frame: [Id::new(), Id::new()],
            layouts: std::array::from_fn(|_| std::array::from_fn(|_| Id::new())),
            placeholders: [Id::new(), Id::new()],
            placeholder_plus: std::array::from_fn(|_| [Id::new(), Id::new()]),
        }
    }
}

fn plus_bars(centre: Point<f64, Physical>, scale: f64) -> [Rectangle<i32, Physical>; 2] {
    let arm = pixels(f64::from(design::SPACES_ADD_SIZE), scale);
    let stroke = f64::from(design::SPACES_ADD_STROKE) * scale;
    let inset = ((f64::from(arm) - stroke) / 2.0).round() as i32;
    let stroke = arm - 2 * inset;
    let half = f64::from(arm) / 2.0;
    let corner = (centre - Point::from((half, half))).to_i32_round();
    [
        Rectangle::new(corner + Point::from((0, inset)), (arm, stroke).into()),
        Rectangle::new(corner + Point::from((inset, 0)), (stroke, arm).into()),
    ]
}

impl Effects {
    pub fn push_strip_controls(
        &self,
        ring: Option<Rectangle<i32, Physical>>,
        close: Option<(Point<f64, Physical>, bool)>,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        if let Some((centre, pressed)) = close {
            let color = if pressed {
                design::SPACES_CLOSE_PRESSED_COLOR
            } else {
                design::SPACES_CLOSE_COLOR
            };
            let size = pixels(f64::from(design::SPACES_CLOSE_SIZE), scale);
            let half = f64::from(size) / 2.0;
            let bounds = Rectangle::new(
                (centre - Point::from((half, half))).to_i32_round(),
                (size, size).into(),
            );
            let mut badge = Badge::new(
                self.strip.close.clone(),
                self.shape(bounds, half as f32),
                color.premultiplied(),
                design::SPACES_CLOSE_CROSS_COLOR.premultiplied(),
                design::SPACES_CLOSE_CROSS_SIZE as f32 * scale as f32 * FRAC_1_SQRT_2,
                design::SPACES_CLOSE_CROSS_STROKE * scale as f32,
                self.badge.clone(),
            );
            badge.commit = usize::from(pressed).into();
            frame.push(Element::Badge(badge));
        }
        if let Some(thumbnail) = ring {
            let gap = pixels(f64::from(design::SPACES_RING_GAP), scale);
            let bounds = thumbnail + FrameExtents::new(gap, gap, gap, gap);
            frame.push(Element::Lines(Lines::new(
                self.strip.ring.clone(),
                self.style,
                self.shape(bounds, 0.0),
                pixels(f64::from(design::SPACES_RING_WIDTH), scale),
                Lining::plain(self.strip.ring_color, Rgba::TRANSPARENT),
                self.lines.clone(),
            )));
        }
    }

    pub fn push_thumbnail(
        &self,
        renderer: &mut GlesRenderer,
        surface: &WlSurface,
        placement: Placement,
        thumbnail: Rectangle<i32, Physical>,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let Placement {
            geometry,
            desktop_offset,
            expansion,
            ..
        } = placement;
        let location = geometry.loc.to_physical_precise_round(scale) + desktop_offset;
        let shape = self.shape(thumbnail, 0.0);
        let decoding = with_states(surface, color::decoding);
        let tree = render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<_>>(
            renderer,
            surface,
            location,
            scale,
            1.0,
            Kind::Unspecified,
        );
        frame.extend(tree.into_iter().filter_map(|surface| {
            let clipped = Clipped {
                surface,
                shape,
                origin: desktop_offset,
                factor: expansion,
                decoding,
                program: self.clip.clone(),
                fill: self.badge.clone(),
            };
            CropRenderElement::from_element(clipped, scale, thumbnail).map(Element::Thumbnail)
        }));
        with_states(surface, |states| {
            let effect = committed(states);
            let Some(kind) = effect.kind else {
                return;
            };
            let ids = &states
                .data_map
                .get_or_insert(|| ThumbnailMaterials(std::array::from_fn(|_| Id::new())))
                .0;
            for (rect, id) in effect.rects.into_iter().zip(ids) {
                let Some(area) =
                    material_area(rect, location, desktop_offset, thumbnail, scale, expansion)
                else {
                    continue;
                };
                frame.push(Element::Solid(SolidColorRenderElement::new(
                    id.clone(),
                    area,
                    self.style,
                    self.material(kind)
                        .flat(self.transparency_reduced)
                        .premultiplied(),
                    Kind::Unspecified,
                )));
            }
        });
    }

    pub fn push_desktop_names<'a>(
        &self,
        renderer: &mut GlesRenderer,
        cells: impl Iterator<Item = (usize, Rectangle<i32, Physical>, Name<'a>, f32)>,
        grown: bool,
        bar: Rectangle<i32, Physical>,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let gap = pixels(f64::from(design::SPACES_LABEL_GAP), scale);
        let inset = pixels(f64::from(design::SPACES_LABEL_PILL_RADIUS), scale);
        let mut labels = self.labels.borrow_mut();
        for (slot, cell, name, opacity) in cells {
            let limit = cell.size.w - 2 * inset;
            let Some(text) = labels.desktop_name(
                renderer,
                slot,
                (name, self.edges.strip_inks.label),
                grown,
                limit,
                scale,
            ) else {
                continue;
            };
            let mut location = centred(text.pixels, cell);
            if grown {
                location.y = cell.loc.y + cell.size.h + gap;
            }
            frame.extend(text.element(location, bar, opacity, scale));
        }
    }

    pub fn push_layout_buttons(
        &self,
        renderer: &mut GlesRenderer,
        buttons: impl Iterator<Item = LayoutButton>,
        bar: Rectangle<i32, Physical>,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let radius = design::SPACES_LABEL_PILL_RADIUS * scale as f32;
        let mut labels = self.labels.borrow_mut();
        for button in buttons {
            let Some(clip) = button.area.intersection(bar) else {
                continue;
            };
            let (ink, fill) = match button.own {
                true => (
                    design::SPACES_LAYOUT_BUTTON_OWN_INK,
                    self.strip.ring_color.premultiplied(),
                ),
                false => (self.edges.strip_inks.label, self.edges.strip_inks.pill),
            };
            let limit = button.area.size.w - 2 * radius.round() as i32;
            let name = (name_of(button.layout), ink);
            if let Some(text) = labels.layout_name(renderer, button.index, name, limit, scale) {
                let location = centred(text.pixels, button.area);
                frame.extend(text.element(location, clip, 1.0, scale));
            }
            let mut pill = Badge::new(
                self.strip.layouts[usize::from(button.own)][button.index].clone(),
                self.shape(clip, radius),
                fill,
                Rgba::TRANSPARENT.premultiplied(),
                0.0,
                0.0,
                self.badge.clone(),
            );
            pill.commit = self.style;
            frame.push(Element::Badge(pill));
        }
    }

    pub fn push_shade(
        &self,
        index: usize,
        area: Rectangle<i32, Physical>,
        shown: f32,
        frame: &mut Vec<Element>,
    ) {
        if shown <= 0.0 {
            return;
        }
        let color = design::DESKTOP_SHADE;
        let color = ctdesign::Rgba {
            a: color.a * shown,
            ..color
        };
        frame.push(Element::Solid(SolidColorRenderElement::new(
            self.strip.shades[index].clone(),
            area,
            (color.a * f32::from(u8::MAX)) as usize,
            color.premultiplied(),
            Kind::Unspecified,
        )));
    }

    pub fn push_reveal_frame(
        &self,
        screen: Rectangle<i32, Physical>,
        bar: i32,
        shown: f32,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        if shown <= 0.0 {
            return;
        }
        let margin = pixels(f64::from(design::EXPANSION_REVEAL_FRAME), scale);
        let top = pixels(f64::from(bar), scale).max(margin);
        let desktop = screen - FrameExtents::new(margin, margin, top, margin);
        let radius = design::EXPANSION_REVEAL_FRAME_CORNER * scale as f32;
        let past_the_corners = 2 * top + radius.ceil() as i32;
        let mut lines = Lines::new(
            self.strip.reveal_frame.clone(),
            ((shown * f32::from(u8::MAX)) as usize).into(),
            self.shape(desktop, radius),
            past_the_corners,
            Lining::plain(design::EXPANSION_REVEAL_FRAME_COLOR, Rgba::TRANSPARENT),
            self.lines.clone(),
        );
        lines.opacity = shown;
        frame.push(Element::Lines(lines));
    }

    pub fn push_seen_frame(
        &self,
        expansion: &Expansion,
        desktop: &Space<Window>,
        screen: Rectangle<i32, Logical>,
        offset: Point<i32, Physical>,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let shown = expansion.progress.value.clamp(0.0, 1.0) as f32;
        let mut parts = expansion.seen_parts(desktop).filter(|_| shown > 0.0);
        let Some(mut seen) = parts.find(|part| part.overlaps(screen.to_f64())) else {
            return;
        };
        seen.loc -= screen.loc.to_f64();
        let mut seen = round_edges(seen.to_physical(scale));
        seen.loc += offset;
        let commit = CommitCounter::from((shown * f32::from(u8::MAX)) as usize);
        let width = pixels(f64::from(design::EXPANSION_SEEN_FRAME_WIDTH), scale);
        let line = pixels(f64::from(ctdesign::FRAME_LINE_WIDTH), scale);
        let gap = pixels(f64::from(design::EXPANSION_SEEN_FRAME_GAP), scale);
        let radius = design::EXPANSION_SEEN_FRAME_RADIUS * scale as f32;
        let rings = [
            (gap, width, design::EXPANSION_SEEN_FRAME_COLOR),
            (gap + width, line, design::EXPANSION_SEEN_FRAME_EDGE),
        ];
        for (id, (gap, width, color)) in self.strip.seen_frame.iter().zip(rings) {
            let bounds = seen + FrameExtents::new(gap, gap, gap, gap);
            let mut ring = Lines::new(
                id.clone(),
                commit,
                self.shape(bounds, radius + gap as f32),
                width,
                Lining::plain(color, Rgba::TRANSPARENT),
                self.lines.clone(),
            );
            ring.opacity = shown;
            frame.push(Element::Lines(ring));
        }
    }

    pub fn push_backdrop(
        &self,
        index: usize,
        area: Rectangle<i32, Physical>,
        full_screen: bool,
        frame: &mut Vec<Element>,
    ) {
        let color = if full_screen {
            design::FULL_SCREEN_BACKGROUND
        } else {
            design::DESKTOP_BACKGROUND
        };
        frame.push(Element::Solid(SolidColorRenderElement::new(
            self.strip.backdrops[index].clone(),
            area,
            usize::from(full_screen),
            color.premultiplied(),
            Kind::Unspecified,
        )));
    }

    pub fn push_placeholder(
        &self,
        which: usize,
        share: Rectangle<i32, Physical>,
        clip: Rectangle<i32, Physical>,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let centre = share.loc.to_f64() + share.size.to_f64().downscale(2.0).to_point();
        for (id, bar) in self.strip.placeholder_plus[which]
            .iter()
            .zip(plus_bars(centre, scale))
        {
            if let Some(bar) = bar.intersection(clip) {
                frame.push(solid(id, bar, design::SPACES_SPLIT_PLACEHOLDER_PLUS));
            }
        }
        let Some(share) = share.intersection(clip) else {
            return;
        };
        let mut placeholder = Badge::new(
            self.strip.placeholders[which].clone(),
            self.shape(share, 0.0),
            design::SPACES_SPLIT_PLACEHOLDER_LEFT.premultiplied(),
            Rgba::TRANSPARENT.premultiplied(),
            0.0,
            0.0,
            self.badge.clone(),
        );
        placeholder.fade_to(design::SPACES_SPLIT_PLACEHOLDER_RIGHT.premultiplied());
        frame.push(Element::Badge(placeholder));
    }

    pub fn push_strip_marks(
        &self,
        add: Point<f64, Physical>,
        pill: Option<Rectangle<i32, Physical>>,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        for (id, bar) in self.strip.add.iter().zip(plus_bars(add, scale)) {
            frame.push(solid(id, bar, self.edges.strip_inks.add));
        }
        if let Some(pill) = pill {
            frame.push(Element::Badge(Badge::new(
                self.strip.pill.clone(),
                self.shape(pill, design::SPACES_LABEL_PILL_RADIUS * scale as f32),
                self.edges.strip_inks.pill,
                Rgba::TRANSPARENT.premultiplied(),
                0.0,
                0.0,
                self.badge.clone(),
            )));
        }
    }

    pub fn push_strip_bar(
        &self,
        strip: Rectangle<i32, Physical>,
        axis: Axis,
        open: bool,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let line = pixels(f64::from(ctdesign::FRAME_LINE_WIDTH), scale);
        if open {
            frame.push(solid(
                &self.strip.line,
                Rectangle::new(
                    strip.loc + axis.point(0, axis.breadth(strip.size)),
                    axis.size(axis.length(strip.size), line),
                ),
                design::SPACES_STRIP_LINE,
            ));
        }
        let material = self.edges.strip;
        frame.push(
            match self.backdrop.as_ref().filter(|_| material.veil.a < 1.0) {
                Some(programs) => Element::Backdrop(Backdrop {
                    id: self.strip.bar.clone(),
                    commit: self.style,
                    area: strip,
                    shape: self.shape(strip, 0.0),
                    material,
                    trim: blur::NO_TRIM,
                    scale,
                    opacity: 1.0,
                    programs: programs.clone(),
                    probe: None,
                }),
                None => solid(
                    &self.strip.bar,
                    strip,
                    material.flat(self.transparency_reduced),
                ),
            },
        );
        if !open {
            return;
        }
        let (beyond, past): (Size<i32, Physical>, Size<i32, Physical>) =
            (axis.size(axis.length(strip.size), 0), axis.size(0, line));
        let wider =
            strip + FrameExtents::new(beyond.w, beyond.w + past.w, beyond.h, beyond.h + past.h);
        let shadow = shadow::scaled(design::SPACES_STRIP_SHADOW, scale);
        let thrown: Size<f32, Physical> = axis.size(0.0, shadow.y_offset);
        frame.push(Element::Shadow(Shadow::new(
            self.strip.shadow.clone(),
            CommitCounter::default(),
            self.shape(wider, 0.0),
            0,
            BoxShadow {
                y_offset: thrown.h,
                ..shadow
            },
            thrown.w,
            self.shadow.clone(),
        )));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bars_of_the_plus_cross_at_their_middles_with_the_stroke_within_a_pixel_at_every_scale() {
        for scale in [1.0, 1.25, 1.5, 5.0 / 3.0, 1.75, 2.0, 2.25, 2.5, 3.0] {
            let [across, down] = plus_bars(Point::from((1000.3, 19.5 * scale)), scale);
            assert_eq!(
                2 * across.loc.x + across.size.w,
                2 * down.loc.x + down.size.w
            );
            assert_eq!(
                2 * across.loc.y + across.size.h,
                2 * down.loc.y + down.size.h
            );
            let stroke = f64::from(design::SPACES_ADD_STROKE) * scale;
            assert!((f64::from(across.size.h) - stroke).abs() <= 1.0, "{scale}");
        }
    }
}
