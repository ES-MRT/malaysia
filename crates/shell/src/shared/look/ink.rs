use config::{Change, ScreenFrame};
use ctappearance::Resolved;
use ctdesign::Rgba;
use design::{
    MENUBAR_DARK_INK_ABOVE, MENUBAR_INK_OVER_DARK, MENUBAR_INK_OVER_LIGHT,
    MENUBAR_TITLE_OPEN_OVER_DARK, MENUBAR_TITLE_OPEN_OVER_LIGHT, SCREEN_FRAME_DARK_INK_ABOVE,
};
use freya_core::prelude::*;
use futures_channel::mpsc::unbounded;
use futures_util::StreamExt;

use crate::shared::base::bus::domain_changes;

pub(crate) fn ink_over_wallpaper(luma: Option<f32>) -> Option<(Rgba, Rgba)> {
    luma.map(|luma| inks(luma > MENUBAR_DARK_INK_ABOVE))
}

pub(crate) fn ink_over_screen_frame(luma: f32) -> (Rgba, Rgba) {
    inks(luma > SCREEN_FRAME_DARK_INK_ABOVE)
}

fn inks(over_light: bool) -> (Rgba, Rgba) {
    match over_light {
        true => (MENUBAR_INK_OVER_LIGHT, MENUBAR_TITLE_OPEN_OVER_LIGHT),
        false => (MENUBAR_INK_OVER_DARK, MENUBAR_TITLE_OPEN_OVER_DARK),
    }
}

pub(crate) fn luma_over_wallpaper(tint: Rgba, wallpaper: Option<f32>) -> f32 {
    let own = tint.luma();
    wallpaper.map_or(own, |luma| own * tint.a + luma * (1.0 - tint.a))
}

pub(crate) fn screen_frame_luma(
    frame: &ScreenFrame,
    resolved: &Resolved,
    wallpaper: Option<f32>,
) -> f32 {
    let tint = frame.surface.tint(
        resolved.accent,
        ctappearance::load_dominant(),
        resolved.reduce_transparency,
    );
    luma_over_wallpaper(tint, wallpaper)
}

pub(crate) fn use_screen_frame() -> State<ScreenFrame> {
    let mut frame = use_state(ScreenFrame::load);
    use_hook(|| {
        spawn(async move {
            let mut changes = domain_changes(ScreenFrame::DOMAIN);
            while changes.next().await.is_some() {
                frame.set_if_modified(ScreenFrame::load());
            }
        })
    });
    frame
}

pub(crate) fn use_bar_luma() -> State<Option<f32>> {
    let bar_luma = use_state(ctappearance::load_bar_luma);
    use_hook(|| {
        spawn(async move {
            follow_bar_luma(bar_luma).await;
        })
    });
    bar_luma
}

async fn follow_bar_luma(mut bar_luma: State<Option<f32>>) {
    let (changed, mut changes) = unbounded();
    config::subscribe(move |change| {
        if let Change::Appearance(appearance) = change {
            let _ = changed.unbounded_send(appearance.bar_luma);
        }
    });
    bar_luma.set_if_modified(ctappearance::load_bar_luma());
    while let Some(luma) = changes.next().await {
        bar_luma.set_if_modified(luma);
    }
}

#[cfg(test)]
mod ink_tests {
    use super::*;
    use design::{SCREEN_FRAME_LIGHT, SCREEN_FRAME_OPACITY, SPACES_STRIP_TINT};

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

    #[test]
    fn the_ink_over_the_frame_follows_the_frame_mixed_with_the_wallpaper_behind_it() {
        let ink = |tint, luma| ink_over_screen_frame(luma_over_wallpaper(tint, luma));
        let light = Rgba {
            a: SCREEN_FRAME_OPACITY,
            ..SCREEN_FRAME_LIGHT
        };
        let (over_light, over_dark) = (inks(true), inks(false));
        assert_eq!(ink(light, Some(0.1)), over_light);
        assert_eq!(ink(light, None), over_light);
        assert_eq!(ink(SCREEN_FRAME_LIGHT, Some(0.1)), over_light);
        assert_eq!(ink(SPACES_STRIP_TINT, Some(0.5)), over_dark);
    }
}
