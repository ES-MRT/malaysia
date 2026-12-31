use std::borrow::Cow;
use std::f32::consts::TAU;
use std::time::Instant;

use bk::style::text;
use bk::symbol::{Image, Symbol};
use config::{BesideDate, City, MenuBar, Source, Widget, WidgetKind, WidgetSize};
use ctdesign::{BODY, Font, Rgba};
use design::{
    ACCESSORY_BAR, ACCESSORY_BATTERY, ACCESSORY_BATTERY_MIDDLE, ACCESSORY_BESIDE,
    ACCESSORY_CAPTION, ACCESSORY_CHARGE, ACCESSORY_DAY, ACCESSORY_DEVICE, ACCESSORY_DEVICE_BAR,
    ACCESSORY_DEVICE_PITCH, ACCESSORY_DISC_OPACITY, ACCESSORY_EVENT, ACCESSORY_EVENT_BAR,
    ACCESSORY_FORECAST, ACCESSORY_FORECAST_SYMBOL, ACCESSORY_GRID, ACCESSORY_HANDS, ACCESSORY_KNOB,
    ACCESSORY_LINE, ACCESSORY_QUOTE, ACCESSORY_QUOTE_LINE, ACCESSORY_RAIN, ACCESSORY_RAIN_BAR,
    ACCESSORY_RAIN_PITCH, ACCESSORY_SCALE, ACCESSORY_SONG, ACCESSORY_SONG_BAR,
    ACCESSORY_SONG_SYMBOL, ACCESSORY_SUN, ACCESSORY_SUN_SYMBOL, ACCESSORY_TASK,
    ACCESSORY_TASK_MARK, ACCESSORY_TASK_PITCH, ACCESSORY_TICK, ACCESSORY_TOLD,
    ACCESSORY_TOLD_SYMBOL, ACCESSORY_TRACK, ACCESSORY_VALUE, ACCESSORY_WEEKDAY,
};
use freya_core::prelude::*;
use services::bus::{Feed, use_live};
use services::power::DeviceKind;
use torin::prelude::{Alignment, Content, Direction, Gaps, Position, Size};

use super::agenda::{WEEK_AHEAD, day_name, hours};
use super::battery::{curve, drawn, name, percent, use_devices};
use super::calendar::use_today;
use super::clock::{Moment, city_name, line, spoken};
use super::events::{DAY, Event, local_now, next_event, upcoming};
use super::files::reminders;
use super::forecast::{
    Sun, UV_LEVELS, degrees, highest_and_lowest, hour_and_minute, next_sun, one_ink_icon, sky_name,
    weekday, worst_air,
};
use super::listing::Lead;
use super::net::use_refreshed;
use super::stocks::{numbers, path, quote, symbol_named};
use super::weather::{QUARTERS, Weather, use_air, use_weather};
use super::{is_personal, points, strip, title};
use crate::localize::tr;
use crate::shared::feeds::clock::{time, use_clock, use_second};
use crate::shared::feeds::mpris::{self, Playing};

const UNKNOWN: &str = "–";
const TASKS: usize = 3;
const DEVICES: usize = 2;

fn grown(length: f32) -> f32 {
    length * points(WidgetSize::Circle).width / ACCESSORY_GRID
}

pub(crate) fn faded(ink: Rgba, opacity: f32) -> Rgba {
    Rgba {
        a: ink.a * opacity,
        ..ink
    }
}

fn at(left: f32, top: f32) -> Rect {
    rect().position(Position::new_absolute().left(grown(left)).top(grown(top)))
}

fn words(
    content: impl Into<Cow<'static, str>>,
    [_, baseline, weight, size, opacity]: [f32; 5],
    ink: Rgba,
) -> Label {
    let [height, ascent] = ACCESSORY_LINE;
    text(content, BODY, faded(ink, opacity))
        .font_size(grown(size))
        .font_weight(weight as i32)
        .line_height(height)
        .text_overflow(TextOverflow::Ellipsis)
        .margin(Gaps::new(grown(baseline - size * ascent), 0.0, 0.0, 0.0))
}

fn centered(content: impl Into<Cow<'static, str>>, place: [f32; 5], ink: Rgba) -> Rect {
    let words = words(content, place, ink)
        .width(Size::fill())
        .text_align(TextAlign::Center);
    at(0.0, 0.0)
        .width(Size::px(grown(2.0 * place[0])))
        .child(words)
}

