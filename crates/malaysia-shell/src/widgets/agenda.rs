use bk::style::text;
use bk::symbol::{Image, Symbol};
use bk::theme::color;
use ctdesign::{CAPTION, CAPTION_2, LARGE_TITLE, Rgba};
use freya_core::prelude::*;
use malaysia_config::{MenuBar, WidgetKind, WidgetSize};
use malaysia_design::{
    WIDGET_DAY_BAR, WIDGET_DAY_DIGITS, WIDGET_EVENT_FILL, WIDGET_GAP, WIDGET_HOURS, WIDGET_LINE,
    WIDGET_LIST_GAP, WIDGET_OUTLINE, WIDGET_PADDING,
};
use torin::prelude::{Alignment, Content, Direction, Position, Size};

use super::events::{DAY, Event, civil, local_now, upcoming, weekday_of};
use super::forecast::time_name;
use super::listing::{Action, acting};
use super::net::use_refreshed;
use super::{Tones, points};
use crate::localize::tr;
use crate::menubar::clock::use_clock;
use crate::menubar::control_center::{BLUE, GREEN, ORANGE, PINK, tint};

const MONTH_AHEAD: i64 = 31;
const WEEK_AHEAD: i64 = 7;
const HOUR: i64 = 3600;
const HOURS_TODAY: i64 = 4;
const HOURS_TOMORROW: i64 = 7;
const MORNING: i64 = 9;
const CALENDARS: [usize; 4] = [BLUE, GREEN, ORANGE, PINK];
const HEADING: f32 = CAPTION.line_height as f32;
const PILL: f32 = HEADING + WIDGET_OUTLINE;
const TIMED: f32 = PILL + CAPTION_2.line_height as f32;
const DIGITS: f32 = 38.0;

fn day_name(day: i64, today: i64) -> String {
    let weekday = weekday_of(day) + 1;
    let name = tr!("widget-weekday", weekday = weekday);
    let name = match day - today {
        0 => name,
        1 => tr!("widget-tomorrow").to_owned(),
        _ => {
            let (_, month, number) = civil(day);
            format!("{name} {}", tr!("clock-date", month = month, day = number))
        }
    };
    name.to_uppercase()
}

fn heading(day: i64, today: i64, ink: Rgba) -> Label {
    text(day_name(day, today), CAPTION, ink)
        .font_weight(600)
        .text_overflow(TextOverflow::Ellipsis)
}

pub(super) fn day_header(today: i64, tones: Tones) -> Rect {
    let digits = LARGE_TITLE.scaled(WIDGET_DAY_DIGITS);
    rect().child(heading(today, today, tones.accent)).child(
        text(civil(today).2.to_string(), digits, tones.label)
            .line_height(DIGITS / digits.size as f32),
    )
}

fn pill(event: &Event, tones: Tones) -> Rect {
    let ink = tones.tinted(tint(CALENDARS[event.calendar % CALENDARS.len()]));
    let title = text(event.title.clone(), CAPTION, ink)
        .font_weight(600)
        .width(Size::fill())
        .text_overflow(TextOverflow::Ellipsis);
    let shown = rect()
        .width(Size::fill())
        .overflow(Overflow::Clip)
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .background(color(Rgba {
            a: ink.a * WIDGET_EVENT_FILL,
            ..ink
        }));
    if event.whole_day {
        return shown
            .height(Size::px(PILL))
            .corner_radius(PILL / 2.0)
            .padding(1.0)
            .cross_align(Alignment::Center)
            .spacing(WIDGET_DAY_BAR)
            .child(
                rect()
                    .width(Size::px(HEADING))
                    .height(Size::px(HEADING))
                    .corner_radius(HEADING / 2.0)
                    .background(color(ink))
                    .center()
                    .child(
                        Image::system(Symbol::StarFill)
                            .size(HEADING - WIDGET_DAY_BAR)
                            .color(tones.on_ink()),
                    ),
            )
            .child(title.width(Size::flex(1.0)));
    }
    let full_day = MenuBar::load().clock_24_hour;
    let hours = match event.end > event.start {
        true => format!(
            "{} – {}",
            time_name(event.start, full_day),
            time_name(event.end, full_day)
        ),
        false => time_name(event.start, full_day),
    };
    shown
        .height(Size::px(TIMED))
        .corner_radius(WIDGET_DAY_BAR)
        .spacing(WIDGET_DAY_BAR)
        .child(
            rect()
                .width(Size::px(WIDGET_DAY_BAR - 1.0))
                .height(Size::fill())
                .background(color(ink)),
        )
        .child(
            rect()
                .width(Size::flex(1.0))
                .child(title)
                .child(text(hours, CAPTION_2, ink).text_overflow(TextOverflow::Ellipsis)),
        )
}

