mod battery;
mod calendar;
mod clock;
mod desktop;
mod gallery;
mod place;

pub use desktop::{edit, run};

use bk::prelude::Palette;
use bk::style::continuous_corner;
use bk::theme::{color, resolved, use_appearance};
use ctappearance::backdrop::ink_on;
use ctappearance::icon_style::IconStyle;
use ctappearance::{AppearanceConfig, ColorScheme, Resolved};
use ctdesign::Rgba;
use freya_core::prelude::*;
use malaysia_config::{WidgetKind, WidgetSize};
use malaysia_design::{WIDGET_GAP, WIDGET_PADDING, WIDGET_SMALL};
use torin::prelude::{Size, Size2D};

use crate::localize::tr;
use crate::menubar::control_center::{GREEN, tint};

fn points(size: WidgetSize) -> Size2D {
    let width = match size {
        WidgetSize::Small => WIDGET_SMALL,
        WidgetSize::Medium => 2.0 * WIDGET_SMALL + WIDGET_GAP,
    };
    Size2D::new(width, WIDGET_SMALL)
}

fn title(kind: WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Calendar => tr!("calendar"),
        WidgetKind::Clock => tr!("widget-clock"),
        WidgetKind::Battery => tr!("battery"),
    }
}

fn size_title(size: WidgetSize) -> &'static str {
    match size {
        WidgetSize::Small => tr!("cc-size-small"),
        WidgetSize::Medium => tr!("cc-size-medium"),
    }
}

fn keeps_one_color(style: IconStyle) -> bool {
    matches!(style, IconStyle::Clear | IconStyle::Tinted)
}

fn follow_icon_style(config: &mut AppearanceConfig) {
    let was_dark = config.color_scheme.is_dark();
    let dark = config.icon_style.dark(config.icon_tone, was_dark);
    if config.icon_style != IconStyle::Default && dark != was_dark {
        config.color_scheme = match dark {
            true => ColorScheme::Dark,
            false => ColorScheme::Light,
        };
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Tones {
    background: Rgba,
    label: Rgba,
    secondary: Rgba,
    fill: Rgba,
    good: Rgba,
    accent: Rgba,
    on_accent: Rgba,
}

impl Tones {
    fn full() -> Tones {
        let palette = Palette::system();
        Tones {
            background: palette.content_background,
            label: palette.label,
            secondary: palette.secondary_label,
            fill: palette.system_fill,
            good: tint(GREEN),
            accent: palette.destructive,
            on_accent: palette.on_accent,
        }
    }

    fn one_color() -> Tones {
        let current = resolved();
        let glass_is_dark = consume_root_context::<State<Resolved>>()
            .read()
            .scheme
            .is_dark();
        let opaque = current.reduce_transparency || current.scheme.is_dark() != glass_is_dark;
        let ink = match current.icon_style {
            IconStyle::Tinted => current.icon_tint,
            _ => current.menu.glass_fg,
        };
        Tones {
            background: match opaque {
                true => current.surfaces.content,
                false => Rgba::TRANSPARENT,
            },
            label: ink,
            secondary: current.menu.glass_shortcut_color,
            fill: Palette::system().system_fill,
            good: ink,
            accent: ink,
            on_accent: ink_on(ink),
        }
    }

    fn toward(self, other: Tones, amount: f32) -> Tones {
        Tones {
            background: self.background.blend(other.background, amount),
            label: self.label.blend(other.label, amount),
            secondary: self.secondary.blend(other.secondary, amount),
            fill: self.fill.blend(other.fill, amount),
            good: self.good.blend(other.good, amount),
            accent: self.accent.blend(other.accent, amount),
            on_accent: self.on_accent.blend(other.on_accent, amount),
        }
    }
}

#[derive(PartialEq)]
pub struct WidgetView {
    pub kind: WidgetKind,
    pub size: WidgetSize,
    pub dimmed: f32,
    pub plate: Option<Rgba>,
    pub radius: f32,
}

impl Component for WidgetView {
    fn render(&self) -> impl IntoElement {
        let on_plate = self.plate.is_some();
        use_appearance(move |config| {
            if !on_plate {
                follow_icon_style(config);
            }
        });
        let one_color = !on_plate && keeps_one_color(resolved().icon_style);
        let dimmed = if one_color { 1.0 } else { self.dimmed };
        let tones = Tones::full().toward(Tones::one_color(), dimmed);
        let size = self.size;
        let points = points(size);
        rect()
            .a11y_role(AccessibilityRole::Group)
            .a11y_alt(title(self.kind))
            .width(Size::px(points.width))
            .height(Size::px(points.height))
            .padding(WIDGET_PADDING)
            .corner_radius(continuous_corner(self.radius))
            .background(color(self.plate.unwrap_or(tones.background)))
            .child(match self.kind {
                WidgetKind::Calendar => calendar::Calendar { size, tones }.into_element(),
                WidgetKind::Clock => clock::Clock { tones }.into_element(),
                WidgetKind::Battery => battery::Battery { size, tones }.into_element(),
            })
    }
}
