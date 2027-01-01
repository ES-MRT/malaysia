use std::any::Any;
use std::path::PathBuf;
use std::rc::Rc;

use bk::symbol::Image;
use freya_core::elements::image::ImageElement;
use freya_core::integration::{
    ACCESSIBILITY_ROOT_ID, AccentColor, CurrentWindowId, GlobalContexts, NavigationMode, Platform,
    PlatformWindow, PreferredTheme, Runner,
};
use freya_core::prelude::*;
use freya_engine::prelude::{
    EncodedImageFormat, FilterMode, MipmapMode, Paint, SamplingOptions, SkRect, raster_n32_premul,
};

use crate::shared::base::apps::{App, generic_icon};

const LEAST_PIXELS: u32 = 16;
const MOST_PIXELS: u32 = 512;

pub fn png(app_id: &str, pixels: u32) -> Vec<u8> {
    App::find(app_id)
        .and_then(|app| app.picture())
        .or_else(generic_icon)
        .and_then(|picture| drawn(picture, pixels.clamp(LEAST_PIXELS, MOST_PIXELS)))
        .unwrap_or_default()
}

fn drawn(picture: PathBuf, pixels: u32) -> Option<Vec<u8>> {
    let platform = Platform::new(|_| {});
    GlobalContexts::register().insert_context(platform.clone());
    let mut runner = Runner::new(|| rect().into_element());
    let window = runner.run_in(|| PlatformWindow {
        id: 0,
        focused_accessibility_id: State::create(ACCESSIBILITY_ROOT_ID),
        focused_accessibility_node: State::create(Default::default()),
        root_size: State::create(Default::default()),
        scale_factor: State::create(1.0),
        custom_scale_factor: State::create(1.0),
        navigation_mode: State::create(NavigationMode::default()),
        preferred_theme: State::create(PreferredTheme::default()),
        is_app_focused: State::create(false),
        accent_color: State::create(AccentColor::default()),
        sender: Rc::new(|_| {}),
    });
    platform.register_window(window);
    runner.provide_root_context(|| CurrentWindowId(0));
    let icon = Image::contents_of_file(picture)
        .size(pixels as f32)
        .app_icon();
    let Element::Element { element, .. } = runner.run_in(|| Element::from(icon)) else {
        return None;
    };
    let icon = (element.as_ref() as &dyn Any).downcast_ref::<ImageElement>()?;
    let mut surface = raster_n32_premul((pixels as i32, pixels as i32))?;
    surface.canvas().draw_image_rect_with_sampling_options(
        &icon.image_handle.image,
        None,
        SkRect::from_wh(pixels as f32, pixels as f32),
        SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear),
        &Paint::default(),
    );
    let png = surface
        .image_snapshot()
        .encode(None, EncodedImageFormat::PNG, None)?;
    Some(png.as_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_is_drawn_away_from_any_window_with_the_side_asked_for() {
        let picture = concat!(env!("CARGO_MANIFEST_DIR"), "/src/windows/dictation.svg");
        let png = drawn(picture.into(), 100).expect("a drawn icon");
        assert_eq!(bk::symbol::pixel_size(&png), Some((100, 100)));
    }
}
