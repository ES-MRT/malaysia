use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::path::Path;
use std::time::SystemTime;

use bk::style::text;
use bk::symbol::{Image, TemplateRenderingMode};
use bk::theme::color;
use config::{City, MenuBar, WidgetSize};
use ctdesign::{BODY, CAPTION_2, HEADLINE, Rgba};
use design::{
    WIDGET_CLOCK_HAND_NECK, WIDGET_CLOCK_HAND_WIDTH, WIDGET_CLOCK_HOUR_HAND, WIDGET_CLOCK_HUB,
    WIDGET_CLOCK_MINUTE_HAND, WIDGET_CLOCK_NUMERAL, WIDGET_CLOCK_NUMERAL_RING,
    WIDGET_CLOCK_SECOND_HAND, WIDGET_CLOCK_SECOND_WIDTH, WIDGET_CLOCK_TICK,
    WIDGET_CLOCK_TICK_WIDTH, WIDGET_CLOCK_WORDS, WIDGET_CLOCK_WORDS_FADE, WIDGET_CLOCK_WORDS_SIZE,
    WIDGET_DIAL_DIGITS, WIDGET_DIAL_FADE, WIDGET_DIAL_TICK, WIDGET_DIAL_TICK_WIDTH,
    WIDGET_DIAL_WORDS, WIDGET_GAP, WIDGET_INSET, WIDGET_PADDING, WIDGET_SMALL,
};
use freya_core::prelude::*;
use torin::prelude::{Alignment, Content, Direction, Gaps, Position, Size};
use tz::TimeZone;

use super::Tones;
use crate::localize::tr;
use crate::shared::feeds::clock::{time, use_clock, use_second};
use crate::shared::look::colors::{ORANGE, tint};

const DAY: i64 = 86_400;
const GAP: f32 = WIDGET_GAP / 2.0;
const FAINT: f32 = 0.35;
const DIGIT_HEIGHT: f32 = 58.4;
const DIGIT_GAP: f32 = 4.4;
const COLON: (f32, &str) = (
    10.4,
    r#"<path d="M5.2 14.4h.01M5.2 44h.01" stroke-width="10.4" stroke-linecap="round"/>"#,
);
const DIGITS: [(f32, &str); 10] = [
    (
        26.8,
        r#"<path d="M4.4 13.4a9 9 0 0 1 18 0V45a9 9 0 0 1-18 0Z"/>"#,
    ),
    (18.0, r#"<path d="M1.5 12.6L10.4 4.4H13.6V58.4"/>"#),
    (
        26.0,
        r#"<path d="M4.4 20V13.2a8.6 8.6 0 0 1 17.2 0C21.6 24.5 14 34 5 54H25.6"/>"#,
    ),
    (
        26.8,
        r#"<path d="M4.4 19V13.4a9 9 0 0 1 18 0V18a9 9 0 0 1-9 9.6H9.6H13.4a9 9 0 0 1 9 9.6V45a9 9 0 0 1-18 0V39.4"/>"#,
    ),
    (28.0, r#"<path d="M15 0V4L5 43.6H28M19 25V58.4"/>"#),
    (
        26.8,
        r#"<path d="M24 4.4H6V29.5C8 26 10.5 24.2 13.8 24.2a8.6 8.6 0 0 1 8.6 8.6V45a9 9 0 0 1-18 0V40.5"/>"#,
    ),
    (
        26.8,
        r#"<path d="M22.4 18V13.4a9 9 0 0 0-18 0V45a9 9 0 0 0 18 0V34.4a9 9 0 0 0-18 0"/>"#,
    ),
    (24.0, r#"<path d="M0 4.4H19.6C16 20 11 36 9 56V58.4"/>"#),
    (
        26.8,
        r#"<path d="M13.4 28a8.4 8.4 0 0 1-8.4-8.4V12.8a8.4 8.4 0 0 1 16.8 0V19.6a8.4 8.4 0 0 1-8.4 8.4a9 9 0 0 1 9 9V45a9 9 0 0 1-18 0V37a9 9 0 0 1 9-9Z"/>"#,
    ),
    (
        26.8,
        r#"<path d="M4.4 40.4V45a9 9 0 0 0 18 0V13.4a9 9 0 0 0-18 0V24a9 9 0 0 0 18 0"/>"#,
    ),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Moment {
    local: i64,
    ahead: i64,
}

pub(super) fn now() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

impl Moment {
    pub(super) fn of(city: Option<City>) -> Moment {
        let now = now();
        let here = offset("", now);
        let there = city.map_or(here, |city| offset(city.zone(), now));
        Moment {
            local: now + there,
            ahead: there - here,
        }
    }

    pub(super) fn hour_and_minute(self) -> (u32, u32) {
        let minutes = self.local.rem_euclid(DAY) / 60;
        ((minutes / 60) as u32, (minutes % 60) as u32)
    }

    fn is_night(self) -> bool {
        !(6..18).contains(&self.hour_and_minute().0)
    }

    fn day(self) -> &'static str {
        let here = (self.local - self.ahead).div_euclid(DAY);
        match self.local.div_euclid(DAY) - here {
            ..0 => tr!("yesterday"),
            0 => tr!("today"),
            1.. => tr!("tomorrow"),
        }
    }

    fn hours_ahead(self) -> String {
        let (hours, minutes) = (self.ahead.abs() / 3600, self.ahead.abs() / 60 % 60);
        let sign = if self.ahead < 0 { '−' } else { '+' };
        match minutes {
            0 => format!("{sign}{hours}"),
            minutes => format!("{sign}{hours}:{minutes:02}"),
        }
    }

    fn difference(self) -> String {
        tr!("widget-city-hours", hours = self.hours_ahead())
    }

    fn spoken(self) -> String {
        let (hour, minute) = self.hour_and_minute();
        time(hour, minute, MenuBar::load().clock_24_hour)
    }
}

fn stays_in_the_zone_folders(zone: &str) -> bool {
    Path::new(zone)
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)))
}

