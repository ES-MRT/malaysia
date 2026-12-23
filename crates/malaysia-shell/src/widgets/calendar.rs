use bk::date::CivilDate;
use bk::style::text;
use bk::theme::color;
use ctdesign::{CAPTION, CAPTION_2, HEADLINE, LARGE_TITLE, Rgba};
use freya_core::prelude::*;
use malaysia_config::WidgetSize;
use malaysia_design::{WIDGET_DATE_DIGITS, WIDGET_PADDING, WIDGET_SMALL};
use torin::prelude::{Alignment, Content, Direction, Size};

use super::Tones;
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
        let cell = |content: Element| {
            rect()
                .width(Size::flex(1.0))
                .height(Size::flex(1.0))
                .center()
                .child(content)
                .into_element()
        };
        let header = rect()
            .width(Size::fill())
            .height(Size::flex(1.0))
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .children((0..WEEK).map(|column| {
                let initial = tr!("calendar-weekday", weekday = weekday_of(column));
                cell(text(initial, CAPTION_2, tones.secondary).into())
            }));
        let weeks = grid
            .chunks(WEEK)
            .filter(|week| week.iter().any(|day| day.month == today.month))
            .map(|week| {
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .direction(Direction::Horizontal)
                    .content(Content::flex())
                    .children(week.iter().map(|day| {
                        let number = match day.month == today.month {
                            true => day.day.to_string(),
                            false => String::new(),
                        };
                        let is_today = *day == today;
                        let ink = match is_today {
                            true => tones.on_accent,
                            false => tones.label,
                        };
                        let mark = rect()
                            .width(Size::px(CAPTION_2.line_height as f32 + 3.0))
                            .height(Size::px(CAPTION_2.line_height as f32 + 3.0))
                            .corner_radius(CAPTION_2.line_height as f32)
                            .background(color(match is_today {
                                true => tones.accent,
                                false => Rgba::TRANSPARENT,
                            }))
                            .center()
                            .child(text(number, CAPTION_2, ink));
                        cell(mark.into())
                    }))
                    .into_element()
            });
        let month = rect()
            .width(Size::px(WIDGET_SMALL - 2.0 * WIDGET_PADDING))
            .height(Size::fill())
            .content(Content::flex())
            .child(
                text(
                    tr!("calendar-month", month = today.month),
                    CAPTION,
                    tones.accent,
                )
                .font_weight(700),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .content(Content::flex())
                    .cross_align(Alignment::Center)
                    .child(header)
                    .children(weeks),
            );
        let day = (self.size == WidgetSize::Medium).then(|| {
            rect()
                .width(Size::flex(1.0))
                .height(Size::fill())
                .child(text(weekday(today), CAPTION, tones.accent).font_weight(700))
                .child(text(today.day.to_string(), LARGE_TITLE, tones.label))
        });
        rect()
            .expanded()
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .maybe_child(day)
            .child(month)
    }
}

fn weekday(day: CivilDate) -> String {
    let weekday: u32 = day.weekday_from_monday() + 1;
    tr!("clock-weekday", weekday = weekday)
}

#[derive(PartialEq)]
pub struct Date {
    pub tones: Tones,
}

impl Component for Date {
    fn render(&self) -> impl IntoElement {
        let today = use_today();
        rect()
            .expanded()
            .center()
            .child(
                text(weekday(today).to_uppercase(), HEADLINE, self.tones.accent).font_weight(700),
            )
            .child(text(
                today.day.to_string(),
                LARGE_TITLE.scaled(WIDGET_DATE_DIGITS),
                self.tones.label,
            ))
    }
}