fn started(
    content: impl Into<Cow<'static, str>>,
    place: [f32; 5],
    lines: usize,
    ink: Rgba,
) -> Rect {
    let width = points(WidgetSize::Rectangle).width - grown(place[0]);
    let words = words(content, place, ink)
        .width(Size::fill())
        .max_lines(lines);
    at(place[0], 0.0).width(Size::px(width)).child(words)
}

fn paired([first, second]: [String; 2], [left, right]: [[f32; 5]; 2], ink: Rgba) -> Rect {
    at(left[0], 0.0)
        .width(Size::px(grown(right[0] - left[0])))
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .child(words(first, left, ink).width(Size::flex(1.0)))
        .child(words(second, right, ink))
}

fn lowered<const N: usize>(mut place: [f32; N], by: f32) -> [f32; N] {
    place[1] += by;
    place
}

fn symbol(shown: Symbol, [left, top, side]: [f32; 3], ink: Rgba) -> Rect {
    at(left, top).child(Image::system(shown).size(grown(side)).color(ink))
}

fn shapes(shapes: &str, size: WidgetSize, ink: Rgba) -> Rect {
    let room = points(size);
    let unit = grown(1.0);
    let shapes = format!(r#"<g transform="scale({unit})">{shapes}</g>"#);
    at(0.0, 0.0).child(strip(&shapes, (room.width, room.height), ink))
}

fn disc() -> String {
    let radius = ACCESSORY_GRID / 2.0;
    format!(
        r#"<circle cx="{radius}" cy="{radius}" r="{radius}" opacity="{ACCESSORY_DISC_OPACITY}"/>"#
    )
}

fn arc(from: f64, sweep: f64, opacity: f32) -> String {
    let [radius, width, _] = ACCESSORY_TRACK;
    let path = curve(f64::from(ACCESSORY_GRID / 2.0), radius.into(), from, sweep);
    format!(
        r#"<path d="{path}" fill="none" stroke="black" stroke-width="{width}" stroke-linecap="round" opacity="{opacity}"/>"#
    )
}

fn bar([left, top, width]: [f32; 3], share: f32) -> String {
    let [height, track] = ACCESSORY_BAR;
    let bar = |width: f32, opacity: f32| {
        let radius = height / 2.0;
        format!(
            r#"<rect x="{left}" y="{top}" width="{width}" height="{height}" rx="{radius}" opacity="{opacity}"/>"#
        )
    };
    let filled = (share.clamp(0.0, 1.0) * width).max(height);
    match share > 0.0 {
        true => bar(width, track) + &bar(filled, 1.0),
        false => bar(width, track),
    }
}

fn scaled(
    share: Option<f32>,
    value: String,
    caption: impl Into<Cow<'static, str>>,
    ink: Rgba,
) -> Rect {
    let [from, sweep] = ACCESSORY_SCALE;
    let [radius, _, opacity] = ACCESSORY_TRACK;
    let knob = share.map(|share| {
        let (sin, cos) = ((from + sweep * share.clamp(0.0, 1.0)) * TAU).sin_cos();
        let center = ACCESSORY_GRID / 2.0;
        let (x, y) = (center + radius * sin, center - radius * cos);
        format!(r#"<circle cx="{x}" cy="{y}" r="{ACCESSORY_KNOB}"/>"#)
    });
    let drawing = disc() + &arc(from.into(), sweep.into(), opacity) + &knob.unwrap_or_default();
    rect()
        .expanded()
        .child(shapes(&drawing, WidgetSize::Circle, ink))
        .child(centered(value, ACCESSORY_VALUE, ink))
        .child(centered(caption, ACCESSORY_CAPTION, ink))
}

fn told(
    shown: Symbol,
    heading: impl Into<Cow<'static, str>>,
    detail: &'static str,
    ink: Rgba,
) -> Rect {
    let [first, second] = ACCESSORY_TOLD;
    rect()
        .expanded()
        .child(symbol(shown, ACCESSORY_TOLD_SYMBOL, ink))
        .child(started(heading, first, 1, ink))
        .child(started(detail, second, 2, ink))
}

#[derive(PartialEq)]
pub(crate) struct Accessory {
    pub(crate) widget: Widget,
    pub(crate) ink: Rgba,
    pub(crate) hides_personal: bool,
}

impl Component for Accessory {
    fn render(&self) -> impl IntoElement {
        let ink = self.ink;
        let Widget {
            kind,
            size,
            cities,
            source,
            ..
        } = self.widget;
        let [city, ..] = cities.0;
        let points = points(size);
        rect()
            .a11y_role(AccessibilityRole::Group)
            .a11y_alt(title(kind))
            .width(Size::px(points.width))
            .height(Size::px(points.height))
            .child(match kind {
                other if !other.lock_sizes().contains(&size) => rect().into_element(),
                _ if self.hides_personal && is_personal(kind) => {
                    told(Symbol::LockScreen, title(kind), tr!("widget-locked"), ink).into_element()
                }
                WidgetKind::Battery => Batteries { size, ink }.into_element(),
                WidgetKind::Date => Today { ink }.into_element(),
                WidgetKind::City => Dial { city, ink }.into_element(),
                WidgetKind::AirQuality => Air { city, ink }.into_element(),
                WidgetKind::UpNext => UpNext { ink }.into_element(),
                WidgetKind::Reminders => Tasks { source, ink }.into_element(),
                WidgetKind::NowPlaying => Song { ink }.into_element(),
                WidgetKind::Symbol => Index { source, ink }.into_element(),
                _ => Sky {
                    kind,
                    size,
                    city,
                    ink,
                }
                .into_element(),
            })
    }
}

fn battery(middle: f32) -> String {
    let [width, height, radius, gap, tip, half_tip] = ACCESSORY_BATTERY;
    let left = (ACCESSORY_GRID - width) / 2.0;
    let top = middle - height / 2.0;
    let (after, above) = (left + width + gap, middle - half_tip);
    let below = 2.0 * half_tip;
    format!(
        r#"<rect x="{left}" y="{top}" width="{width}" height="{height}" rx="{radius}"/><path d="M{after} {above}a{tip} {half_tip} 0 0 1 0 {below}z"/>"#
    )
}

#[derive(PartialEq)]
struct Batteries {
    size: WidgetSize,
    ink: Rgba,
}

impl Component for Batteries {
    fn render(&self) -> impl IntoElement {
        let ink = self.ink;
        let devices = use_devices();
        let feed = devices.feed.read();
        let devices = match &*feed {
            Feed::Ready(devices) => &devices[..],
            _ => &[],
        };
        if self.size == WidgetSize::Circle {
            let [.., track] = ACCESSORY_TRACK;
            let around = disc() + &arc(0.0, 1.0, track);
            let face = rect().expanded();
            let Some(device) = devices.first() else {
                let drawing = around + &battery(ACCESSORY_GRID / 2.0);
                return face.child(shapes(&drawing, self.size, ink));
            };
            let charge = arc(0.0, device.percentage / 100.0, 1.0);
            let drawing = around + &charge + &battery(ACCESSORY_BATTERY_MIDDLE);
            let number = format!("{:.0}", device.percentage);
            return face.child(shapes(&drawing, self.size, ink)).child(centered(
                number,
                ACCESSORY_CHARGE,
                ink,
            ));
        }
        let mut shown: Vec<([String; 2], f32)> = devices
            .iter()
            .take(DEVICES)
            .map(|device| {
                let share = device.percentage as f32 / 100.0;
                ([name(device), percent(device)], share)
            })
            .collect();
        if shown.is_empty() {
            shown.push(([tr!("battery"), UNKNOWN].map(str::to_owned), 0.0));
        }
        rect()
            .expanded()
            .children(
                shown
                    .into_iter()
                    .enumerate()
                    .flat_map(|(row, (told, share))| {
                        let by = row as f32 * ACCESSORY_DEVICE_PITCH;
                        let places = ACCESSORY_DEVICE.map(|place| lowered(place, by));
                        let charge = bar(lowered(ACCESSORY_DEVICE_BAR, by), share);
                        [
                            paired(told, places, ink).into_element(),
                            shapes(&charge, self.size, ink).into_element(),
                        ]
                    }),
            )
    }
}

#[derive(PartialEq)]
struct Today {
    ink: Rgba,
}

impl Component for Today {
    fn render(&self) -> impl IntoElement {
        let ink = self.ink;
        let today = use_today();
        let weekday: u32 = today.weekday_from_monday() + 1;
        let weekday = tr!("clock-weekday", weekday = weekday).to_uppercase();
        rect()
            .expanded()
            .child(shapes(&disc(), WidgetSize::Circle, ink))
            .child(centered(weekday, ACCESSORY_WEEKDAY, ink))
            .child(centered(today.day.to_string(), ACCESSORY_DAY, ink))
    }
}

#[derive(PartialEq)]
struct Dial {
    city: City,
    ink: Rgba,
}

impl Component for Dial {
    fn render(&self) -> impl IntoElement {
        use_clock().read();
        let moment = Moment::of(Some(self.city));
        let (hour, minute) = moment.hour_and_minute();
        let [from, to, width, opacity] = ACCESSORY_TICK;
        let ticks: String = (0..12)
            .map(|hour| {
                let opacity = if hour % 3 == 0 { 1.0 } else { opacity };
                let tick = line(hour as f32 / 12.0, [from, to], width);
                format!(r#"<g opacity="{opacity}">{tick}</g>"#)
            })
            .collect();
        let minutes = minute as f32 / 60.0;
        let [short, long] = ACCESSORY_HANDS;
        let hand = |turn: f32, [reach, width]: [f32; 2]| line(turn, [0.0, reach], width);
        let hands = hand((hour as f32 + minutes) / 12.0, short) + &hand(minutes, long);
        let center = ACCESSORY_GRID / 2.0;
        let drawing = format!(
            r#"{}<g transform="translate({center} {center})" stroke="black" stroke-linecap="round">{ticks}{hands}</g>"#,
            disc()
        );
        rect()
            .expanded()
            .a11y_role(AccessibilityRole::Label)
            .a11y_alt(spoken(Some(self.city), moment))
            .child(shapes(&drawing, WidgetSize::Circle, self.ink))
    }
}

#[derive(PartialEq)]
struct Air {
    city: City,
    ink: Rgba,
}

impl Component for Air {
    fn render_key(&self) -> DiffKey {
        (&self.city).into()
    }

    fn render(&self) -> impl IntoElement {
        let index = *use_air(self.city).read();
        scaled(
            index.map(|index| index / worst_air(self.city)),
            index.map_or(UNKNOWN.to_owned(), |index| format!("{index:.0}")),
            tr!("accessory-air"),
            self.ink,
        )
    }
}

#[derive(PartialEq)]
struct UpNext {
    ink: Rgba,
}

impl Component for UpNext {
    fn render(&self) -> impl IntoElement {
        let ink = self.ink;
        let (events, _) = use_refreshed(Vec::new, || upcoming(WEEK_AHEAD).unwrap_or_default());
        use_clock().read();
        let today = local_now().div_euclid(DAY);
        let events = events.read();
        let Some(event) = next_event(&events, today) else {
            let nothing = tr!("accessory-no-events");
            return told(Symbol::Calendar, title(WidgetKind::UpNext), nothing, ink);
        };
        let day = event.day(today);
        let hours = match event.whole_day {
            true => tr!("accessory-all-day").to_owned(),
            false => hours(event),
        };
        let place: Vec<String> = (day != today)
            .then(|| day_name(day, today))
            .into_iter()
            .chain((!event.place.is_empty()).then(|| event.place.clone()))
            .collect();
        let [left, top, width, height] = ACCESSORY_EVENT_BAR;
        let radius = width / 2.0;
        let edge = format!(
            r#"<rect x="{left}" y="{top}" width="{width}" height="{height}" rx="{radius}"/>"#
        );
        let lines = [event.title.clone(), hours, place.join(" · ")];
        rect()
            .expanded()
            .child(shapes(&edge, WidgetSize::Rectangle, ink))
            .children(
                lines
                    .into_iter()
                    .zip(ACCESSORY_EVENT)
                    .map(|(words, place)| started(words, place, 1, ink).into_element()),
            )
    }
}

#[derive(PartialEq)]
struct Tasks {
    source: Source,
    ink: Rgba,
}

impl Component for Tasks {
    fn render_key(&self) -> DiffKey {
        (&self.source).into()
    }

    fn render(&self) -> impl IntoElement {
        let (source, ink) = (self.source, self.ink);
        let (left, _) = use_refreshed(Vec::new, move || {
            let rows = reminders(source.name()).rows.into_iter();
            rows.filter(|row| row.lead == Lead::Check(false))
                .take(TASKS)
                .map(|row| row.title)
                .collect()
        });
        let left = left.read();
        if left.is_empty() {
            let nothing = tr!("widget-reminders-none");
            let heading = title(WidgetKind::Reminders);
            return told(Symbol::ListBullet, heading, nothing, ink);
        }
        let [x, y, radius, width, opacity] = ACCESSORY_TASK_MARK;
        let below = |row: usize| row as f32 * ACCESSORY_TASK_PITCH;
        let marks: String = (0..left.len())
            .map(|row| {
                let y = y + below(row);
                format!(
                    r#"<circle cx="{x}" cy="{y}" r="{radius}" fill="none" stroke="black" stroke-width="{width}" opacity="{opacity}"/>"#
                )
            })
            .collect();
        rect()
            .expanded()
            .child(shapes(&marks, WidgetSize::Rectangle, ink))
            .children(left.iter().enumerate().map(|(row, task)| {
                started(task.clone(), lowered(ACCESSORY_TASK, below(row)), 1, ink).into_element()
            }))
    }
}

#[derive(PartialEq)]
struct Song {
    ink: Rgba,
}

impl Component for Song {
    fn render(&self) -> impl IntoElement {
        let ink = self.ink;
        let live = use_live::<Playing>();
        use_hook(|| live.start(mpris::watch));
        let feed = live.feed.read();
        let Feed::Ready(playing) = &*feed else {
            let heading = title(WidgetKind::NowPlaying);
            return told(Symbol::MusicNote, heading, tr!("not-playing"), ink);
        };
        let [first, second] = ACCESSORY_SONG;
        rect()
            .expanded()
            .child(symbol(Symbol::MusicNote, ACCESSORY_SONG_SYMBOL, ink))
            .child(started(playing.title.clone(), first, 1, ink))
            .child(started(playing.subtitle.clone(), second, 1, ink))
            .maybe_child((!playing.length.is_zero()).then(|| Progress {
                playing: playing.clone(),
                ink,
            }))
    }
}

#[derive(PartialEq)]
struct Progress {
    playing: Playing,
    ink: Rgba,
}

impl Component for Progress {
    fn render(&self) -> impl IntoElement {
        use_second().read();
        let elapsed = self.playing.elapsed(Instant::now());
        let share = elapsed.div_duration_f32(self.playing.length);
        shapes(
            &bar(ACCESSORY_SONG_BAR, share),
            WidgetSize::Rectangle,
            self.ink,
        )
    }
}

#[derive(PartialEq)]
struct Index {
    source: Source,
    ink: Rgba,
}

impl Component for Index {
    fn render_key(&self) -> DiffKey {
        (&self.source).into()
    }

    fn render(&self) -> impl IntoElement {
        let (source, ink) = (self.source, self.ink);
        let (quoted, _) = use_refreshed(|| None, move || Some(quote(symbol_named(source))));
        let quoted = quoted.read();
        let quoted = quoted.as_ref();
        let change = quoted.map_or(UNKNOWN.to_owned(), |quoted| numbers(quoted).1);
        let [left, top, width, height, stroke] = ACCESSORY_QUOTE_LINE;
        let drawn = quoted.filter(|quoted| quoted.closes.len() > 1).map(|quoted| {
            let path = path(&quoted.closes, [left, top, width, height]);
            let line = format!(
                r#"<path d="{path}" fill="none" stroke="black" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round"/>"#
            );
            shapes(&line, WidgetSize::Rectangle, ink)
        });
        let named = symbol_named(source).name.to_owned();
        rect()
            .expanded()
            .child(paired([named, change], ACCESSORY_QUOTE, ink))
            .maybe_child(drawn)
    }
}

#[derive(PartialEq)]
struct Sky {
    kind: WidgetKind,
    size: WidgetSize,
    city: City,
    ink: Rgba,
}

impl Sky {
    fn unknown(&self, heading: impl Into<Cow<'static, str>>) -> Rect {
        let unavailable = tr!("weather-unavailable");
        told(Symbol::SunMaxFill, heading, unavailable, self.ink)
    }

    fn sun(&self, weather: &Weather) -> Rect {
        let [next, _] = next_sun(weather);
        let (Sun::Rises(at) | Sun::Sets(at)) = next;
        let (hour, minute) = hour_and_minute(at);
        let time = time(hour, minute, MenuBar::load().clock_24_hour);
        rect()
            .expanded()
            .a11y_role(AccessibilityRole::Label)
            .a11y_alt(next.name())
            .child(shapes(&disc(), self.size, self.ink))
            .child(symbol(Symbol::SunMaxFill, ACCESSORY_SUN_SYMBOL, self.ink))
            .child(centered(time, ACCESSORY_SUN, self.ink))
    }

    fn rain(&self, weather: &Weather) -> Rect {
        let Some(rain) = &weather.rain else {
            return self.unknown(tr!("weather-next-hour"));
        };
        let wet = rain.iter().position(|&millimeters| millimeters > 0.0);
        let heading = match wet {
            None => tr!("accessory-rain-none").to_owned(),
            Some(0) => tr!("accessory-rain-now").to_owned(),
            Some(quarter) => {
                let minutes = quarter * 60 / QUARTERS;
                tr!("accessory-rain-in", minutes = minutes)
            }
        };
        let most = rain.iter().copied().fold(1.0, f32::max);
        let [left, top, width, height, radius] = ACCESSORY_RAIN_BAR;
        let [_, track] = ACCESSORY_BAR;
        let bars: String = rain
            .iter()
            .enumerate()
            .map(|(quarter, millimeters)| {
                let x = left + quarter as f32 * ACCESSORY_RAIN_PITCH;
                let filled = millimeters / most * height;
                let y = top + height - filled;
                format!(
                    r#"<rect x="{x}" y="{top}" width="{width}" height="{height}" rx="{radius}" opacity="{track}"/><rect x="{x}" y="{y}" width="{width}" height="{filled}" rx="{radius}"/>"#
                )
            })
            .collect();
        rect()
            .expanded()
            .child(started(heading, ACCESSORY_RAIN, 1, self.ink))
            .child(shapes(&bars, self.size, self.ink))
    }

    fn forecast(&self, weather: &Weather) -> Rect {
        let [left, top, side] = ACCESSORY_FORECAST_SYMBOL;
        let now = &weather.hours[0];
        let lines = [
            city_name(self.city),
            format!("{} {}", degrees(now.celsius), sky_name(now)),
            highest_and_lowest(&weather.days[0]),
        ];
        rect()
            .expanded()
            .child(at(left, top).child(one_ink_icon(now, grown(side), self.ink)))
            .children(
                lines
                    .into_iter()
                    .zip(ACCESSORY_FORECAST)
                    .map(|(words, place)| started(words, place, 1, self.ink).into_element()),
            )
    }

    fn temperature(&self, weather: &Weather) -> Rect {
        let (now, today) = (weather.hours[0].celsius, weather.days[0]);
        let share = (now - today.low) / (today.high - today.low).max(f32::EPSILON);
        let [low, high] = [today.low, today.high].map(degrees);
        let range = format!("{low}  {high}").replace('°', "");
        scaled(Some(share), degrees(now), range, self.ink)
    }

    fn uv(&self, weather: &Weather) -> Rect {
        let index = weather.hours[0].uv_index;
        let [.., most] = UV_LEVELS;
        scaled(
            index.map(|index| index / most),
            index.map_or(UNKNOWN.to_owned(), |index| format!("{index:.0}")),
            tr!("accessory-uv"),
            self.ink,
        )
    }
}

impl Component for Sky {
    fn render_key(&self) -> DiffKey {
        (&self.city).into()
    }

    fn render(&self) -> impl IntoElement {
        use_clock().read();
        let weather = use_weather(self.city);
        let weather = weather.read();
        let circle = self.size == WidgetSize::Circle;
        match &*weather {
            Some(weather) => match self.kind {
                WidgetKind::SunriseAndSunset => self.sun(weather),
                WidgetKind::NextHourRain => self.rain(weather),
                WidgetKind::UvIndex => self.uv(weather),
                _ if circle => self.temperature(weather),
                _ => self.forecast(weather),
            },
            None if circle => scaled(None, UNKNOWN.to_owned(), "", self.ink),
            None => self.unknown(city_name(self.city)),
        }
    }
}

#[derive(PartialEq)]
pub(crate) struct Beside {
    pub(crate) shown: BesideDate,
    pub(crate) font: Font,
    pub(crate) ink: Rgba,
    pub(crate) hides_personal: bool,
}

impl Component for Beside {
    fn render(&self) -> impl IntoElement {
        let (font, ink, hides_personal) = (self.font, self.ink, self.hides_personal);
        match self.shown {
            BesideDate::Nothing => rect().into_element(),
            BesideDate::Forecast => match City::of_this_computer() {
                Some(city) => BesideSky { city, font, ink }.into_element(),
                None => rect().into_element(),
            },
            BesideDate::Batteries => BesideBattery { font, ink }.into_element(),
            BesideDate::UpNext => BesideEvent {
                font,
                ink,
                hides_personal,
            }
            .into_element(),
        }
    }
}

fn beside(shown: impl FnOnce(f32) -> Element, words: String, font: Font, ink: Rgba) -> Rect {
    let [side, gap, longest] = ACCESSORY_BESIDE.map(|share| share * font.size as f32);
    rect()
        .direction(Direction::Horizontal)
        .cross_align(Alignment::Center)
        .spacing(gap)
        .child(shown(side))
        .child(
            text(words, font, ink)
                .max_width(Size::px(longest))
                .text_overflow(TextOverflow::Ellipsis),
        )
}

#[derive(PartialEq)]
struct BesideSky {
    city: City,
    font: Font,
    ink: Rgba,
}

impl Component for BesideSky {
    fn render_key(&self) -> DiffKey {
        (&self.city).into()
    }

    fn render(&self) -> impl IntoElement {
        use_clock().read();
        let weather = use_weather(self.city);
        let weather = weather.read();
        let Some(weather) = &*weather else {
            return rect();
        };
        let now = &weather.hours[0];
        let icon = |side| one_ink_icon(now, side, self.ink).into_element();
        beside(icon, degrees(now.celsius), self.font, self.ink)
    }
}

#[derive(PartialEq)]
struct BesideBattery {
    font: Font,
    ink: Rgba,
}

impl Component for BesideBattery {
    fn render(&self) -> impl IntoElement {
        let devices = use_devices();
        let feed = devices.feed.read();
        let device = match &*feed {
            Feed::Ready(devices) => devices.first(),
            _ => None,
        };
        let Some(device) = device else {
            return rect();
        };
        let icon = |side| match device.kind {
            DeviceKind::Computer => Image::system(Symbol::Battery)
                .size(side)
                .color(self.ink)
                .into(),
            other => drawn(other, side, self.ink).into(),
        };
        beside(icon, percent(device), self.font, self.ink)
    }
}

fn announced(event: &Event, today: i64) -> String {
    if event.whole_day {
        return event.title.clone();
    }
    let (hour, minute) = hour_and_minute(event.start);
    let time = time(hour, minute, MenuBar::load().clock_24_hour);
    match event.day(today) == today {
        true => format!("{time} {}", event.title),
        false => format!("{} {time} {}", weekday(event.start), event.title),
    }
}

#[derive(PartialEq)]
struct BesideEvent {
    font: Font,
    ink: Rgba,
    hides_personal: bool,
}

impl Component for BesideEvent {
    fn render(&self) -> impl IntoElement {
        let (events, _) = use_refreshed(Vec::new, || upcoming(WEEK_AHEAD).unwrap_or_default());
        use_clock().read();
        let today = local_now().div_euclid(DAY);
        let events = events.read();
        let Some(event) = next_event(&events, today) else {
            return rect();
        };
        let day = event.day(today);
        let words = match self.hides_personal {
            true => {
                let that_day = events.iter().filter(|event| event.day(today) == day);
                tr!("accessory-events", count = that_day.count())
            }
            false => announced(event, today),
        };
        let icon = |side| {
            Image::system(Symbol::Calendar)
                .size(side)
                .color(self.ink)
                .into()
        };
        beside(icon, words, self.font, self.ink)
    }
}
