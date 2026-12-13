use ctappearance::{Resolved, load_appearance, load_dominant, resolve};

pub fn appearance() -> Resolved {
    resolve(&load_appearance(), load_dominant(), false)
}