fn read_zone(zone: &str) -> Option<TimeZone> {
    if !stays_in_the_zone_folders(zone) {
        return None;
    }
    std::env::var_os("TZDIR")
        .iter()
        .map(Path::new)
        .chain(["/etc/zoneinfo", "/usr/share/zoneinfo"].map(Path::new))
        .find_map(|zones| std::fs::read(zones.join(zone)).ok())
        .and_then(|data| TimeZone::from_tz_data(&data).ok())
}

pub(super) fn offset(zone: &str, now: i64) -> i64 {
    if zone.is_empty() {
        return config::local_time(now).tm_gmtoff;
    }
    known_offset(zone, now).unwrap_or_default()
}

pub(super) fn known_offset(zone: &str, now: i64) -> Option<i64> {
    thread_local! {
        static ZONES: RefCell<HashMap<String, Option<TimeZone>>> = RefCell::default();
    }
    ZONES.with_borrow_mut(|zones| {
        if !zones.contains_key(zone) {
            zones.insert(zone.to_owned(), read_zone(zone));
        }
        let local = zones[zone].as_ref()?.find_local_time_type(now).ok()?;
        Some(i64::from(local.ut_offset()))
    })
}

pub(super) fn city_name(city: City) -> String {
    tr!("city", city = city.key())
}

fn drawing(diameter: f32, ink: Rgba, shapes: &str) -> Image {
    Image::data(
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-1 -1 2 2" stroke="black" stroke-linecap="round">{shapes}</svg>"#
        )
        .into_bytes(),
    )
    .rendering_mode(TemplateRenderingMode::Template)
    .color(ink)
    .frame(diameter, diameter)
}

