use ctappearance::{Resolved, load_appearance, load_dominant, resolve};
use serde::Deserialize;

pub fn appearance() -> Resolved {
    resolve(&load_appearance(), load_dominant(), false)
}

#[derive(Default, Deserialize)]
struct Glass {
    #[serde(rename = "NSGlassTintAmount", default)]
    tint_amount: f32,
}

pub fn glass_tinted() -> bool {
    crate::load::<Glass>("appearance").tint_amount >= 0.5
}
