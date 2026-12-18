use bk::date::CivilDate;
use bk::prelude::Palette;
use bk::style::{continuous_corner, text};
use bk::theme::color;
use ctdesign::{CAPTION, CAPTION_2, Rgba};
use freya_core::prelude::*;
use malaysia_design::{WIDGET_PADDING, WIDGET_RADIUS};
use torin::prelude::{Alignment, Content, Direction, Size};

use crate::localize::tr;

const WEEK: usize = 7;

#[derive(PartialEq)]
pub struct Calendar {
    pub size: (f32, f32),
    pub background: Rgba,
    pub on_measured: Callback<Event<SizedEventData>, ()>,
}

impl Component for Calendar {
    fn render(&self) -> impl IntoElement {
        let palette = Palette::current();
        let today = CivilDate::today();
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
                cell(text(initial, CAPTION_2, palette.secondary_label).into())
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
                            true => palette.on_accent,
                            false => palette.label,
                        };
                        let mark = rect()
                            .width(Size::px(CAPTION_2.line_height as f32 + 3.0))
                            .height(Size::px(CAPTION_2.line_height as f32 + 3.0))
                            .corner_radius(CAPTION_2.line_height as f32)
                            .background(color(match is_today {
                                true => palette.destructive,
                                false => Rgba::TRANSPARENT,
                            }))
                            .center()
                            .child(text(number, CAPTION_2, ink));
                        cell(mark.into())
                    }))
                    .into_element()
            });
        let on_measured = self.on_measured.clone();
        rect()
            .a11y_role(AccessibilityRole::Group)
            .a11y_alt(tr!("calendar"))
            .width(Size::px(self.size.0))
            .height(Size::px(self.size.1))
            .padding(WIDGET_PADDING)
            .content(Content::flex())
            .corner_radius(continuous_corner(WIDGET_RADIUS))
            .background(color(self.background))
            .on_sized(move |event| on_measured.call(event))
            .child(
                text(
                    tr!("calendar-month", month = today.month),
                    CAPTION,
                    palette.destructive,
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
            )
    }
}
