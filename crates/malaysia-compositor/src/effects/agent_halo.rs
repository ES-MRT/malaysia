use smithay::utils::{Physical, Point, Rectangle, Size};

use super::badge::Badge;
use super::{Effects, pixels};
use crate::state::Element;

impl Effects {
    pub fn push_agent_halo(&self, at: Point<f64, Physical>, scale: f64, frame: &mut Vec<Element>) {
        let Some(appearance) = self.appearance else {
            return;
        };
        let diameter = pixels(
            f64::from(malaysia_design::CURSOR_AGENT_HALO_DIAMETER),
            scale,
        );
        let size = Size::from((diameter, diameter));
        let corner = at - size.to_f64().downscale(2.0).to_point();
        let color = ctdesign::Rgba {
            a: malaysia_design::CURSOR_AGENT_HALO_OPACITY,
            ..appearance.ring_accent
        };
        frame.push(Element::Badge(Badge::new(
            self.agent_halo.clone(),
            self.shape(
                Rectangle::new(corner.to_i32_round(), size),
                diameter as f32 / 2.0,
            ),
            color.premultiplied(),
            ctdesign::Rgba::TRANSPARENT.premultiplied(),
            0.0,
            0.0,
            self.badge.clone(),
        )));
    }
}
