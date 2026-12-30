pub(crate) mod accessory;
mod agenda;
mod battery;
mod calendar;
mod cards;
mod clock;
mod desktop;
mod events;
mod feed;
mod files;
mod forecast;
mod gallery;
mod light;
mod listing;
pub(crate) mod menu;
mod music;
mod net;
mod photos;
mod place;
mod record;
mod stocks;
mod tiles;
mod tips;
pub(crate) mod usage;
mod weather;

pub(crate) use accessory::faded;
pub use desktop::{Editing, ask, edit, run};
pub(crate) use gallery::{App, gallery_row, tile_row};
pub(crate) use photos::decoded;
pub(crate) use place::flowed;
pub(crate) use services::lock_layout::widget_points as points;

use bk::prelude::Palette;
use bk::style::{continuous_corner, text};
use bk::symbol::{Image, Symbol, TemplateRenderingMode};
use bk::theme::{color, resolved, use_appearance};
use config::{Widget, WidgetKind, WidgetLook, WidgetSize, WidgetStyle};
use ctappearance::backdrop::ink_on;
use ctappearance::icon_style::{IconStyle, IconTone};
use ctappearance::{AppearanceConfig, ColorScheme, Resolved, load_dominant};
use ctdesign::{
    ACCENT_MIN_CONTRAST_ON_WINDOW, CAPTION, LIQUID_GLASS_REGULAR_DARK, LIQUID_GLASS_REGULAR_LIGHT,
    Rgba, TITLE_2,
};
use design::{
    NOTIFICATION_WIDTH, WIDGET_BAND, WIDGET_BAND_NOTES, WIDGET_CARD_BLACK, WIDGET_CARD_FLAT,
    WIDGET_CARD_GRAY, WIDGET_CARD_JOURNAL, WIDGET_CARD_PHOTOS, WIDGET_CARD_PODCASTS,
    WIDGET_CARD_TIPS, WIDGET_CARD_VEIL, WIDGET_CLOCK_DARK_DIAL, WIDGET_CLOCK_DAY,
    WIDGET_CLOCK_NIGHT, WIDGET_DIMMED_INK, WIDGET_DIMMED_LABEL, WIDGET_DIMMED_VEIL, WIDGET_INSET,
    WIDGET_LINE_OPACITY, WIDGET_LIST_GAP, WIDGET_PADDING, WIDGET_PANE_OPACITY, WIDGET_RADIUS,
    WIDGET_SKY_SECONDARY_OPACITY, WIDGET_SMALL,
};
use freya_core::prelude::*;
use limitless::client::effects::limitless_effects_v1::limitless_glass_effect_v1::Style;
use torin::prelude::Size;

use self::light::edge_light;
use crate::localize::tr;
use crate::menubar::control_center::{GREEN, tint};

fn fits_notification_center(size: WidgetSize) -> bool {
    points(size).width <= NOTIFICATION_WIDTH
}