fn height(event: &Event) -> f32 {
    if event.whole_day { PILL } else { TIMED }
}

fn columns(events: &[Event], today: i64, rooms: &[f32], tones: Tones) -> Vec<Vec<Element>> {
    let mut columns: Vec<Vec<Element>> = rooms.iter().map(|_| Vec::new()).collect();
    let (mut column, mut used, mut named) = (0, 0.0, today);
    for event in events {
        let day = event.day(today);
        let mut above = match (day == named, used > 0.0) {
            (true, _) => WIDGET_DAY_BAR,
            (_, true) => WIDGET_LIST_GAP + HEADING + WIDGET_DAY_BAR,
            _ => HEADING + WIDGET_DAY_BAR,
        };
        while used + above + height(event) > rooms.get(column).copied().unwrap_or(f32::MAX) {
            column += 1;
            (used, above) = (0.0, HEADING + WIDGET_DAY_BAR);
        }
        let Some(shown) = columns.get_mut(column) else {
            break;
        };
        if above > WIDGET_DAY_BAR {
            let gap = above - HEADING - WIDGET_DAY_BAR;
            shown.push(
                rect()
                    .padding((gap, 0.0, 0.0, 0.0))
                    .child(heading(day, today, tones.secondary))
                    .into_element(),
            );
        }
        shown.push(
            rect()
                .width(Size::fill())
                .padding((WIDGET_DAY_BAR, 0.0, 0.0, 0.0))
                .child(pill(event, tones))
                .into_element(),
        );
        used += above + height(event);
        named = day;
    }
    columns
}

fn lanes(spans: &[(i64, i64)]) -> (Vec<usize>, usize) {
    let mut busy_until: Vec<i64> = Vec::new();
    let lanes = spans
        .iter()
        .map(|&(start, end)| {
            let free = busy_until.iter().position(|&until| until <= start);
            let lane = free.unwrap_or(busy_until.len());
            busy_until.resize(busy_until.len().max(lane + 1), 0);
            busy_until[lane] = end;
            lane
        })
        .collect();
    (lanes, busy_until.len())
}

fn at(top: f32, left: f32) -> Position {
    Position::new_absolute().top(top).left(left)
}

