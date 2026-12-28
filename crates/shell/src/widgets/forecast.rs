use std::f32::consts::TAU;
use std::time::SystemTime;

use bk::style::{continuous_corner, text};
use bk::symbol::{Image, TemplateRenderingMode};
use bk::theme::color;
use config::{City, MenuBar, WidgetKind, WidgetSize};
use ctdesign::{BODY, CALLOUT, CAPTION, HAIRLINE, HEADLINE, LARGE_TITLE, Rgba, TITLE_3};
use design::{
    WIDGET_DAY_BAR, WIDGET_DAY_DIGITS, WIDGET_DAY_TRACK, WIDGET_DAY_WARMTH, WIDGET_DIGITS,
    WIDGET_PADDING, WIDGET_RADIUS, WIDGET_RAIN, WIDGET_SKY_CLEAR_DAY, WIDGET_SKY_CLEAR_NIGHT,
    WIDGET_SKY_CLOUDY_DAY, WIDGET_SKY_CLOUDY_NIGHT, WIDGET_SKY_INK, WIDGET_SKY_LINE_OPACITY,
    WIDGET_SKY_SECONDARY_OPACITY, WIDGET_SMALL, WIDGET_SUN, WIDGET_SUN_PATH, WIDGET_WEATHER_ICON,
};
use freya_core::prelude::*;
use torin::prelude::{Alignment, Content, Direction, Gaps, Position, Size};

use super::clock::city_name;
use super::net::TERRITORY;
use super::weather::{Day, Hour, QUARTERS, Sky, Weather, is_european, use_air, use_weather};
use super::{Tones, beside, blended, points, shaded};
use crate::localize::tr;
use crate::menubar::clock::{time, use_clock};

const DAY_SECONDS: i64 = 86_400;
const MILES_PER_KILOMETER: f32 = 0.621_371;
const FEW_HOURS: usize = 6;
const PATH_STEPS: usize = 48;
const ICON_VIEW: f32 = 24.0;
const FAHRENHEIT: [&str; 7] = ["US", "BS", "BZ", "KY", "LR", "PR", "PW"];

const CLOUD: &str =
    r#"<path d="M7.2 19.5a4.4 4.4 0 0 1-.5-8.77A6 6 0 0 1 18 12.1a3.75 3.75 0 0 1-.4 7.4Z"/>"#;
const HIGH_CLOUD: &str =
    r#"<path d="M7.2 14.5a4.4 4.4 0 0 1-.5-8.77A6 6 0 0 1 18 7.1a3.75 3.75 0 0 1-.4 7.4Z"/>"#;
const SUN: &str = r#"<circle cx="12" cy="12" r="5"/><path fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" d="M19.4 12H21.6M17.23 17.23L18.79 18.79M12 19.4V21.6M6.77 17.23L5.21 18.79M4.6 12H2.4M6.77 6.77L5.21 5.21M12 4.6V2.4M17.23 6.77L18.79 5.21"/>"#;
const SUN_BEHIND_CLOUD: &str = r#"<path d="M12.9 6.1A4 4 0 1 1 19.6 10.4A5 5 0 0 0 18.9 10.7A7.4 7.4 0 0 0 12.9 6.1Z"/><path fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" d="M12.65 4.25L11.45 3.05M16.4 2.7V1M20.15 4.25L21.35 3.05M21.7 8H23.4"/>"#;
const MOON: &str = r#"<path d="M19.5 14.6A8 8 0 1 1 9.4 4.5a6.4 6.4 0 0 0 10.1 10.1Z"/>"#;
const MOON_BEHIND_CLOUD: &str = r#"<path d="M14 5.9A5.2 5.2 0 0 1 17.9 2A4.2 4.2 0 0 0 22.6 7.6A5.2 5.2 0 0 1 19.6 10.4A7.4 7.4 0 0 0 14 5.9Z"/>"#;
const FOG: &str = r#"<path fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" d="M5 17.6H19M7.5 21H16.5"/>"#;
const DRIZZLE: &str = r#"<path fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" d="M8.6 17.2L7.8 19M15.2 17.2L14.4 19"/>"#;
const RAIN: &str = r#"<path fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" d="M8.2 17L6.6 21M12.6 17L11 21M17 17L15.4 21"/>"#;
const SNOW: &str = r#"<path fill="none" stroke="black" stroke-width="2.2" stroke-linecap="round" d="M7.4 17.4h.01M12 17.4h.01M16.6 17.4h.01M9.7 20.8h.01M14.3 20.8h.01"/>"#;
const BOLT: &str = r#"<path d="M13.4 15.6L9.2 20h3l-1 3.4L15.6 18.8h-3Z"/>"#;

