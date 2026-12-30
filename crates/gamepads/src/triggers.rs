use config::Travel;

use crate::Kind;
use crate::codes::{BTN_TL2, BTN_TR2};

const SHORT: f32 = 0.5;
const SHORTEST: f32 = 0.25;

pub fn reach(kind: Kind, travel: Travel) -> f32 {
    match (kind, travel) {
        (Kind::Elite, Travel::Short) => SHORT,
        (Kind::Elite, Travel::Shortest) => SHORTEST,
        _ => 1.0,
    }
}

pub fn clicks_at_the_bottom(kind: Kind, code: u16) -> bool {
    kind == Kind::Steam2015 && matches!(code, BTN_TL2 | BTN_TR2)
}