pub(crate) fn title(kind: WidgetKind) -> &'static str {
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
        WidgetKind::UvIndex => tr!("widget-uv"),
        WidgetKind::NextHourRain => tr!("widget-next-hour-rain"),
        WidgetKind::AirQuality => tr!("widget-air-quality"),
        WidgetKind::Symbol => tr!("widget-symbol"),
        WidgetKind::Watchlist => tr!("widget-watchlist"),
        WidgetKind::News => tr!("widget-news"),
        WidgetKind::Podcasts => tr!("widget-podcasts"),
        WidgetKind::NowPlaying => tr!("widget-now-playing"),
        WidgetKind::TopAlbums => tr!("widget-top-albums"),
        WidgetKind::Movies => tr!("widget-movies"),
        WidgetKind::UpNext => tr!("widget-up-next"),
        WidgetKind::Events => tr!("widget-events"),
        WidgetKind::Reminders => tr!("widget-reminders"),
        WidgetKind::Note => tr!("widget-note"),
        WidgetKind::Notes => tr!("widget-notes"),
        WidgetKind::QuickNote => tr!("widget-quick-note"),
        WidgetKind::Contact => tr!("widget-contact"),
        WidgetKind::Journal => tr!("widget-journal"),
        WidgetKind::ReadingList => tr!("widget-reading-list"),
        WidgetKind::Shortcuts => tr!("widget-shortcuts"),
        WidgetKind::ScreenTime => tr!("widget-screen-time"),
        WidgetKind::Tips => tr!("widget-tips"),
        WidgetKind::Vinyl => tr!("widget-vinyl"),
        WidgetKind::Cover => tr!("widget-cover"),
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
        WidgetKind::UvIndex => tr!("widget-uv-about"),
        WidgetKind::NextHourRain => tr!("widget-next-hour-rain-about"),
        WidgetKind::AirQuality => tr!("widget-air-quality-about"),
        WidgetKind::Symbol => tr!("widget-symbol-about"),
        WidgetKind::Watchlist => tr!("widget-watchlist-about"),
        WidgetKind::News => tr!("widget-news-about"),
        WidgetKind::Podcasts => tr!("widget-podcasts-about"),
        WidgetKind::NowPlaying => tr!("widget-now-playing-about"),
        WidgetKind::TopAlbums => tr!("widget-top-albums-about"),
        WidgetKind::Movies => tr!("widget-movies-about"),
        WidgetKind::UpNext => tr!("widget-up-next-about"),
        WidgetKind::Events => tr!("widget-events-about"),
        WidgetKind::Reminders => tr!("widget-reminders-about"),
        WidgetKind::Note => tr!("widget-note-about"),
        WidgetKind::Notes => tr!("widget-notes-about"),
        WidgetKind::QuickNote => tr!("widget-quick-note-about"),
        WidgetKind::Contact => tr!("widget-contact-about"),
        WidgetKind::Journal => tr!("widget-journal-about"),
        WidgetKind::ReadingList => tr!("widget-reading-list-about"),
        WidgetKind::Shortcuts => tr!("widget-shortcuts-about"),
        WidgetKind::ScreenTime => tr!("widget-screen-time-about"),
        WidgetKind::Tips => tr!("widget-tips-about"),
        WidgetKind::Vinyl => tr!("widget-vinyl-about"),
        WidgetKind::Cover => tr!("widget-cover-about"),
    }
}

pub(crate) fn size_title(size: WidgetSize) -> &'static str {
    match size {
        WidgetSize::Circle => tr!("widget-size-circle"),
        WidgetSize::Rectangle => tr!("widget-size-rectangle"),
        WidgetSize::Small => tr!("cc-size-small"),
        WidgetSize::Medium => tr!("cc-size-medium"),
        WidgetSize::Large => tr!("cc-size-large"),
        WidgetSize::ExtraLarge => tr!("widget-size-extra-large"),
    }
}

fn keeps_one_color(style: IconStyle) -> bool {
    matches!(style, IconStyle::Clear | IconStyle::Tinted)
}

fn is_see_through(kind: WidgetKind) -> bool {
    matches!(
        kind,
        WidgetKind::Battery
            | WidgetKind::Clock
            | WidgetKind::Contact
            | WidgetKind::Shortcuts
            | WidgetKind::Vinyl
            | WidgetKind::Cover
    )
}

fn is_personal(kind: WidgetKind) -> bool {
    matches!(
        kind,
        WidgetKind::UpNext
            | WidgetKind::Events
            | WidgetKind::Reminders
            | WidgetKind::Note
            | WidgetKind::Notes
            | WidgetKind::QuickNote
            | WidgetKind::Contact
            | WidgetKind::Journal
            | WidgetKind::Photos
            | WidgetKind::Album
            | WidgetKind::ReadingList
            | WidgetKind::ScreenTime
            | WidgetKind::Shortcuts
    )
}

