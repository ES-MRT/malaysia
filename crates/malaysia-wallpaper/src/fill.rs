use malaysia_config::WallpaperScale;

pub fn uv_window(scale: WallpaperScale, image: (u32, u32), surface: (u32, u32)) -> [f32; 4] {
    let width_ratio = surface.0 as f32 / image.0 as f32;
    let height_ratio = surface.1 as f32 / image.1 as f32;
    let shown = match scale {
        WallpaperScale::Stretch => return [0.0, 0.0, 1.0, 1.0],
        WallpaperScale::Fill => width_ratio.max(height_ratio),
        WallpaperScale::Fit => width_ratio.min(height_ratio),
        WallpaperScale::Center => 1.0,
    };
    let width = width_ratio / shown;
    let height = height_ratio / shown;
    [(1.0 - width) / 2.0, (1.0 - height) / 2.0, width, height]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_loses_the_centred_margins_the_screen_shape_leaves_out() {
        let fill = WallpaperScale::Fill;
        assert_eq!(
            uv_window(fill, (100, 100), (200, 100)),
            [0.0, 0.25, 1.0, 0.5]
        );
        assert_eq!(
            uv_window(fill, (100, 100), (100, 200)),
            [0.25, 0.0, 0.5, 1.0]
        );
        assert_eq!(
            uv_window(fill, (3840, 2160), (1920, 1080)),
            [0.0, 0.0, 1.0, 1.0]
        );
    }

    #[test]
    fn fit_leaves_bands_beside_a_square_picture_on_a_wide_screen() {
        let window = uv_window(WallpaperScale::Fit, (100, 100), (200, 100));
        assert_eq!(window, [-0.5, 0.0, 2.0, 1.0]);
    }

    #[test]
    fn center_shows_one_picture_pixel_per_screen_pixel() {
        let window = uv_window(WallpaperScale::Center, (400, 200), (200, 100));
        assert_eq!(window, [0.25, 0.25, 0.5, 0.5]);
    }

    #[test]
    fn stretch_shows_the_whole_picture_whatever_the_screen() {
        let window = uv_window(WallpaperScale::Stretch, (100, 100), (300, 100));
        assert_eq!(window, [0.0, 0.0, 1.0, 1.0]);
    }
}
