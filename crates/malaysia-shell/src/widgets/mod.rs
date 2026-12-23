mod battery;
mod calendar;
mod clock;
mod desktop;
mod forecast;
mod gallery;
pub(crate) mod menu;
mod photos;
mod place;
mod weather;

pub use desktop::{Editing, ask, edit, run};
pub(crate) use place::flowed;

use bk::prelude::Palette;
use bk::style::continuous_corner;
use bk::theme::{color, resolved, use_appearance};
use ctappearance::backdrop::ink_on;
use ctappearance::icon_style::IconStyle;
use ctappearance::{AppearanceConfig, ColorScheme, Resolved};
use ctdesign::Rgba;
use freya_core::prelude::*;
use malaysia_config::{Widget, WidgetKind, WidgetSize};
use malaysia_design::{
    NOTIFICATION_WIDTH, WIDGET_CLOCK_DAY, WIDGET_CLOCK_NIGHT, WIDGET_GAP, WIDGET_INSET,
    WIDGET_PADDING, WIDGET_SMALL,
};
use torin::prelude::{Size, Size2D};

use crate::localize::tr;
use crate::menubar::control_center::{GREEN, tint};

pub(crate) fn points(size: WidgetSize) -> Size2D {
    let double = 2.0 * WIDGET_SMALL + WIDGET_GAP;
    match size {
        WidgetSize::Small => Size2D::new(WIDGET_SMALL, WIDGET_SMALL),
        WidgetSize::Medium => Size2D::new(double, WIDGET_SMALL),
        WidgetSize::Large => Size2D::new(double, double),
        WidgetSize::ExtraLarge => Size2D::new(2.0 * double + WIDGET_GAP, double),
    }
}

fn fits_notification_center(size: WidgetSize) -> bool {
    points(size).width <= NOTIFICATION_WIDTH
}

fn title(kind: WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Battery => tr!("widget-battery"),
        WidgetKind::Calendar => tr!("widget-month"),
        WidgetKind::Date => tr!("widget-date"),
        WidgetKind::Clock => tr!("widget-clock"),
        WidgetKind::City => tr!("widget-city"),
        WidgetKind::CityDigital => tr!("widget-city-digital"),
        WidgetKind::WorldClock => tr!("widget-world-clock"),
        WidgetKind::Photos => tr!("widget-featured"),
        WidgetKind::Album => tr!("widget-album"),
        WidgetKind::Forecast => tr!("widget-forecast"),
        WidgetKind::DailyForecast => tr!("widget-daily-forecast"),
        WidgetKind::WeatherDetails => tr!("widget-weather-details"),
        WidgetKind::SunriseAndSunset => tr!("widget-sun"),
    }
}

fn description(kind: WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Battery => tr!("widget-battery-about"),
        WidgetKind::Calendar => tr!("widget-month-about"),
        WidgetKind::Date => tr!("widget-date-about"),
        WidgetKind::Clock => tr!("widget-clock-about"),
        WidgetKind::City | WidgetKind::CityDigital => tr!("widget-city-about"),
        WidgetKind::WorldClock => tr!("widget-world-clock-about"),
        WidgetKind::Photos => tr!("widget-featured-about"),
        WidgetKind::Album => tr!("widget-album-about"),
        WidgetKind::Forecast => tr!("widget-forecast-about"),
        WidgetKind::DailyForecast => tr!("widget-daily-forecast-about"),
        WidgetKind::WeatherDetails => tr!("widget-weather-details-about"),
        WidgetKind::SunriseAndSunset => tr!("widget-sun-about"),
    }
}

fn size_title(size: WidgetSize) -> &'static str {
    match size {
        WidgetSize::Small => tr!("cc-size-small"),
        WidgetSize::Medium => tr!("cc-size-medium"),
        WidgetSize::Large => tr!("cc-size-large"),
        WidgetSize::ExtraLarge => tr!("widget-size-extra-large"),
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
    behind_dial: Rgba,
    label: Rgba,
    secondary: Rgba,
    fill: Rgba,
    good: Rgba,
    accent: Rgba,
    on_accent: Rgba,
    faces: [(Rgba, Rgba); 2],
}