pub(super) fn degrees(celsius: f32) -> String {
    let shown = match FAHRENHEIT.contains(&TERRITORY.as_str()) {
        true => celsius * 1.8 + 32.0,
        false => celsius,
    };
    format!("{}°", shown.round() as i32)
}

fn speed(kilometers: f32) -> String {
    let in_miles = *TERRITORY == "GB" || FAHRENHEIT.contains(&TERRITORY.as_str());
    match in_miles {
        true => format!("{:.0} mph", kilometers * MILES_PER_KILOMETER),
        false => format!("{kilometers:.0} km/h"),
    }
}

fn half_of_day(hour: u32) -> String {
    let evening = if hour >= 12 { "yes" } else { "no" };
    tr!("clock-evening", evening = evening)
}

pub(super) fn hour_and_minute(at: i64) -> (u32, u32) {
    let minutes = at.rem_euclid(DAY_SECONDS) / 60;
    ((minutes / 60) as u32, (minutes % 60) as u32)
}

fn hour_name(at: i64, full_day: bool) -> String {
    let (hour, _) = hour_and_minute(at);
    match full_day {
        true => format!("{hour:02}"),
        false => format!("{}{}", (hour + 11) % 12 + 1, half_of_day(hour)),
    }
}

pub(super) fn time_name(at: i64, full_day: bool) -> String {
    let (hour, minute) = hour_and_minute(at);
    let time = time(hour, minute, full_day);
    match full_day {
        true => time,
        false => format!("{time}\u{200a}{}", half_of_day(hour)),
    }
}

pub(super) fn weekday(at: i64) -> String {
    let weekday = (at.div_euclid(DAY_SECONDS) + 3).rem_euclid(7) + 1;
    tr!("clock-weekday", weekday = weekday)
}

pub(super) fn sky_name(hour: &Hour) -> String {
    let sky = match (hour.sky, hour.is_day) {
        (Sky::Clear, true) => "sunny",
        (Sky::Clear, false) => "clear",
        (Sky::PartlyCloudy, _) => "partly-cloudy",
        (Sky::Cloudy, _) => "cloudy",
        (Sky::Fog, _) => "fog",
        (Sky::Drizzle, _) => "drizzle",
        (Sky::Rain, _) => "rain",
        (Sky::Snow, _) => "snow",
        (Sky::Storm, _) => "storm",
    };
    tr!("weather-sky", sky = sky)
}

#[derive(Clone, Copy, PartialEq)]
struct Inks {
    label: Rgba,
    secondary: Rgba,
    line: Rgba,
    sun: Rgba,
    mild: Rgba,
    warm: Rgba,
    rain: Rgba,
}

impl Inks {
    fn on_sky(tones: Tones, faded: f32) -> Inks {
        let label = WIDGET_SKY_INK.blend(tones.label, faded);
        let fainter = |opacity: f32| Rgba {
            a: label.a * opacity,
            ..label
        };
        Inks {
            label,
            secondary: fainter(WIDGET_SKY_SECONDARY_OPACITY),
            line: fainter(WIDGET_SKY_LINE_OPACITY),
            sun: WIDGET_SUN.blend(tones.label, faded),
            mild: WIDGET_DAY_WARMTH[0].blend(tones.label, faded),
            warm: WIDGET_DAY_WARMTH[1].blend(tones.label, faded),
            rain: WIDGET_RAIN.blend(tones.label, faded),
        }
    }
}

fn drawing(side: f32, view: f32, ink: Rgba, shapes: &str) -> Rect {
    let picture = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {view} {view}">{shapes}</svg>"#
    );
    rect()
        .position(Position::new_absolute().left(0.0).top(0.0))
        .child(
            Image::data(picture.into_bytes())
                .rendering_mode(TemplateRenderingMode::Template)
                .color(ink)
                .frame(side, side),
        )
}