pub(crate) fn glass_under(kind: WidgetKind, dimmed: f32, current: &Resolved) -> Option<Style> {
    let one_color = keeps_one_color(current.icon_style);
    match dimmed < 0.5 && !one_color && is_see_through(kind) {
        _ if current.reduce_transparency => None,
        true => Some(Style::Clear),
        false => (one_color || dimmed > 0.0).then_some(Style::Regular),
    }
}

fn glass_matches(current: &Resolved) -> bool {
    let glass = consume_root_context::<State<Resolved>>();
    let glass_is_dark = glass.read().scheme.is_dark();
    !current.reduce_transparency && current.scheme.is_dark() == glass_is_dark
}

pub(crate) fn styled(look: Option<WidgetStyle>) -> impl Fn(&mut AppearanceConfig) + 'static {
    move |config| {
        if let Some(WidgetStyle { look, tone, color }) = look {
            (config.icon_style, config.icon_tone) = match look {
                WidgetLook::Light => (IconStyle::Dark, IconTone::Light),
                WidgetLook::Dark => (IconStyle::Dark, IconTone::Dark),
                WidgetLook::Clear => (IconStyle::Clear, tone),
                WidgetLook::Tinted => (IconStyle::Tinted, tone),
            };
            config.icon_color = Some(color.map(|part| f32::from(part) / f32::from(u8::MAX)));
        }
        let was_dark = config.color_scheme.is_dark();
        let dark = config.icon_style.dark(config.icon_tone, was_dark);
        if config.icon_style != IconStyle::Default && dark != was_dark {
            config.color_scheme = match dark {
                true => ColorScheme::Dark,
                false => ColorScheme::Light,
            };
        }
    }
}

fn gray(level: f32) -> Rgba {
    Rgba {
        r: level,
        g: level,
        b: level,
        a: 1.0,
    }
}

fn legible(ink: Rgba, ground: Rgba) -> Rgba {
    (0..=20)
        .flat_map(|step| [1.0, 0.0].map(|end| ink.mix(gray(end), step as f32 / 20.0)))
        .find(|ink| ink.contrast_ratio(ground) >= ACCENT_MIN_CONTRAST_ON_WINDOW)
        .unwrap_or(ink)
}

fn glass_ground(current: &Resolved) -> Rgba {
    let glass = match current.scheme.is_dark() {
        true => LIQUID_GLASS_REGULAR_DARK.active,
        false => LIQUID_GLASS_REGULAR_LIGHT.active,
    };
    let luma = load_dominant().unwrap_or(current.surfaces.window).luma();
    let seen = luma * (1.0 - (1.0 - glass.max_luma) * luma);
    gray(glass.black + (glass.white - glass.black) * seen)
}

fn locked(tones: Tones) -> Rect {
    rect()
        .expanded()
        .center()
        .spacing(WIDGET_LIST_GAP)
        .child(
            Image::system(Symbol::LockScreen)
                .font(TITLE_2)
                .color(tones.label),
        )
        .child(
            text(tr!("widget-locked"), CAPTION, tones.secondary)
                .width(Size::fill())
                .text_align(TextAlign::Center)
                .max_lines(2),
        )
}

#[derive(Clone, Copy, PartialEq)]
struct Tones {
    background: [Rgba; 2],
    edge_light: f32,
    label: Rgba,
    text: Rgba,
    secondary: Rgba,
    fill: Rgba,
    good: Rgba,
    accent: Rgba,
    on_accent: Rgba,
    faces: [(Rgba, Rgba); 2],
    faded: f32,
}

fn blended(colors: [Rgba; 2], others: [Rgba; 2], amount: f32) -> [Rgba; 2] {
    [0, 1].map(|end| colors[end].blend(others[end], amount))
}

fn shaded([top, bottom]: [Rgba; 2]) -> LinearGradient {
    LinearGradient::new()
        .stop((color(top), 0.0))
        .stop((color(bottom), 100.0))
}

fn beside([left, right]: [Rgba; 2]) -> LinearGradient {
    shaded([left, right]).angle(270.0)
}