fn hours_of_day(
    events: &[&Event],
    (from, hours): (i64, i64),
    now: Option<i64>,
    (width, height): (f32, f32),
    tones: Tones,
) -> Rect {
    let label = CAPTION_2.line_height as f32;
    let pitch = (height - label) / hours as f32;
    let y = |moment: i64| {
        let seconds = (moment - from).clamp(0, hours * HOUR);
        label / 2.0 + seconds as f32 / HOUR as f32 * pitch
    };
    let full_day = MenuBar::load().clock_24_hour;
    let grid = (0..=hours).map(|hour| {
        let moment = from + hour * HOUR;
        let number = moment.rem_euclid(DAY) / HOUR;
        let number = match full_day {
            true => number,
            false => (number + 11) % 12 + 1,
        };
        let hidden = now.is_some_and(|now| (y(now) - y(moment)).abs() < label / 2.0);
        rect()
            .position(at(y(moment) - label / 2.0, 0.0))
            .width(Size::px(width))
            .height(Size::px(label))
            .direction(Direction::Horizontal)
            .cross_align(Alignment::Center)
            .content(Content::flex())
            .spacing(WIDGET_DAY_BAR)
            .child(
                text(
                    if hidden {
                        String::new()
                    } else {
                        number.to_string()
                    },
                    CAPTION_2,
                    tones.secondary,
                )
                .font_weight(600)
                .width(Size::px(WIDGET_HOURS - WIDGET_DAY_BAR))
                .text_align(TextAlign::Right),
            )
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .height(Size::px(1.0))
                    .background(color(tones.line())),
            )
            .into_element()
    });
    let (shown, spans): (Vec<&Event>, Vec<(i64, i64)>) = events
        .iter()
        .map(|&event| (event, (event.start, event.end.max(event.start + HOUR / 2))))
        .filter(|(_, (start, end))| *end > from && *start < from + hours * HOUR)
        .unzip();
    let (lanes, count) = lanes(&spans);
    let lane_width = (width - WIDGET_HOURS) / count.max(1) as f32;
    let blocks = shown
        .into_iter()
        .zip(&spans)
        .zip(lanes)
        .map(|((event, span), lane)| {
            rect()
                .position(at(y(span.0) + 1.0, WIDGET_HOURS + lane as f32 * lane_width))
                .width(Size::px(lane_width - 1.0))
                .height(Size::px(y(span.1) - y(span.0) - 1.0))
                .overflow(Overflow::Clip)
                .corner_radius(WIDGET_DAY_BAR)
                .child(pill(event, tones).height(Size::fill()))
                .into_element()
        });
    let marker = now.map(|now| {
        rect()
            .layer(1)
            .position(at(y(now) - WIDGET_DAY_BAR, 0.0))
            .width(Size::px(width))
            .height(Size::px(2.0 * WIDGET_DAY_BAR))
            .direction(Direction::Horizontal)
            .cross_align(Alignment::Center)
            .content(Content::flex())
            .child(
                rect()
                    .width(Size::px(2.0 * WIDGET_DAY_BAR))
                    .height(Size::px(2.0 * WIDGET_DAY_BAR))
                    .corner_radius(WIDGET_DAY_BAR)
                    .background(color(tones.accent)),
            )
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .height(Size::px(WIDGET_LINE))
                    .background(color(tones.accent)),
            )
    });
    rect()
        .width(Size::px(width))
        .height(Size::px(height))
        .children(grid)
        .children(blocks)
        .maybe_child(marker)
}

fn timetable(events: &[Event], now: i64, (width, height): (f32, f32), tones: Tones) -> Rect {
    let today = now.div_euclid(DAY);
    let width = (width - WIDGET_LIST_GAP) / 2.0;
    let day = |day: i64| {
        let (whole, timed): (Vec<&Event>, Vec<&Event>) = events
            .iter()
            .filter(|event| event.day(today) == day)
            .partition(|event| event.whole_day);
        let whole = &whole[..whole.len().min(3)];
        let (header, header_height, inset) = match day == today {
            true => (day_header(today, tones), HEADING + DIGITS, 0.0),
            false => (
                rect().child(heading(day, today, tones.secondary)),
                HEADING,
                WIDGET_HOURS,
            ),
        };
        let first = timed.iter().map(|event| event.start.rem_euclid(DAY) / HOUR);
        let hours = match day == today {
            true => (now.div_euclid(HOUR) * HOUR, HOURS_TODAY),
            false => (
                day * DAY + first.min().unwrap_or(MORNING).min(MORNING) * HOUR,
                HOURS_TOMORROW,
            ),
        };
        let above = header_height + whole.len() as f32 * (PILL + WIDGET_DAY_BAR) + WIDGET_LIST_GAP;
        rect()
            .width(Size::px(width))
            .height(Size::fill())
            .child(header.padding((0.0, 0.0, 0.0, inset)))
            .children(whole.iter().map(|event| {
                rect()
                    .width(Size::fill())
                    .padding((WIDGET_DAY_BAR, 0.0, 0.0, WIDGET_HOURS))
                    .child(pill(event, tones))
                    .into_element()
            }))
            .child(rect().height(Size::px(WIDGET_LIST_GAP)))
            .child(hours_of_day(
                &timed,
                hours,
                (day == today).then_some(now),
                (width, height - above),
                tones,
            ))
    };
    rect()
        .expanded()
        .direction(Direction::Horizontal)
        .spacing(WIDGET_LIST_GAP)
        .child(day(today))
        .child(day(today + 1))
}