fn icon(sky: Sky, is_day: bool, inks: Inks) -> Rect {
    sized_icon(sky, is_day, WIDGET_WEATHER_ICON, inks)
}

pub(super) fn one_ink_icon(now: &Hour, side: f32, ink: Rgba) -> Rect {
    let inks = Inks {
        label: ink,
        secondary: ink,
        line: ink,
        sun: ink,
        mild: ink,
        warm: ink,
        rain: ink,
    };
    sized_icon(now.sky, now.is_day, side, inks)
}

fn sized_icon(sky: Sky, is_day: bool, side: f32, inks: Inks) -> Rect {
    let layers: &[(&str, Rgba)] = match (sky, is_day) {
        (Sky::Clear, true) => &[(SUN, inks.sun)],
        (Sky::Clear, false) => &[(MOON, inks.label)],
        (Sky::PartlyCloudy, true) => &[(SUN_BEHIND_CLOUD, inks.sun), (CLOUD, inks.label)],
        (Sky::PartlyCloudy, false) => &[(MOON_BEHIND_CLOUD, inks.label), (CLOUD, inks.label)],
        (Sky::Cloudy, _) => &[(CLOUD, inks.label)],
        (Sky::Fog, _) => &[(HIGH_CLOUD, inks.label), (FOG, inks.label)],
        (Sky::Drizzle, _) => &[(HIGH_CLOUD, inks.label), (DRIZZLE, inks.rain)],
        (Sky::Rain, _) => &[(HIGH_CLOUD, inks.label), (RAIN, inks.rain)],
        (Sky::Snow, _) => &[(HIGH_CLOUD, inks.label), (SNOW, inks.label)],
        (Sky::Storm, _) => &[(HIGH_CLOUD, inks.label), (BOLT, inks.sun)],
    };
    rect()
        .width(Size::px(side))
        .height(Size::px(side))
        .children(
            layers
                .iter()
                .map(|&(shapes, ink)| drawing(side, ICON_VIEW, ink, shapes).into_element()),
        )
}

fn row() -> Rect {
    rect()
        .width(Size::fill())
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .cross_align(Alignment::Center)
}

pub(super) fn highest_and_lowest(day: &Day) -> String {
    tr!(
        "weather-high-low",
        high = degrees(day.high),
        low = degrees(day.low)
    )
}

fn temperature(now: &Hour, inks: Inks) -> Label {
    let digits = LARGE_TITLE.scaled(WIDGET_DIGITS);
    text(degrees(now.celsius), digits, inks.label)
        .font_weight(300)
        .line_height(1.0)
}

fn place(city: City, inks: Inks) -> Label {
    text(city_name(city), TITLE_3, inks.label)
        .font_weight(600)
        .text_overflow(TextOverflow::Ellipsis)
}

fn hours_row(hours: &[Hour], full_day: bool, inks: Inks) -> Rect {
    row().children(hours.iter().map(|hour| {
        let name = hour_name(hour.at, full_day);
        rect()
            .width(Size::flex(1.0))
            .cross_align(Alignment::Center)
            .spacing(WIDGET_DAY_BAR)
            .child(text(name, CALLOUT, inks.secondary).font_weight(600))
            .child(icon(hour.sky, hour.is_day, inks))
            .child(text(degrees(hour.celsius), BODY, inks.label).font_weight(600))
            .into_element()
    }))
}

fn temperatures_bar(day: &Day, (coldest, hottest): (f32, f32), inks: Inks) -> Rect {
    let span = (hottest - coldest).max(1.0);
    let part = |share: f32| {
        rect()
            .width(Size::flex(share.max(f32::EPSILON)))
            .height(Size::px(WIDGET_DAY_BAR))
            .corner_radius(WIDGET_DAY_BAR)
    };
    let warmth = beside([inks.mild, inks.warm]);
    row()
        .width(Size::flex(1.0))
        .height(Size::px(WIDGET_DAY_BAR))
        .corner_radius(WIDGET_DAY_BAR)
        .background(color(WIDGET_DAY_TRACK))
        .child(part((day.low - coldest) / span))
        .child(part((day.high - day.low) / span).background(warmth))
        .child(part((hottest - day.high) / span))
}