fn banded([top, bottom]: [Rgba; 2], height: f32, faded: f32) -> LinearGradient {
    let share = WIDGET_BAND / height;
    let [above, below] = blended(WIDGET_BAND_NOTES, [top; 2], faded);
    LinearGradient::new()
        .stop((color(above), 0.0))
        .stop((color(below), 100.0 * share))
        .stop((color(top.blend(bottom, share)), 100.0 * share))
        .stop((color(bottom), 100.0))
}

fn has_dial(kind: WidgetKind) -> bool {
    matches!(
        kind,
        WidgetKind::Clock | WidgetKind::City | WidgetKind::WorldClock
    )
}

fn card(kind: WidgetKind, palette: &Palette) -> [Rgba; 2] {
    let dial = has_dial(kind);
    let plain = palette.content_background;
    match kind {
        WidgetKind::Tips => WIDGET_CARD_TIPS,
        WidgetKind::CityDigital => [WIDGET_CLOCK_DAY; 2],
        WidgetKind::City => WIDGET_CARD_GRAY,
        _ if !resolved().scheme.is_dark() => match dial {
            true => [plain.mix(palette.label, palette.system_fill.a); 2],
            false => [plain; 2],
        },
        see_through if is_see_through(see_through) => WIDGET_CARD_FLAT,
        WidgetKind::WorldClock
        | WidgetKind::Note
        | WidgetKind::Notes
        | WidgetKind::QuickNote
        | WidgetKind::ReadingList
        | WidgetKind::ScreenTime => WIDGET_CARD_GRAY,
        WidgetKind::Photos | WidgetKind::Album => WIDGET_CARD_PHOTOS,
        WidgetKind::Podcasts => WIDGET_CARD_PODCASTS,
        WidgetKind::Journal => WIDGET_CARD_JOURNAL,
        _ => WIDGET_CARD_BLACK,
    }
}

fn strip(shapes: &str, (width, height): (f32, f32), ink: Rgba) -> Rect {
    let side = width.max(height);
    let picture = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {side} {side}">{shapes}</svg>"#
    );
    rect()
        .width(Size::px(width))
        .height(Size::px(height))
        .overflow(Overflow::Clip)
        .child(
            Image::data(picture.into_bytes())
                .rendering_mode(TemplateRenderingMode::Template)
                .color(ink)
                .frame(side, side),
        )
}

fn has_band(kind: WidgetKind) -> bool {
    matches!(
        kind,
        WidgetKind::Note | WidgetKind::Notes | WidgetKind::QuickNote
    )
}

impl Tones {
    fn full(kind: WidgetKind, previewed: bool) -> Tones {
        let palette = Palette::system();
        let current = resolved();
        let dark = current.scheme.is_dark();
        let glass = is_see_through(kind) && glass_matches(&current);
        let bright = matches!(kind, WidgetKind::Tips | WidgetKind::CityDigital);
        let background = match glass {
            false => card(kind, &palette),
            true if previewed && !dark => [palette.system_fill; 2],
            true => [WIDGET_CARD_VEIL[usize::from(dark)]; 2],
        };
        let ink = match glass {
            true => (dark || !previewed).then_some(palette.on_accent),
            false => bright.then(|| ink_on(background[0])),
        };
        let label = ink.unwrap_or(palette.label);
        let night = match dark {
            true => WIDGET_CLOCK_DARK_DIAL,
            false => WIDGET_CLOCK_NIGHT,
        };
        Tones {
            background,
            edge_light: f32::from(u8::from(previewed || !glass)),
            label,
            text: label,
            secondary: ink.map_or(palette.secondary_label, |ink| Rgba {
                a: WIDGET_SKY_SECONDARY_OPACITY,
                ..ink
            }),
            fill: palette.system_fill,
            good: tint(GREEN),
            accent: ink.filter(|_| bright).unwrap_or(palette.destructive),
            on_accent: palette.on_accent,
            faces: [
                (WIDGET_CLOCK_DAY, WIDGET_CLOCK_NIGHT),
                (night, WIDGET_CLOCK_DAY),
            ],
            faded: 0.0,
        }
    }

