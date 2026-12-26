use malaysia_design as design;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::utils::{Logical, Point, Rectangle, Size};

use super::Effects;
use super::badge::Badge;
use super::label::centred;
use crate::assisted_keys::Hold;
use crate::state::Element;

const MAC_NAMES: [&str; 4] = ["⇧", "⌃", "⌥", "⌘"];
const NAMES: [&str; 4] = ["Shift", "Ctrl", "Alt", "Super"];
const LOOKS: [(ctdesign::Rgba, ctdesign::Rgba); 2] = [
    (design::STICKY_KEYS_FILL, design::STICKY_KEYS_INK),
    (
        design::STICKY_KEYS_LOCKED_FILL,
        design::STICKY_KEYS_LOCKED_INK,
    ),
];

impl Effects {
    pub fn push_sticky_keys(
        &self,
        renderer: &mut GlesRenderer,
        area: Rectangle<i32, Logical>,
        holds: [Hold; 4],
        mac: bool,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let names = if mac { MAC_NAMES } else { NAMES };
        let size =
            Size::<i32, Logical>::from((design::STICKY_KEYS_WIDTH, design::STICKY_KEYS_HEIGHT));
        let mut corner = Point::<i32, Logical>::from((
            area.loc.x + area.size.w - design::STICKY_KEYS_MARGIN - size.w,
            area.loc.y + design::STICKY_KEYS_MARGIN,
        ));
        let mut labels = self.labels.borrow_mut();
        for (index, hold) in holds.into_iter().enumerate().rev() {
            if hold == Hold::Off {
                continue;
            }
            let locked = usize::from(hold == Hold::Always);
            let (fill, ink) = LOOKS[locked];
            let tile = Rectangle::new(corner, size).to_physical_precise_round(scale);
            corner.x -= size.w + design::STICKY_KEYS_GAP;
            let text = labels.sticky_key(renderer, [index, locked], names[index], ink, scale);
            frame.extend(
                text.and_then(|text| text.element(centred(text.pixels, tile), tile, 1.0, scale)),
            );
            frame.push(Element::Badge(Badge::new(
                self.sticky_keys[index][locked].clone(),
                self.shape(tile, design::STICKY_KEYS_RADIUS * scale as f32),
                fill.premultiplied(),
                ctdesign::Rgba::TRANSPARENT.premultiplied(),
                0.0,
                0.0,
                self.badge.clone(),
            )));
        }
    }
}