fn day_row(day: &Day, name: String, range: Option<(f32, f32)>, inks: Inks) -> Element {
    let face = if range.is_some() { BODY } else { CAPTION };
    let cell = |content: String, ink| {
        text(content, face, ink)
            .font_weight(600)
            .width(Size::px(2.2 * face.size as f32))
            .text_align(TextAlign::Right)
    };
    row()
        .child(
            text(name, face, inks.label)
                .font_weight(600)
                .width(match range {
                    Some(_) => Size::px(4.0 * face.size as f32),
                    None => Size::flex(1.0),
                }),
        )
        .child(icon(day.sky, true, inks))
        .child(cell(degrees(day.low), inks.secondary))
        .maybe_child(range.map(|range| {
            rect()
                .width(Size::flex(1.0))
                .padding(Gaps::new_symmetric(0.0, WIDGET_DAY_BAR * 2.0))
                .child(temperatures_bar(day, range, inks).width(Size::fill()))
        }))
        .child(cell(degrees(day.high), inks.label))
        .into_element()
}

fn forecast(city: City, size: WidgetSize, weather: &Weather, inks: Inks) -> Rect {
    let (now, today) = (&weather.hours[0], &weather.days[0]);
    let full_day = MenuBar::load().clock_24_hour;
    let sky = || text(sky_name(now), HEADLINE, inks.label).font_weight(600);
    let range = || text(highest_and_lowest(today), HEADLINE, inks.label).font_weight(600);
    let all = rect().expanded().main_align(Alignment::SpaceBetween);
    if size == WidgetSize::Small {
        return all
            .child(
                rect()
                    .child(place(city, inks))
                    .child(temperature(now, inks)),
            )
            .child(
                rect()
                    .child(icon(now.sky, now.is_day, inks))
                    .child(sky())
                    .child(range()),
            );
    }
    let header = row()
        .cross_align(Alignment::Start)
        .child(
            rect()
                .width(Size::flex(1.0))
                .child(place(city, inks))
                .child(temperature(now, inks)),
        )
        .child(
            rect()
                .cross_align(Alignment::End)
                .child(icon(now.sky, now.is_day, inks))
                .child(sky())
                .child(range()),
        );
    let hours = match size {
        WidgetSize::ExtraLarge => &weather.hours[..],
        _ => &weather.hours[..FEW_HOURS],
    };
    let hours = hours_row(hours, full_day, inks);
    if size == WidgetSize::Medium {
        return all.child(header).child(hours);
    }
    let line = || {
        rect()
            .width(Size::fill())
            .height(Size::px(HAIRLINE))
            .background(color(inks.line))
    };
    let all = all.child(header).child(line());
    let days = &weather.days;
    let coldest = days.iter().map(|day| day.low).fold(f32::MAX, f32::min);
    let hottest = days.iter().map(|day| day.high).fold(f32::MIN, f32::max);
    all.child(hours).child(line()).children(
        days[1..]
            .iter()
            .map(|day| day_row(day, weekday(day.at), Some((coldest, hottest)), inks)),
    )
}

fn summary(city: City, weather: &Weather, inks: Inks) -> Rect {
    let (now, today) = (&weather.hours[0], &weather.days[0]);
    let extreme = |arrow: char, celsius: f32| {
        text(format!("{arrow}{}", degrees(celsius)), HEADLINE, inks.label).font_weight(600)
    };
    let digits = LARGE_TITLE.scaled(WIDGET_DAY_DIGITS);
    row()
        .cross_align(Alignment::Start)
        .child(
            rect()
                .width(Size::flex(1.0))
                .child(place(city, inks).width(Size::fill()))
                .child(
                    text(degrees(now.celsius), digits, inks.label)
                        .font_weight(300)
                        .line_height(1.0),
                ),
        )
        .child(
            rect()
                .cross_align(Alignment::End)
                .child(icon(now.sky, now.is_day, inks))
                .child(extreme('↑', today.high))
                .child(extreme('↓', today.low)),
        )
}