pub(super) fn line(turn: f32, [from, to]: [f32; 2], width: f32) -> String {
    let (sin, cos) = (turn * TAU).sin_cos();
    let (x1, y1, x2, y2) = (from * sin, -from * cos, to * sin, -to * cos);
    format!(r#"<path d="M{x1} {y1}L{x2} {y2}" stroke-width="{width}"/>"#)
}

fn ticks() -> String {
    (0..60)
        .map(|minute| {
            let tick = line(
                minute as f32 / 60.0,
                WIDGET_CLOCK_TICK,
                WIDGET_CLOCK_TICK_WIDTH,
            );
            match minute % 5 {
                0 => tick,
                _ => format!(r#"<g opacity="{FAINT}">{tick}</g>"#),
            }
        })
        .collect()
}

fn hands(hour: u32, minute: u32) -> String {
    let minutes = minute as f32 / 60.0;
    let [neck, neck_width] = WIDGET_CLOCK_HAND_NECK;
    let hand = |turn: f32, reach: f32| {
        let blunt = reach - WIDGET_CLOCK_HAND_WIDTH / 2.0;
        line(turn, [0.0, neck], neck_width) + &line(turn, [neck, blunt], WIDGET_CLOCK_HAND_WIDTH)
    };
    let [hub, ..] = WIDGET_CLOCK_HUB;
    hand((hour as f32 + minutes) / 12.0, WIDGET_CLOCK_HOUR_HAND)
        + &hand(minutes, WIDGET_CLOCK_MINUTE_HAND)
        + &format!(r#"<circle r="{hub}" stroke="none"/>"#)
}

fn over() -> Rect {
    rect().position(Position::new_absolute().left(0.0).top(0.0))
}

#[derive(PartialEq)]
struct SecondHand {
    diameter: f32,
    ink: Rgba,
    pin: Rgba,
}

impl Component for SecondHand {
    fn render(&self) -> impl IntoElement {
        let second = use_second();
        let [_, hub, pin] = WIDGET_CLOCK_HUB;
        let turn = *second.read() as f32 / 60.0;
        let hand = line(turn, WIDGET_CLOCK_SECOND_HAND, WIDGET_CLOCK_SECOND_WIDTH);
        let shapes = format!(r#"{hand}<circle r="{hub}" stroke="none"/>"#);
        let pin_shape = format!(r#"<circle r="{pin}" stroke="none"/>"#);
        over()
            .width(Size::px(self.diameter))
            .height(Size::px(self.diameter))
            .child(drawing(self.diameter, self.ink, &shapes))
            .child(over().child(drawing(self.diameter, self.pin, &pin_shape)))
    }
}

#[derive(PartialEq)]
struct Face {
    diameter: f32,
    moment: Moment,
    words: [Option<String>; 2],
    seconds: bool,
    tones: Tones,
}

impl Component for Face {
    fn render(&self) -> impl IntoElement {
        let (diameter, radius) = (self.diameter, self.diameter / 2.0);
        let night = self.words[0].is_some() && self.moment.is_night();
        let (dial, ink) = self.tones.faces[usize::from(night)];
        let (hour, minute) = self.moment.hour_and_minute();
        let numeral = WIDGET_CLOCK_NUMERAL * radius;
        let numerals = (1..=12).map(|hour: u32| {
            let (sin, cos) = (hour as f32 / 12.0 * TAU).sin_cos();
            let ring = WIDGET_CLOCK_NUMERAL_RING * radius;
            rect()
                .position(
                    Position::new_absolute()
                        .left(radius + ring * sin - numeral)
                        .top(radius - ring * cos - numeral),
                )
                .width(Size::px(2.0 * numeral))
                .height(Size::px(2.0 * numeral))
                .center()
                .child(
                    text(hour.to_string(), BODY, ink)
                        .font_size(numeral)
                        .font_weight(700),
                )
                .into_element()
        });
        let band = 2.0 * numeral;
        let words = self.words.iter().zip(WIDGET_CLOCK_WORDS);
        let words = words.filter_map(|(word, below)| {
            let word = text(word.clone()?, BODY, ink)
                .font_size(WIDGET_CLOCK_WORDS_SIZE * numeral)
                .font_weight(600);
            let shown = rect()
                .position(
                    Position::new_absolute()
                        .left(0.0)
                        .top(radius * (1.0 + below) - band / 2.0),
                )
                .width(Size::px(diameter))
                .height(Size::px(band))
                .center()
                .opacity(1.0 - WIDGET_CLOCK_WORDS_FADE)
                .child(word);
            Some(shown.into_element())
        });
        rect()
            .width(Size::px(diameter))
            .height(Size::px(diameter))
            .corner_radius(radius)
            .background(color(dial))
            .child(over().child(drawing(diameter, ink, &ticks())))
            .children(numerals)
            .children(words)
            .child(over().child(drawing(diameter, ink, &hands(hour, minute))))
            .maybe_child(self.seconds.then(|| SecondHand {
                diameter,
                ink: tint(ORANGE),
                pin: dial,
            }))
    }
}

#[derive(PartialEq)]
pub struct Clock {
    pub city: Option<City>,
    pub tones: Tones,
    pub seconds: bool,
}

impl Component for Clock {
    fn render(&self) -> impl IntoElement {
        use_clock().read();
        let moment = Moment::of(self.city);
        rect()
            .a11y_role(AccessibilityRole::Label)
            .a11y_alt(spoken(self.city, moment))
            .child(Face {
                diameter: WIDGET_SMALL - 2.0 * WIDGET_INSET,
                moment,
                words: [self.city.map(code), self.city.map(|_| moment.hours_ahead())],
                seconds: self.seconds,
                tones: self.tones,
            })
    }
}

pub(super) fn spoken(city: Option<City>, moment: Moment) -> String {
    match city {
        Some(city) => format!("{}, {}, {}", city_name(city), moment.day(), moment.spoken()),
        None => moment.spoken(),
    }
}

fn code(city: City) -> String {
    let name = city_name(city);
    name.chars().take(3).collect::<String>().to_uppercase()
}

fn digits(time: &str) -> String {
    let mut shapes = String::new();
    let mut right = 0.0;
    for sign in time.chars() {
        let (width, shape) = match sign.to_digit(10) {
            Some(digit) => DIGITS[digit as usize],
            None => COLON,
        };
        shapes += &format!(r#"<g transform="translate({right} 0)">{shape}</g>"#);
        right += width + DIGIT_GAP;
    }
    let width = right - DIGIT_GAP;
    let scale = (WIDGET_DIAL_DIGITS / width).min(1.0);
    let [left, top] = [width, DIGIT_HEIGHT].map(|side| (WIDGET_SMALL - side * scale) / 2.0);
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDGET_SMALL} {WIDGET_SMALL}"><g transform="translate({left} {top}) scale({scale})" fill="none" stroke="black" stroke-width="8.8" stroke-linejoin="round">{shapes}</g></svg>"#
    )
}

fn square_ticks(second: Option<u64>) -> String {
    let [from, to] = WIDGET_DIAL_TICK;
    (0..60)
        .map(|minute| {
            let turn = minute as f32 / 60.0;
            let (sin, cos) = (turn * TAU).sin_cos();
            let edge = 1.0 / sin.abs().max(cos.abs());
            let age = second.map_or(0, |second| (second + 60 - minute) % 60);
            let opacity = 1.0 - age as f32 / 60.0 * WIDGET_DIAL_FADE;
            let tick = line(turn, [from * edge, to * edge], WIDGET_DIAL_TICK_WIDTH);
            format!(r#"<g opacity="{opacity}">{tick}</g>"#)
        })
        .collect()
}

#[derive(PartialEq)]
struct SquareTicks {
    ink: Rgba,
}

impl Component for SquareTicks {
    fn render(&self) -> impl IntoElement {
        let second = use_second();
        drawing(WIDGET_SMALL, self.ink, &square_ticks(Some(*second.read())))
    }
}

#[derive(PartialEq)]
pub struct Digital {
    pub city: City,
    pub tones: Tones,
    pub seconds: bool,
}

impl Component for Digital {
    fn render(&self) -> impl IntoElement {
        use_clock().read();
        let (city, tones) = (self.city, self.tones);
        let ink = Rgba {
            a: 1.0,
            ..tones.label
        };
        let moment = Moment::of(Some(city));
        let ticks = match self.seconds {
            true => SquareTicks { ink }.into_element(),
            false => drawing(WIDGET_SMALL, ink, &square_ticks(None)).into_element(),
        };
        let time = Image::data(digits(&moment.spoken()).into_bytes())
            .rendering_mode(TemplateRenderingMode::Template)
            .color(ink)
            .frame(WIDGET_SMALL, WIDGET_SMALL);
        let small = |content: String| text(content, HEADLINE, tones.secondary).font_weight(600);
        rect()
            .expanded()
            .a11y_role(AccessibilityRole::Label)
            .a11y_alt(spoken(Some(city), moment))
            .child(over().child(ticks))
            .child(over().child(time))
            .child(
                over()
                    .expanded()
                    .padding(Gaps::new_symmetric(WIDGET_DIAL_WORDS, 0.0))
                    .main_align(Alignment::SpaceBetween)
                    .cross_align(Alignment::Center)
                    .child(small(code(city)))
                    .child(small(moment.hours_ahead())),
            )
    }
}

#[derive(PartialEq)]
pub struct WorldClock {
    pub cities: [City; 4],
    pub size: WidgetSize,
    pub tones: Tones,
    pub seconds: bool,
}

impl Component for WorldClock {
    fn render(&self) -> impl IntoElement {
        use_clock().read();
        let tones = self.tones;
        let labelled = self.size != WidgetSize::Small;
        let diameter = (WIDGET_SMALL - 2.0 * WIDGET_PADDING - GAP) / 2.0;
        let clock = |city: City| {
            let moment = Moment::of(Some(city));
            let face = Face {
                diameter,
                moment,
                words: [Some(code(city)), None],
                seconds: self.seconds,
                tones,
            };
            let line = |content: String, ink: Rgba| {
                text(content, CAPTION_2, ink)
                    .width(Size::fill())
                    .text_align(TextAlign::Center)
                    .text_overflow(TextOverflow::Ellipsis)
            };
            rect()
                .a11y_role(AccessibilityRole::Label)
                .a11y_alt(spoken(Some(city), moment))
                .width(match labelled {
                    true => Size::flex(1.0),
                    false => Size::px(diameter),
                })
                .cross_align(Alignment::Center)
                .child(face)
                .maybe(labelled, |clock| {
                    clock
                        .child(line(city_name(city), tones.label).font_weight(600))
                        .child(line(moment.day().to_owned(), tones.secondary))
                        .child(line(moment.difference(), tones.secondary))
                })
                .into_element()
        };
        let row = |cities: &[City]| {
            rect()
                .width(Size::fill())
                .direction(Direction::Horizontal)
                .content(Content::flex())
                .spacing(match labelled {
                    true => 0.0,
                    false => GAP,
                })
                .children(cities.iter().copied().map(clock))
                .into_element()
        };
        let columns = if labelled { 4 } else { 2 };
        rect()
            .expanded()
            .main_align(Alignment::Center)
            .spacing(GAP)
            .children(self.cities.chunks(columns).map(row))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_city_ahead_of_midnight_is_tomorrow_and_says_how_far_ahead_it_is() {
        let evening = 20 * 3600;
        let mumbai = Moment {
            local: evening + 19_800,
            ahead: 19_800,
        };
        assert_eq!(mumbai.hour_and_minute(), (1, 30));
        assert!(mumbai.is_night());
        assert_eq!(mumbai.day(), tr!("tomorrow"));
        assert_eq!(mumbai.hours_ahead(), "+5:30");
        let west = Moment {
            local: -3600,
            ahead: -7200,
        };
        assert_eq!(west.day(), tr!("yesterday"));
        assert_eq!(west.hours_ahead(), "−2");
    }

    #[test]
    fn a_zone_named_by_a_calendar_is_read_only_from_the_zone_folders() {
        assert!(stays_in_the_zone_folders("Europe/Madrid"));
        assert!(!stays_in_the_zone_folders("/dev/zero"));
        assert!(!stays_in_the_zone_folders("../../dev/zero"));
    }
}
