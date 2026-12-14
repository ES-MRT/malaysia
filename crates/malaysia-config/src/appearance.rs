use ctappearance::{Resolved, lenient, load_appearance, load_dominant, resolve};
use serde::Deserialize;

pub fn appearance() -> Resolved {
    resolve(&load_appearance(), load_dominant(), false)
}

#[derive(Default, Deserialize)]
struct Glass {
    #[serde(rename = "NSGlassTintAmount", default, deserialize_with = "lenient")]
    tint_amount: f32,
}

pub fn glass_tinted() -> bool {
    ctappearance::load_domain::<Glass>("appearance").tint_amount >= 0.5
}