fn daily(city: City, weather: &Weather, inks: Inks) -> Rect {
    rect()
        .expanded()
        .main_align(Alignment::SpaceBetween)
        .child(summary(city, weather, inks))
        .children(
            weather.days[1..]
                .iter()
                .take(3)
                .map(|day| day_row(day, weekday(day.at), None, inks)),
        )
}

fn details(city: City, weather: &Weather, inks: Inks) -> Rect {
    let now = &weather.hours[0];
    let unknown = || "–".to_owned();
    let rows = [
        (
            tr!("weather-rain-chance"),
            now.rain_chance
                .map_or_else(unknown, |chance| format!("{chance:.0}%")),
        ),
        (tr!("weather-wind"), speed(now.wind)),
        (
            tr!("weather-uv-index"),
            now.uv_index
                .map_or_else(unknown, |index| format!("{index:.0}")),
        ),
        (tr!("weather-feels-like"), degrees(now.feels_like)),
    ];
    rect()
        .expanded()
        .main_align(Alignment::SpaceBetween)
        .child(summary(city, weather, inks))
        .children(rows.map(|(name, value)| {
            row()
                .child(
                    text(name, CAPTION, inks.label)
                        .font_weight(600)
                        .text_overflow(TextOverflow::Ellipsis)
                        .width(Size::flex(1.0)),
                )
                .child(text(value, CAPTION, inks.secondary).font_weight(600))
                .into_element()
        }))
}

fn sun_height(at: f32) -> f32 {
    (1.0 + (at * TAU).cos()) / 2.0
}

pub(super) enum Sun {
    Rises(i64),
    Sets(i64),
}

impl Sun {
    pub(super) fn name(&self) -> String {
        let full_day = MenuBar::load().clock_24_hour;
        match *self {
            Sun::Rises(at) => tr!("weather-sunrise-at", time = time_name(at, full_day)),
            Sun::Sets(at) => tr!("weather-sunset-at", time = time_name(at, full_day)),
        }
    }
}

fn local_now(weather: &Weather) -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
        + weather.offset
}

pub(super) fn next_sun(weather: &Weather) -> [Sun; 2] {
    let now = local_now(weather);
    let [today, tomorrow] = [weather.days[0], weather.days[1]];
    if now < today.sunrise {
        [Sun::Rises(today.sunrise), Sun::Sets(today.sunset)]
    } else if now < today.sunset {
        [Sun::Sets(today.sunset), Sun::Rises(tomorrow.sunrise)]
    } else {
        [Sun::Rises(tomorrow.sunrise), Sun::Sets(tomorrow.sunset)]
    }
}

