use std::f64::consts::TAU;
use std::sync::atomic::Ordering;
use std::time::Duration;

use smithay::utils::{Logical, Physical, Point, Rectangle, Size};

use super::badge::Badge;
use super::{Effects, pixels};
use crate::spring::REDUCED_MOTION;
use crate::state::Element;

pub const SIZE: f64 = design::DICTATION_SIGN_DIAMETER;
pub const HALO: f64 = design::DICTATION_SIGN_HALO_DIAMETER;

impl Effects {
    pub fn push_dictation(
        &self,
        at: Point<f64, Physical>,
        listened: Duration,
        scale: f64,
        frame: &mut Vec<Element>,
    ) -> bool {
        let Some(appearance) = self.appearance else {
            return false;
        };
        let still = REDUCED_MOTION.load(Ordering::Relaxed);
        let turn = listened.as_secs_f64() * 1000.0 / design::DICTATION_SIGN_PULSE_MS;
        let swell = if still {
            1.0
        } else {
            0.5 - 0.5 * (turn * TAU).cos()
        };

        let accent = appearance.ring_accent;
        let halo = ctdesign::Rgba {
            a: design::DICTATION_SIGN_HALO_OPACITY,
            ..accent
        };
        let round = |diameter: f64| {
            let side = pixels(diameter, scale);
            let size = Size::from((side, side));
            let corner = at - size.to_f64().downscale(2.0).to_point();
            Rectangle::new(corner.to_i32_round(), size)
        };
        let disc = round(SIZE);
        let figure = design::DICTATION_SIGN_FIGURE.map(|[x, y, width, height]| {
            let part = Rectangle::<f64, Logical>::new((x, y).into(), (width, height).into());
            let mut part = part.to_physical(scale).to_i32_round();
            part.loc += disc.loc;
            part
        });
        let ink = design::DICTATION_SIGN_INK;
        let inks = [ink, accent, accent, ink, ink, ink];
        let shapes = figure.into_iter().zip(inks);
        let round = [(disc, accent), (round(SIZE + (HALO - SIZE) * swell), halo)];
        for ((bounds, color), id) in shapes.chain(round).zip(&self.dictation) {
            let radius = bounds.size.w.min(bounds.size.h) as f32 / 2.0;
            frame.push(Element::Badge(Badge::new(
                id.clone(),
                self.shape(bounds, radius),
                color.premultiplied(),
                ctdesign::Rgba::TRANSPARENT.premultiplied(),
                0.0,
                0.0,
                self.badge.clone(),
            )));
        }
        !still
    }
}