    fn one_color(kind: WidgetKind, look: Option<WidgetStyle>) -> Tones {
        let current = resolved();
        let opaque = !glass_matches(&current);
        let ink = match current.icon_style {
            IconStyle::Tinted if look.is_some() => {
                let ground = match opaque {
                    true => current.surfaces.content,
                    false => glass_ground(&current),
                };
                legible(current.icon_tint, ground)
            }
            IconStyle::Tinted => current.icon_tint,
            _ => current.menu.glass_fg,
        };
        let veiled = !opaque && current.scheme.is_dark() && !keeps_one_color(current.icon_style);
        let background = match (opaque, veiled) {
            (true, _) => [current.surfaces.content; 2],
            (_, true) => [WIDGET_DIMMED_VEIL; 2],
            _ => [Rgba::TRANSPARENT; 2],
        };
        let [strong, quiet] = match kind.is_weather() || has_dial(kind) {
            true => [1.0, WIDGET_SKY_SECONDARY_OPACITY],
            false => WIDGET_DIMMED_LABEL,
        };
        let dim = |share: f32, plain: Rgba| match veiled {
            true => Rgba {
                a: share * WIDGET_DIMMED_INK,
                ..current.menu.glass_fg
            },
            false => plain,
        };
        let label = dim(strong, ink);
        Tones {
            background,
            edge_light: f32::from(u8::from(opaque)),
            label,
            text: dim(strong, current.menu.glass_fg),
            secondary: dim(quiet, current.menu.glass_shortcut_color),
            fill: Palette::system().system_fill,
            good: label,
            accent: label,
            on_accent: ink_on(ink),
            faces: [(Palette::system().system_fill, label); 2],
            faded: 1.0,
        }
    }

    fn toward(self, other: Tones, amount: f32) -> Tones {
        Tones {
            background: blended(self.background, other.background, amount),
            edge_light: self.edge_light + (other.edge_light - self.edge_light) * amount,
            label: self.label.blend(other.label, amount),
            text: self.text.blend(other.text, amount),
            secondary: self.secondary.blend(other.secondary, amount),
            fill: self.fill.blend(other.fill, amount),
            good: self.good.blend(other.good, amount),
            accent: self.accent.blend(other.accent, amount),
            on_accent: self.on_accent.blend(other.on_accent, amount),
            faces: [0, 1].map(|face| {
                let ((dial, ink), (other_dial, other_ink)) = (self.faces[face], other.faces[face]);
                (dial.blend(other_dial, amount), ink.blend(other_ink, amount))
            }),
            faded: amount,
        }
    }

    fn tinted(self, color: Rgba) -> Rgba {
        color.blend(self.label, self.faded)
    }

    fn pane(self) -> Rgba {
        Rgba {
            a: self.fill.a * WIDGET_PANE_OPACITY,
            ..self.fill
        }
    }

    fn line(self) -> Rgba {
        Rgba {
            a: self.secondary.a * WIDGET_LINE_OPACITY,
            ..self.secondary
        }
    }
}

#[derive(PartialEq)]
pub struct WidgetView {
    pub widget: Widget,
    pub dimmed: f32,
    pub previewed: bool,
    pub look: Option<WidgetStyle>,
    pub hides_personal: bool,
    pub solid: bool,
}