fn sunrise_and_sunset(weather: &Weather, inks: Inks) -> Rect {
    let now = local_now(weather);
    let full_day = MenuBar::load().clock_24_hour;
    let today = weather.days[0];
    let [next, other] = next_sun(weather);
    let (heading, next) = match next {
        Sun::Rises(at) => (tr!("weather-sunrise"), at),
        Sun::Sets(at) => (tr!("weather-sunset"), at),
    };
    let share = |at: i64| at.rem_euclid(DAY_SECONDS) as f32 / DAY_SECONDS as f32;
    let width = WIDGET_SMALL - 2.0 * WIDGET_PADDING;
    let point = |at: f32| {
        let inset = WIDGET_DAY_BAR;
        (
            at * width,
            inset + sun_height(at) * (WIDGET_SUN_PATH - 2.0 * inset),
        )
    };
    let path: String = (0..=PATH_STEPS)
        .map(|step| {
            let (x, y) = point(step as f32 / PATH_STEPS as f32);
            format!("{}{x:.2} {y:.2}", if step == 0 { "M" } else { "L" })
        })
        .collect();
    let (_, horizon) = point(share(today.sunrise));
    let (x, y) = point(share(now));
    let shapes = format!(
        r#"<path d="{path}" fill="none" stroke="black" stroke-width="2"/><path d="M0 {horizon:.2}H{width}" stroke="black"/>"#
    );
    let sun = format!(r#"<circle cx="{x:.2}" cy="{y:.2}" r="{WIDGET_DAY_BAR}"/>"#);
    rect()
        .expanded()
        .main_align(Alignment::SpaceBetween)
        .child(
            rect()
                .child(text(heading.to_uppercase(), CAPTION, inks.label).font_weight(600))
                .child(text(time_name(next, full_day), LARGE_TITLE, inks.label)),
        )
        .child(
            rect()
                .width(Size::px(width))
                .height(Size::px(WIDGET_SUN_PATH))
                .child(drawing(width, width, inks.secondary, &shapes))
                .child(drawing(width, width, inks.label, &sun)),
        )
        .child(text(other.name(), CAPTION, inks.label).font_weight(600))
}

fn headed(city: City, title: &'static str, symbol: Element, inks: Inks) -> Rect {
    rect().child(place(city, inks)).child(
        row()
            .spacing(WIDGET_DAY_BAR)
            .child(symbol)
            .child(text(title, CAPTION, inks.secondary).font_weight(600)),
    )
}

pub(super) const UV_LEVELS: [f32; 4] = [3.0, 6.0, 8.0, 11.0];
const AMERICAN_AIR_LEVELS: [f32; 5] = [51.0, 101.0, 151.0, 201.0, 301.0];
const EUROPEAN_AIR_LEVELS: [f32; 5] = [20.0, 40.0, 60.0, 80.0, 100.0];

fn level(value: f32, levels: &[f32]) -> usize {
    levels.partition_point(|&start| start <= value)
}

fn gauge(value: f32, most: f32, word: String, inks: Inks) -> Rect {
    let share = (value / most).clamp(0.0, 1.0);
    let width = WIDGET_SMALL - 2.0 * WIDGET_PADDING - 2.0 * WIDGET_DAY_BAR;
    let bar = rect()
        .width(Size::fill())
        .height(Size::px(2.0 * WIDGET_DAY_BAR))
        .main_align(Alignment::Center)
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(WIDGET_DAY_BAR))
                .corner_radius(WIDGET_DAY_BAR)
                .background(color(inks.line)),
        )
        .child(
            rect()
                .position(Position::new_absolute().left(share * width).top(0.0))
                .width(Size::px(2.0 * WIDGET_DAY_BAR))
                .height(Size::px(2.0 * WIDGET_DAY_BAR))
                .corner_radius(WIDGET_DAY_BAR)
                .background(color(inks.label)),
        );
    rect()
        .width(Size::fill())
        .child(text(format!("{value:.0}"), LARGE_TITLE, inks.label))
        .child(text(word, CAPTION, inks.label).font_weight(600))
        .child(rect().height(Size::px(2.0 * WIDGET_DAY_BAR)))
        .child(bar)
}

fn spread() -> Rect {
    rect().expanded().main_align(Alignment::SpaceBetween)
}

fn uv_index(city: City, weather: &Weather, inks: Inks) -> Rect {
    let symbol = icon(Sky::Clear, true, inks).into_element();
    let index = weather.hours[0].uv_index.unwrap_or_default();
    let word = tr!("weather-uv-level", level = level(index, &UV_LEVELS));
    spread()
        .child(headed(city, tr!("weather-uv-index"), symbol, inks))
        .child(gauge(index, UV_LEVELS[3], word, inks))
}

pub(super) fn worst_air(city: City) -> f32 {
    match is_european(city) {
        true => EUROPEAN_AIR_LEVELS[4],
        false => AMERICAN_AIR_LEVELS[4],
    }
}

