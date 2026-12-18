use ctdesign::Rgba;
use malaysia_design::{
    MENUBAR_DARK_INK_ABOVE, MENUBAR_INK_OVER_DARK, MENUBAR_INK_OVER_LIGHT,
    MENUBAR_TITLE_OPEN_OVER_DARK, MENUBAR_TITLE_OPEN_OVER_LIGHT,
};

pub(super) fn ink_over_wallpaper(luma: Option<f32>) -> Option<(Rgba, Rgba)> {
    luma.map(|luma| match luma > MENUBAR_DARK_INK_ABOVE {
        true => (MENUBAR_INK_OVER_LIGHT, MENUBAR_TITLE_OPEN_OVER_LIGHT),
        false => (MENUBAR_INK_OVER_DARK, MENUBAR_TITLE_OPEN_OVER_DARK),
    })
}

#[cfg(test)]
mod ink_tests {
    use super::*;

    #[test]
    fn a_clear_bar_takes_dark_ink_over_a_light_wallpaper_and_white_over_a_dark_one_like_sonoma() {
        let ink = |luma| ink_over_wallpaper(Some(luma)).map(|(ink, _)| ink);
        assert_eq!(ink(0.9), Some(MENUBAR_INK_OVER_LIGHT));
        assert_eq!(ink(0.1), Some(MENUBAR_INK_OVER_DARK));
        assert_eq!(
            ink_over_wallpaper(Some(0.5178)),
            Some((MENUBAR_INK_OVER_DARK, MENUBAR_TITLE_OPEN_OVER_DARK))
        );
        assert_eq!(ink_over_wallpaper(None), None);
    }
}
