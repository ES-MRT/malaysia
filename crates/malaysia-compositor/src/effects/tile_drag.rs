use ctdesign::BoxShadow;
use malaysia_design as design;
use smithay::output::Output;
use smithay::utils::{FrameExtents, Logical, Rectangle};

use super::badge::Badge;
use super::lines::{Lines, Lining};
use super::shadow::{self, Shadow};
use super::{Effects, pixels};
use crate::state::{Element, Row};

const SHADOW: BoxShadow = BoxShadow {
    sigma: design::TILE_HANDLE_SHADOW_SIGMA,
    y_offset: 0.0,
    opacity: design::TILE_HANDLE_SHADOW_OPACITY,
};

impl Effects {
    pub fn push_tile_drag(&self, row: &Row, output: &Output, frame: &mut Vec<Element>) {
        let desktop = &row.desktops[row.current];
        let Some(screen) = desktop
            .output_geometry(output)
            .filter(|_| row.expansion.progress.value <= 0.0 && row.slide.is_none())
        else {
            return;
        };
        let scale = output.current_scale().fractional_scale();
        let placed = |area: Rectangle<i32, Logical>| {
            Rectangle::new(area.loc - screen.loc, area.size).to_physical_precise_round(scale)
        };
        let clear = ctdesign::Rgba::TRANSPARENT;
        let [line, fill, handle, handle_shadow] = &self.tile_drag;
        if let Some((target, opacity)) = row.tile_drag.preview.drawn()
            && target.overlaps(screen)
        {
            let width = pixels(f64::from(design::TILE_PREVIEW_LINE), scale);
            let inside = placed(*target) + FrameExtents::new(-width, -width, -width, -width);
            let radius = design::TILE_PREVIEW_RADIUS * scale as f32 - width as f32;
            let shape = self.shape(inside, radius);
            let commit = ((opacity * 255.0) as usize).into();
            let mut lines = Lines::new(
                line.clone(),
                commit,
                shape,
                width,
                Lining::plain(design::TILE_PREVIEW_COLOR, clear),
                self.lines.clone(),
            );
            lines.opacity = opacity;
            let mut fill = Badge::new(
                fill.clone(),
                shape,
                design::TILE_PREVIEW_FILL.premultiplied(),
                clear.premultiplied(),
                0.0,
                0.0,
                self.badge.clone(),
            );
            fill.commit = commit;
            fill.opacity = opacity;
            frame.extend([Element::Lines(lines), Element::Badge(fill)]);
        }
        if let Some((seam, opacity)) = row.tile_drag.handle.drawn()
            && let Some(area) = seam.handle(desktop).filter(|area| area.overlaps(screen))
        {
            let area: Rectangle<i32, _> = placed(area);
            let shape = self.shape(area, area.size.w.min(area.size.h) as f32 / 2.0);
            let commit = ((opacity * 255.0) as usize).into();
            let mut pill = Badge::new(
                handle.clone(),
                shape,
                design::TILE_HANDLE_COLOR.premultiplied(),
                clear.premultiplied(),
                0.0,
                0.0,
                self.badge.clone(),
            );
            pill.commit = commit;
            pill.opacity = opacity;
            let mut under = Shadow::new(
                handle_shadow.clone(),
                commit,
                shape,
                0,
                shadow::scaled(SHADOW, scale),
                0.0,
                self.shadow.clone(),
            );
            under.opacity *= opacity;
            frame.extend([Element::Badge(pill), Element::Shadow(under)]);
        }
    }
}
