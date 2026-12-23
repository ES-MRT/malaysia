use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::path::Path;
use std::time::SystemTime;

use bk::style::text;
use bk::symbol::{Image, TemplateRenderingMode};
use bk::theme::color;
use ctdesign::{BODY, CAPTION, CAPTION_2, HEADLINE, LARGE_TITLE, Rgba};
use freya_core::prelude::*;
use malaysia_config::{City, MenuBar, WidgetSize};
use malaysia_design::{
    WIDGET_CLOCK_HAND_NECK, WIDGET_CLOCK_HAND_WIDTH, WIDGET_CLOCK_HOUR_HAND, WIDGET_CLOCK_HUB,
    WIDGET_CLOCK_MINUTE_HAND, WIDGET_CLOCK_NUMERAL, WIDGET_CLOCK_NUMERAL_RING,
    WIDGET_CLOCK_SECOND_HAND, WIDGET_CLOCK_SECOND_WIDTH, WIDGET_CLOCK_TICK,
    WIDGET_CLOCK_TICK_WIDTH, WIDGET_DIGITS, WIDGET_INSET, WIDGET_SMALL,
};
use torin::prelude::{Alignment, Content, Direction, Position, Size};
use tz::TimeZone;

use super::Tones;
use crate::localize::tr;
use crate::menubar::clock::{time, use_clock, use_second};
use crate::menubar::control_center::{ORANGE, tint};

const DAY: i64 = 86_400;
const FAINT: f32 = 0.35;
const CODE: f32 = 0.7;
const CODE_BAND: f32 = 1.2;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Moment {
    local: i64,
    ahead: i64,
}

impl Moment {
    fn of(city: Option<City>) -> Moment {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs() as i64);
        let here = offset("", now);
        let there = city.map_or(here, |city| offset(city.zone(), now));
        Moment {
            local: now + there,
            ahead: there - here,
        }
    }

    fn hour_and_minute(self) -> (u32, u32) {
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

fn read_zone(zone: &str) -> Option<TimeZone> {
    if zone.is_empty() {
        return TimeZone::local().ok();
    }
    std::env::var_os("TZDIR")
        .iter()
        .map(Path::new)
        .chain(["/etc/zoneinfo", "/usr/share/zoneinfo"].map(Path::new))
        .find_map(|zones| std::fs::read(zones.join(zone)).ok())
        .and_then(|data| TimeZone::from_tz_data(&data).ok())
}

pub(super) fn offset(zone: &str, now: i64) -> i64 {
    thread_local! {
        static ZONES: RefCell<HashMap<String, Option<TimeZone>>> = RefCell::default();
    }
    ZONES.with_borrow_mut(|zones| {
        if !zones.contains_key(zone) {
            zones.insert(zone.to_owned(), read_zone(zone));
        }
        zones[zone]
            .as_ref()
            .and_then(|zone| zone.find_local_time_type(now).ok())
            .map_or(0, |local| i64::from(local.ut_offset()))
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

fn line(turn: f32, [from, to]: [f32; 2], width: f32) -> String {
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
        let hand = line(0.0, WIDGET_CLOCK_SECOND_HAND, WIDGET_CLOCK_SECOND_WIDTH);
        let shapes = format!(r#"{hand}<circle r="{hub}" stroke="none"/>"#);
        let pin_shape = format!(r#"<circle r="{pin}" stroke="none"/>"#);
        over()
            .width(Size::px(self.diameter))
            .height(Size::px(self.diameter))
            .rotate(*second.read() as f32 * 6.0)
            .child(drawing(self.diameter, self.ink, &shapes))
            .child(over().child(drawing(self.diameter, self.pin, &pin_shape)))
    }
}

#[derive(PartialEq)]
struct Face {
    diameter: f32,
    moment: Moment,
    code: Option<String>,
    seconds: bool,
    tones: Tones,
}

impl Component for Face {
    fn render(&self) -> impl IntoElement {
        let (diameter, radius) = (self.diameter, self.diameter / 2.0);
        let night = self.code.is_some() && self.moment.is_night();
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
        let code = self.code.clone().map(|code| {
            over()
                .width(Size::px(diameter))
                .height(Size::px(radius * CODE_BAND))
                .center()
                .opacity(1.0 - FAINT)
                .child(
                    text(code, BODY, ink)
                        .font_size(numeral * CODE)
                        .font_weight(600),
                )
        });
        rect()
            .width(Size::px(diameter))
            .height(Size::px(diameter))
            .corner_radius(radius)
            .background(color(dial))
            .child(over().child(drawing(diameter, ink, &ticks())))
            .children(numerals)
            .maybe_child(code)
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
                code: self.city.map(code),
                seconds: self.seconds,
                tones: self.tones,
            })
    }
}

fn spoken(city: Option<City>, moment: Moment) -> String {
    match city {
        Some(city) => format!("{}, {}, {}", city_name(city), moment.day(), moment.spoken()),
        None => moment.spoken(),
    }
}

fn code(city: City) -> String {
    let name = city_name(city);
    name.chars().take(3).collect::<String>().to_uppercase()
}

#[derive(PartialEq)]
pub struct Digital {
    pub city: City,
    pub tones: Tones,
}

impl Component for Digital {
    fn render(&self) -> impl IntoElement {
        use_clock().read();
        let (city, tones) = (self.city, self.tones);
        let moment = Moment::of(Some(city));
        rect()
            .expanded()
            .main_align(Alignment::SpaceBetween)
            .child(
                rect()
                    .width(Size::fill())
                    .child(
                        text(city_name(city), HEADLINE, tones.label)
                            .width(Size::fill())
                            .text_overflow(TextOverflow::Ellipsis),
                    )
                    .child(text(moment.day(), CAPTION, tones.secondary))
                    .child(text(moment.difference(), CAPTION, tones.secondary)),
            )
            .child(text(
                moment.spoken(),
                LARGE_TITLE.scaled(WIDGET_DIGITS),
                tones.label,
            ))
    }
}

#[derive(PartialEq)]
pub struct WorldClock {
    pub cities: [City; 4],
    pub size: WidgetSize,
    pub tones: Tones,
}

impl Component for WorldClock {
    fn render(&self) -> impl IntoElement {
        use_clock().read();
        let tones = self.tones;
        let labelled = self.size != WidgetSize::Small;
        let diameter = (WIDGET_SMALL - 3.0 * WIDGET_INSET) / 2.0;
        let clock = |city: City| {
            let moment = Moment::of(Some(city));
            let face = Face {
                diameter,
                moment,
                code: Some(code(city)),
                seconds: false,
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
                    false => WIDGET_INSET,
                })
                .children(cities.iter().copied().map(clock))
                .into_element()
        };
        let columns = if labelled { 4 } else { 2 };
        rect()
            .expanded()
            .main_align(Alignment::Center)
            .spacing(WIDGET_INSET)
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
}