impl Tones {
    fn full() -> Tones {
        let palette = Palette::system();
        Tones {
            background: palette.content_background,
            behind_dial: palette
                .content_background
                .mix(palette.label, palette.system_fill.a),
            label: palette.label,
            secondary: palette.secondary_label,
            fill: palette.system_fill,
            good: tint(GREEN),
            accent: palette.destructive,
            on_accent: palette.on_accent,
            faces: [
                (WIDGET_CLOCK_DAY, WIDGET_CLOCK_NIGHT),
                (WIDGET_CLOCK_NIGHT, WIDGET_CLOCK_DAY),
            ],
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
        let background = match opaque {
            true => current.surfaces.content,
            false => Rgba::TRANSPARENT,
        };
        Tones {
            background,
            behind_dial: background,
            label: ink,
            secondary: current.menu.glass_shortcut_color,
            fill: Palette::system().system_fill,
            good: ink,
            accent: ink,
            on_accent: ink_on(ink),
            faces: [(Palette::system().system_fill, ink); 2],
        }
    }

    fn toward(self, other: Tones, amount: f32) -> Tones {
        Tones {
            background: self.background.blend(other.background, amount),
            behind_dial: self.behind_dial.blend(other.behind_dial, amount),
            label: self.label.blend(other.label, amount),
            secondary: self.secondary.blend(other.secondary, amount),
            fill: self.fill.blend(other.fill, amount),
            good: self.good.blend(other.good, amount),
            accent: self.accent.blend(other.accent, amount),
            on_accent: self.on_accent.blend(other.on_accent, amount),
            faces: [0, 1].map(|face| {
                let ((dial, ink), (other_dial, other_ink)) = (self.faces[face], other.faces[face]);
                (dial.blend(other_dial, amount), ink.blend(other_ink, amount))
            }),
        }
    }
}

#[derive(PartialEq)]
pub struct WidgetView {
    pub widget: Widget,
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
        let Widget {
            kind,
            size,
            cities,
            album,
            ..
        } = self.widget;
        let [city, ..] = cities.0;
        let seconds = dimmed < 1.0;
        let points = points(size);
        rect()
            .a11y_role(AccessibilityRole::Group)
            .a11y_alt(title(kind))
            .width(Size::px(points.width))
            .height(Size::px(points.height))
            .padding(match kind {
                WidgetKind::Calendar | WidgetKind::Date | WidgetKind::CityDigital => WIDGET_PADDING,
                WidgetKind::Photos | WidgetKind::Album => 0.0,
                weather if weather.is_weather() => 0.0,
                _ => WIDGET_INSET,
            })
            .corner_radius(continuous_corner(self.radius))
            .background(color(self.plate.unwrap_or(match kind {
                WidgetKind::Clock | WidgetKind::City | WidgetKind::WorldClock => tones.behind_dial,
                weather if weather.is_weather() => Rgba::TRANSPARENT,
                _ => tones.background,
            })))
            .child(match kind {
                WidgetKind::Battery => battery::Battery { size, tones }.into_element(),
                WidgetKind::Calendar => calendar::Calendar { size, tones }.into_element(),
                WidgetKind::Date => calendar::Date { tones }.into_element(),
                WidgetKind::Clock | WidgetKind::City => clock::Clock {
                    city: (kind == WidgetKind::City).then_some(city),
                    tones,
                    seconds,
                }
                .into_element(),
                WidgetKind::CityDigital => clock::Digital { city, tones }.into_element(),
                WidgetKind::WorldClock => clock::WorldClock {
                    cities: cities.0,
                    size,
                    tones,
                }
                .into_element(),
                WidgetKind::Photos | WidgetKind::Album => photos::Photos {
                    size,
                    album,
                    radius: self.radius,
                    tones,
                }
                .into_element(),
                WidgetKind::Forecast
                | WidgetKind::DailyForecast
                | WidgetKind::WeatherDetails
                | WidgetKind::SunriseAndSunset => forecast::Forecast {
                    kind,
                    size,
                    city,
                    radius: self.radius,
                    tones,
                    faded: if on_plate { 1.0 } else { dimmed },
                    on_plate,
                }
                .into_element(),
            })
    }
}