fn next_hour_rain(city: City, weather: &Weather, inks: Inks) -> Rect {
    let symbol = icon(Sky::Rain, true, inks).into_element();
    let heading = headed(city, tr!("weather-next-hour"), symbol, inks);
    let Some(rain) = &weather.rain else {
        return spread()
            .child(heading)
            .child(text(tr!("weather-unavailable"), CAPTION, inks.secondary).max_lines(3));
    };
    let wet = rain.iter().position(|&millimeters| millimeters > 0.0);
    let words = match wet {
        None => tr!("weather-no-rain").to_owned(),
        Some(0) => tr!("weather-rain-now").to_owned(),
        Some(quarter) => {
            let minutes = quarter * 60 / QUARTERS;
            tr!("weather-rain-in", minutes = minutes)
        }
    };
    let most = rain.iter().copied().fold(1.0, f32::max);
    let bars = row()
        .height(Size::px(WIDGET_SUN_PATH))
        .cross_align(Alignment::End)
        .spacing(WIDGET_DAY_BAR)
        .children(rain.iter().map(|&millimeters| {
            let height = WIDGET_DAY_BAR + millimeters / most * (WIDGET_SUN_PATH - WIDGET_DAY_BAR);
            rect()
                .width(Size::flex(1.0))
                .height(Size::px(height))
                .corner_radius(WIDGET_DAY_BAR / 2.0)
                .background(color(match millimeters > 0.0 {
                    true => inks.rain,
                    false => inks.line,
                }))
                .into_element()
        }));
    spread().child(heading).child(bars).child(
        text(words, CAPTION, inks.label)
            .font_weight(600)
            .width(Size::fill())
            .max_lines(2),
    )
}

#[derive(PartialEq)]
struct AirQuality {
    city: City,
    inks: Inks,
}

impl Component for AirQuality {
    fn render(&self) -> impl IntoElement {
        let Self { city, inks } = *self;
        let air = use_air(city);
        let (levels, scale, name) = match is_european(city) {
            true => (EUROPEAN_AIR_LEVELS, "european", tr!("weather-air-european")),
            false => (AMERICAN_AIR_LEVELS, "american", tr!("weather-air-american")),
        };
        let symbol = icon(Sky::Fog, true, inks).into_element();
        spread()
            .child(headed(city, name, symbol, inks))
            .child(match *air.read() {
                Some(index) => {
                    let level = level(index, &levels);
                    let word = tr!("weather-air-level", scale = scale, level = level);
                    gauge(index, worst_air(city), word, inks)
                }
                None => rect()
                    .child(text(tr!("weather-unavailable"), CAPTION, inks.secondary).max_lines(3)),
            })
    }
}

#[derive(PartialEq)]
pub struct Forecast {
    pub kind: WidgetKind,
    pub size: WidgetSize,
    pub city: City,
    pub tones: Tones,
    pub faded: f32,
}

impl Component for Forecast {
    fn render_key(&self) -> DiffKey {
        (&self.city).into()
    }

    fn render(&self) -> impl IntoElement {
        use_clock().read();
        let weather = use_weather(self.city);
        let weather = weather.read();
        let inks = Inks::on_sky(self.tones, self.faded);
        let now = weather.as_ref().map(|weather| weather.hours[0]);
        let is_day = now.is_none_or(|now| now.is_day);
        let clear = now.is_none_or(|now| matches!(now.sky, Sky::Clear | Sky::PartlyCloudy));
        let sky = match (clear, is_day) {
            (true, true) => WIDGET_SKY_CLEAR_DAY,
            (true, false) => WIDGET_SKY_CLEAR_NIGHT,
            (false, true) => WIDGET_SKY_CLOUDY_DAY,
            (false, false) => WIDGET_SKY_CLOUDY_NIGHT,
        };
        let points = points(self.size);
        rect()
            .width(Size::px(points.width))
            .height(Size::px(points.height))
            .padding(WIDGET_PADDING)
            .corner_radius(continuous_corner(WIDGET_RADIUS))
            .background(shaded(blended(sky, self.tones.background, self.faded)))
            .child(match &*weather {
                Some(weather) => match self.kind {
                    WidgetKind::DailyForecast => daily(self.city, weather, inks),
                    WidgetKind::WeatherDetails => details(self.city, weather, inks),
                    WidgetKind::SunriseAndSunset => sunrise_and_sunset(weather, inks),
                    WidgetKind::UvIndex => uv_index(self.city, weather, inks),
                    WidgetKind::NextHourRain => next_hour_rain(self.city, weather, inks),
                    WidgetKind::AirQuality => rect().expanded().child(AirQuality {
                        city: self.city,
                        inks,
                    }),
                    _ => forecast(self.city, self.size, weather, inks),
                },
                None => rect()
                    .expanded()
                    .child(place(self.city, inks))
                    .child(text(tr!("weather-unavailable"), CAPTION, inks.secondary).max_lines(3)),
            })
    }
}
