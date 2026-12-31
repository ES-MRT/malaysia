use bk::platform::GlassShape;
use bk::style::Palette;
use bk::theme::{color, over_glass, resolved, use_appearance};
use ctappearance::ColorScheme;
use ctdesign::{CORNER_MENU_BAR_EXTRA, MenuPalette, Rgba};
use design::{
    MENUBAR_CAPSULE_PANEL_RADIUS, MENUBAR_CAPSULE_PANEL_VEIL, MENUBAR_CAPSULE_RIM,
    MENUBAR_CAPSULE_RIM_STRONG_BELOW, MENUBAR_STATUS_ITEM_OPEN_OUTSET_X,
};
use freya_core::prelude::*;
use torin::prelude::Area;

use crate::shared::look::glass::{glass_shown, use_glass_effect};
use crate::shared::status::item::closes_on_escape;

#[derive(Clone, Copy)]
struct OnCapsule;

pub(crate) fn rim(bar_luma: Option<f32>, strong: Rgba) -> Rgba {
    match bar_luma {
        Some(luma) if luma < MENUBAR_CAPSULE_RIM_STRONG_BELOW => strong,
        _ => MENUBAR_CAPSULE_RIM,
    }
}

pub(crate) fn under(item: Area, width: f32) -> Area {
    let mut area = item;
    area.origin.x += (item.width() - width) / 2.0 + MENUBAR_STATUS_ITEM_OPEN_OUTSET_X;
    area
}

pub(crate) fn palette() -> MenuPalette {
    let menu = resolved().menu;
    match try_consume_context::<OnCapsule>() {
        Some(OnCapsule) => MenuPalette {
            shortcut_color: Palette::system().secondary_label,
            ..menu
        },
        None => over_glass(menu),
    }
}

pub(crate) fn panel((width, height): (f32, f32)) -> Rect {
    use_appearance(|config| config.color_scheme = ColorScheme::Dark);
    use_hook(|| provide_context(OnCapsule));
    let (shapes, radius, veil) = match glass_shown() {
        true => (
            vec![GlassShape {
                rect: (0, 0, width.ceil() as i32, height.ceil() as i32),
                radius: MENUBAR_CAPSULE_PANEL_RADIUS as u32,
                clip: None,
                clear: false,
            }],
            MENUBAR_CAPSULE_PANEL_RADIUS,
            MENUBAR_CAPSULE_PANEL_VEIL,
        ),
        false => (
            Vec::new(),
            CORNER_MENU_BAR_EXTRA.fitted,
            Rgba {
                a: 1.0,
                ..MENUBAR_CAPSULE_PANEL_VEIL
            },
        ),
    };
    use_glass_effect(shapes);
    rect()
        .expanded()
        .corner_radius(radius)
        .background(color(veil))
        .on_global_key_down(closes_on_escape)
}