impl Component for WidgetView {
    fn render(&self) -> impl IntoElement {
        let look = use_reactive(&self.look);
        let solid = use_reactive(&self.solid);
        use_appearance(move |config| {
            styled(*look.read())(config);
            config.reduce_transparency |= *solid.read();
        });
        let dimmed = match keeps_one_color(resolved().icon_style) {
            true => 1.0,
            false => self.dimmed,
        };
        let Widget {
            kind,
            size,
            cities,
            source,
            ..
        } = self.widget;
        let one_color = Tones::one_color(kind, self.look);
        let tones = Tones::full(kind, self.previewed).toward(one_color, dimmed);
        let hidden = self.hides_personal && is_personal(kind);
        let [city, ..] = cities.0;
        let seconds = dimmed < 1.0;
        let points = points(size);
        let background = match kind {
            note if has_band(note) => banded(tones.background, points.height, dimmed),
            weather if weather.is_weather() => shaded([Rgba::TRANSPARENT; 2]),
            WidgetKind::Tips => beside(tones.background),
            _ => shaded(tones.background),
        };
        let content = rect()
            .a11y_role(AccessibilityRole::Group)
            .a11y_alt(title(kind))
            .width(Size::px(points.width))
            .height(Size::px(points.height))
            .padding(match kind {
                _ if hidden => WIDGET_PADDING,
                WidgetKind::Battery if points.height > WIDGET_SMALL => 0.0,
                WidgetKind::Battery
                | WidgetKind::Calendar
                | WidgetKind::Clock
                | WidgetKind::City => WIDGET_INSET,
                WidgetKind::Date
                | WidgetKind::WorldClock
                | WidgetKind::UpNext
                | WidgetKind::Events
                | WidgetKind::Symbol
                | WidgetKind::Watchlist
                | WidgetKind::NowPlaying
                | WidgetKind::News => WIDGET_PADDING,
                _ => 0.0,
            })
            .corner_radius(continuous_corner(WIDGET_RADIUS))
            .background(background)
            .child(match kind {
                _ if hidden => locked(tones).into_element(),
                WidgetKind::Battery => battery::Battery { size, tones }.into_element(),
                WidgetKind::Calendar => calendar::Calendar { size, tones }.into_element(),
                WidgetKind::UpNext | WidgetKind::Events => {
                    agenda::Agenda { kind, size, tones }.into_element()
                }
                WidgetKind::Date => calendar::Date { tones }.into_element(),
                WidgetKind::Clock | WidgetKind::City => clock::Clock {
                    city: (kind == WidgetKind::City).then_some(city),
                    tones,
                    seconds,
                }
                .into_element(),
                WidgetKind::CityDigital => clock::Digital {
                    city,
                    tones,
                    seconds,
                }
                .into_element(),
                WidgetKind::WorldClock => clock::WorldClock {
                    cities: cities.0,
                    size,
                    tones,
                    seconds,
                }
                .into_element(),
                WidgetKind::Photos | WidgetKind::Album => photos::Photos {
                    size,
                    album: source,
                    tones,
                }
                .into_element(),
                WidgetKind::Symbol | WidgetKind::Watchlist => stocks::Stocks {
                    kind,
                    size,
                    source,
                    tones,
                }
                .into_element(),
                WidgetKind::NowPlaying => music::NowPlaying { size, tones }.into_element(),
                WidgetKind::Vinyl | WidgetKind::Cover => record::Record {
                    size,
                    vinyl: kind == WidgetKind::Vinyl,
                    tones,
                }
                .into_element(),
                weather if weather.is_weather() => forecast::Forecast {
                    kind,
                    size,
                    city,
                    tones,
                    faded: dimmed,
                }
                .into_element(),
                _ => listing::List {
                    kind,
                    size,
                    source,
                    tones,
                }
                .into_element(),
            });
        rect()
            .width(Size::px(points.width))
            .height(Size::px(points.height))
            .child(content)
            .child(edge_light(tones.edge_light))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tint_that_does_not_read_moves_until_it_does_and_one_that_reads_stays() {
        for ground in (0..=20).map(|step| gray(step as f32 / 20.0)) {
            for ink in [Rgba::rgb8(94, 92, 230), Rgba::rgb8(255, 204, 0)] {
                let shown = legible(ink, ground);
                assert!(shown.contrast_ratio(ground) >= ACCENT_MIN_CONTRAST_ON_WINDOW);
                if ink.contrast_ratio(ground) >= ACCENT_MIN_CONTRAST_ON_WINDOW {
                    assert_eq!(shown, ink);
                }
            }
        }
    }
}