#[derive(PartialEq)]
pub struct Agenda {
    pub kind: WidgetKind,
    pub size: WidgetSize,
    pub tones: Tones,
}

impl Component for Agenda {
    fn render_key(&self) -> DiffKey {
        (&(self.kind as u8, self.size as u8)).into()
    }

    fn render(&self) -> impl IntoElement {
        let (kind, size, tones) = (self.kind, self.size, self.tones);
        let ahead = match kind {
            WidgetKind::Events => MONTH_AHEAD,
            _ => WEEK_AHEAD,
        };
        let (found, changes) = use_refreshed(|| None, move || Some(upcoming(ahead)));
        use_clock().read();
        let now = local_now();
        let today = now.div_euclid(DAY);
        let found = found.read();
        let events = match &*found {
            Some(Some(events)) => &events[..],
            _ => &[],
        };
        let points = points(size);
        let [width, height] = [points.width, points.height].map(|side| side - 2.0 * WIDGET_PADDING);
        let shown = if kind == WidgetKind::UpNext && size == WidgetSize::Large {
            timetable(events, now, (width, height), tones)
        } else {
            let later = events.partition_point(|event| event.day(today) == today);
            let (of_today, later) = events.split_at(later);
            let under_header = height - HEADING - DIGITS;
            let small = size == WidgetSize::Small;
            let first = match small && of_today.is_empty() {
                true => later,
                false => of_today,
            };
            let first = columns(first, today, &[under_header], tones).remove(0);
            let nothing = found.as_ref().filter(|_| first.is_empty()).map(|found| {
                let words = match found {
                    None => tr!("widget-events-no-calendars"),
                    Some(_) if small || later.is_empty() => tr!("widget-events-empty"),
                    Some(_) => tr!("widget-events-none-today"),
                };
                text(words, CAPTION, tones.secondary)
                    .width(Size::fill())
                    .max_lines(4)
                    .text_overflow(TextOverflow::Ellipsis)
            });
            let others = match size {
                WidgetSize::Small => 0,
                WidgetSize::ExtraLarge => 3,
                _ => 1,
            };
            let others = columns(later, today, &vec![height; others], tones);
            rect()
                .expanded()
                .direction(Direction::Horizontal)
                .content(Content::flex())
                .spacing(WIDGET_GAP)
                .child(
                    rect()
                        .width(Size::flex(1.0))
                        .child(day_header(today, tones))
                        .children(first)
                        .maybe_child(nothing),
                )
                .children(others.into_iter().map(|column| {
                    rect()
                        .width(Size::flex(1.0))
                        .children(column)
                        .into_element()
                }))
        };
        acting(
            shown,
            Size::fill(),
            tr!("calendar"),
            Some(Action::Folder(kind)),
            changes,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_at_the_same_time_stand_side_by_side_and_the_next_one_takes_a_free_lane() {
        let (taken, count) = lanes(&[(0, 4), (1, 2), (2, 3), (4, 5)]);
        assert_eq!(taken, [0, 1, 1, 0]);
        assert_eq!(count, 2);
    }
}
