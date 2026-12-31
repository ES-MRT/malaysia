use bk::theme::resolved;
use ctdesign::{Rgba, SYSTEM_COLORS, SYSTEM_COLORS_DARK};

pub(crate) const ORANGE: usize = 1;
pub(crate) const GREEN: usize = 3;
pub(crate) const BLUE: usize = 7;
pub(crate) const PURPLE: usize = 9;
pub(crate) const PINK: usize = 10;

pub(crate) fn scheme(light: Rgba, dark: Rgba) -> Rgba {
    resolved().scheme.pick([light, dark, dark])
}

pub(crate) fn tint(index: usize) -> ctdesign::Rgba {
    scheme(SYSTEM_COLORS[index], SYSTEM_COLORS_DARK[index])
}
