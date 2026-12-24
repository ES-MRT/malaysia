use bk::date::CivilDate;
use bk::style::text;
use bk::theme::color;
use ctdesign::{CAPTION_2, LARGE_TITLE, Rgba};
use freya_core::prelude::*;
use malaysia_config::WidgetSize;
use malaysia_design::{
    WIDGET_DATE_DIGITS, WIDGET_DAY_BAR, WIDGET_INSET, WIDGET_LIST_GAP, WIDGET_MONTH_ROW,
    WIDGET_SMALL,
};
use torin::prelude::{Content, Direction, Size};

use super::Tones;
use super::agenda::day_header;
use super::events::{DAY, local_now};
use crate::localize::tr;
use crate::menubar::clock::use_clock;

const WEEK: usize = 7;

fn use_today() -> CivilDate {
    let clock = use_clock();
    let today = use_memo(move || {
        clock.read();
        CivilDate::today()
    });
    *today.read()
}

#[derive(PartialEq)]
pub struct Calendar {
    pub size: WidgetSize,
    pub tones: Tones,
}

impl Component for Calendar {
    fn render(&self) -> impl IntoElement {
        let tones = self.tones;
        let today = use_today();
        let monday_first = tr!("week-start") == "monday";
        let grid = today.month_grid(monday_first);
        let weekday_of = |column: usize| match monday_first {
            true => column as u32 + 1,
            false => (column as u32 + 6) % 7 + 1,
        };
        let quiet = |column: usize, ink| match weekday_of(column) {
            6 | 7 => tones.secondary,
            _ => ink,
        };
        let rows = grid.chunks(WEEK);
        let rows = rows.filter(|week| week.iter().any(|day| day.month == today.month));
        let heading = CAPTION_2.line_height as f32 + 2.0 * WIDGET_DAY_BAR;
        let room = WIDGET_SMALL - 2.0 * WIDGET_INSET - heading;
        let height = (room / (rows.clone().count() + 1) as f32).min(WIDGET_MONTH_ROW);
        let cell = |content: Element| {
            rect()
                .width(Size::flex(1.0))
                .height(Size::px(height))
                .center()
                .child(content)
                .into_element()
        };
        let header = rect()
            .width(Size::fill())
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .children((0..WEEK).map(|column| {
                let initial = tr!("calendar-weekday", weekday = weekday_of(column));
                let ink = quiet(column, tones.label);
                cell(text(initial, CAPTION_2, ink).font_weight(600).into())
            }));
        let weeks = rows.map(|week| {
            rect()
                .width(Size::fill())
                .direction(Direction::Horizontal)
                .content(Content::flex())
                .children(week.iter().enumerate().map(|(column, day)| {
                    let number = match day.month == today.month {
                        true => day.day.to_string(),
                        false => String::new(),
                    };
                    let is_today = *day == today;
                    let ink = match is_today {
                        true => tones.on_accent,
                        false => quiet(column, tones.label),
                    };
                    let mark = rect()
                        .width(Size::px(height - 1.0))
                        .height(Size::px(height - 1.0))
                        .corner_radius(height / 2.0)
                        .background(color(match is_today {
                            true => tones.accent,
                            false => Rgba::TRANSPARENT,
                        }))
                        .center()
                        .child(text(number, CAPTION_2, ink).font_weight(600));
                    cell(mark.into())
                }))
                .into_element()
        });
        let month = rect()
            .width(Size::px(WIDGET_SMALL - 2.0 * WIDGET_INSET))
            .child(
                rect().padding(WIDGET_DAY_BAR).child(
                    text(
                        tr!("calendar-month", month = today.month),
                        CAPTION_2,
                        tones.accent,
                    )
                    .font_weight(600),
                ),
            )
            .child(header)
            .children(weeks);
        let day = (self.size == WidgetSize::Medium).then(|| {
            rect()
                .width(Size::flex(1.0))
                .padding(WIDGET_DAY_BAR)
                .child(day_header(local_now().div_euclid(DAY), tones))
        });
        rect()
            .expanded()
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .maybe_child(day)
            .child(month)
    }
}

#[derive(PartialEq)]
pub struct Date {
    pub tones: Tones,
}

impl Component for Date {
    fn render(&self) -> impl IntoElement {
        let today = use_today();
        let weekday: u32 = today.weekday_from_monday() + 1;
        let weekday = tr!("clock-weekday", weekday = weekday);
        let month = tr!("widget-short-month", month = today.month);
        let digits = LARGE_TITLE.scaled(WIDGET_DATE_DIGITS);
        rect()
            .expanded()
            .center()
            .child(
                rect()
                    .direction(Direction::Horizontal)
                    .spacing(WIDGET_LIST_GAP)
                    .child(text(weekday, LARGE_TITLE, self.tones.accent).font_weight(600))
                    .child(text(month, LARGE_TITLE, self.tones.secondary).font_weight(600)),
            )
            .child(
                text(today.day.to_string(), digits, self.tones.label)
                    .font_weight(600)
                    .line_height(1.0),
            )
    }
}
