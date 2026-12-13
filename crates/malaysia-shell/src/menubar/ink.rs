use ctdesign::{
    MENUBAR_DARK_INK_ABOVE, MENUBAR_INK_OVER_DARK, MENUBAR_INK_OVER_LIGHT,
    MENUBAR_TITLE_OPEN_OVER_DARK, MENUBAR_TITLE_OPEN_OVER_LIGHT, Rgba,
};

// A clear bar (macOS 27, Reduce Transparency off) reads over the wallpaper's top: its ink and open-title pill.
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
    fn a_clear_bar_takes_dark_ink_over_a_light_wallpaper_and_white_over_a_dark_one() {
        let ink = |luma| ink_over_wallpaper(Some(luma)).map(|(ink, _)| ink);
        assert_eq!(ink(0.9), Some(MENUBAR_INK_OVER_LIGHT));
        assert_eq!(ink(0.1), Some(MENUBAR_INK_OVER_DARK));
        assert_eq!(ink_over_wallpaper(None), None);
    }

    #[test]
    fn the_sonoma_top_keeps_white_ink_as_on_macos_27() {
        let (ink, pill) = ink_over_wallpaper(Some(0.5178)).unwrap();
        assert_eq!(
            (ink, pill),
            (MENUBAR_INK_OVER_DARK, MENUBAR_TITLE_OPEN_OVER_DARK)
        );
    }
}
