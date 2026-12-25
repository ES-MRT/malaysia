use bk::style::{continuous_corner, text};
use bk::symbol::{Image, Symbol};
use bk::theme::{color, resolved};
use ctdesign::{BODY, CAPTION, CAPTION_2, HAIRLINE, HEADLINE, Rgba, TITLE, TITLE_2, TITLE_3};
use freya_core::prelude::*;
use malaysia_config::WidgetSize;
use malaysia_design::{
    WIDGET_APP, WIDGET_AVATAR, WIDGET_AVATAR_SHADE, WIDGET_AVATAR_SHADOW, WIDGET_AVATAR_TOP,
    WIDGET_BADGE, WIDGET_DAY_BAR, WIDGET_GAP, WIDGET_INSET, WIDGET_JOURNAL_BUTTON,
    WIDGET_JOURNAL_INK, WIDGET_LIST_GAP, WIDGET_PADDING, WIDGET_PANE, WIDGET_PANE_OPACITY,
    WIDGET_SHORTCUT_GAP, WIDGET_SHORTCUT_GLYPH, WIDGET_SHORTCUT_INSET, WIDGET_SHORTCUT_LONE,
    WIDGET_SHORTCUT_RADIUS, WIDGET_SHORTCUTS, WIDGET_SKY_INK, WIDGET_SKY_SECONDARY_OPACITY,
    WIDGET_TIPS_INK,
};
use torin::prelude::{Alignment, Content, Direction, Gaps, Position, Size};

use super::cards::{across, nothing};
use super::listing::{Action, Lead, Listing, Row, Tap, act, acting, app_icon};
use super::{Tones, beside, blended, points, shaded, strip};
use crate::localize::tr;
use crate::menubar::control_center::{BLUE, tint};

const INITIALS: f32 = 0.45;
const PROMPTS: usize = 6;
const PROMPT: f32 = 0.9;
const BAR_SHARE: f32 = 0.6;

fn initials(name: &str) -> String {
    let letters = name
        .split_whitespace()
        .filter_map(|word| word.chars().next());
    letters.take(2).collect::<String>().to_uppercase()
}

fn blank(listing: &Listing, tones: Tones, changes: State<u32>) -> Element {
    let shown = rect()
        .expanded()
        .padding(WIDGET_PADDING)
        .child(nothing(listing, tones));
    let whole = listing.whole.clone();
    acting(shown, Size::fill(), &listing.heading, whole, changes)
}

fn person(row: &Row, side: f32, tones: Tones, changes: State<u32>) -> Element {
    let shade = blended(WIDGET_AVATAR_SHADE, [tones.fill; 2], tones.faded);
    let letters = text(initials(&row.title), BODY, tones.tinted(WIDGET_SKY_INK))
        .font_size(side * INITIALS)
        .font_weight(700);
    let circle = rect()
        .width(Size::px(side))
        .height(Size::px(side))
        .corner_radius(side / 2.0)
        .center()
        .background(shaded(shade))
        .shadow(
            Shadow::new()
                .y(WIDGET_AVATAR_SHADOW[0])
                .blur(WIDGET_AVATAR_SHADOW[1])
                .color(color(Rgba {
                    a: shade[1].a * WIDGET_PANE_OPACITY,
                    ..shade[1]
                })),
        )
        .child(letters);
    let shown = rect()
        .width(Size::fill())
        .cross_align(Alignment::Center)
        .spacing(WIDGET_LIST_GAP)
        .child(circle)
        .child(
            text(row.title.clone(), CAPTION, tones.label)
                .font_weight(600)
                .width(Size::fill())
                .text_align(TextAlign::Center)
                .text_overflow(TextOverflow::Ellipsis),
        );
    acting(shown, Size::Inner, &row.title, row.action.clone(), changes)
}

pub(super) fn people(
    listing: &Listing,
    size: WidgetSize,
    tones: Tones,
    changes: State<u32>,
) -> Element {
    if listing.rows.is_empty() {
        return blank(listing, tones, changes);
    }
    let [one, several] = WIDGET_AVATAR;
    let (side, lines, columns) = match size {
        WidgetSize::Small => (one, 1, 1),
        WidgetSize::Medium => (several, 1, 3),
        _ => (several, 2, 3),
    };
    let line = |line: usize| {
        across()
            .height(Size::flex(1.0))
            .cross_align(match columns {
                1 => Alignment::Center,
                _ => Alignment::Start,
            })
            .padding(match columns {
                1 => Gaps::default(),
                _ => Gaps::new(WIDGET_AVATAR_TOP, 0.0, 0.0, 0.0),
            })
            .children((0..columns).map(|column| {
                let row = listing.rows.get(line * columns + column);
                rect()
                    .width(Size::flex(1.0))
                    .maybe_child(row.map(|row| person(row, side, tones, changes)))
                    .into_element()
            }))
            .into_element()
    };
    rect()
        .expanded()
        .content(Content::flex())
        .padding(Gaps::new_symmetric(0.0, WIDGET_INSET))
        .children((0..lines).map(line))
        .into_element()
}

pub(super) fn shortcuts(
    listing: &Listing,
    size: WidgetSize,
    tones: Tones,
    changes: State<u32>,
) -> Element {
    if listing.rows.is_empty() {
        return blank(listing, tones, changes);
    }
    let ink = tones.tinted(WIDGET_SKY_INK);
    let faint = Rgba {
        a: ink.a * WIDGET_SKY_SECONDARY_OPACITY,
        ..ink
    };
    let shades = WIDGET_SHORTCUTS.chunks(2);
    let tile = |index: usize, row: &Row, glyph: f32, further: f32| {
        let shades = shades.clone().nth(index % shades.len()).unwrap_or_default();
        let shades = match *shades {
            [top, bottom] => blended([top, bottom], [tones.fill; 2], tones.faded),
            _ => [tones.fill; 2],
        };
        let shown = rect()
            .expanded()
            .padding(Gaps::new_symmetric(
                WIDGET_INSET + further,
                WIDGET_PADDING + further,
            ))
            .main_align(Alignment::SpaceBetween)
            .background(shaded(shades))
            .child(
                Image::system(Symbol::Square2Layers3dFill)
                    .size(glyph)
                    .color(faint),
            )
            .child(
                text(row.title.clone(), HEADLINE, ink)
                    .font_weight(600)
                    .width(Size::fill())
                    .text_overflow(TextOverflow::Ellipsis),
            );
        (shown, row.action.clone())
    };
    let [small, large] = WIDGET_SHORTCUT_GLYPH;
    if let (WidgetSize::Small, [only]) = (size, &listing.rows[..]) {
        let (shown, action) = tile(0, only, large, WIDGET_SHORTCUT_LONE);
        return acting(
            shown.corner_radius(continuous_corner(malaysia_design::WIDGET_RADIUS)),
            Size::fill(),
            &only.title,
            action,
            changes,
        );
    }
    let (columns, lines) = match size {
        WidgetSize::Small => (1, 2),
        WidgetSize::Medium => (2, 2),
        _ => (2, 4),
    };
    let line = |line: usize| {
        across()
            .height(Size::flex(1.0))
            .spacing(WIDGET_SHORTCUT_GAP)
            .children((0..columns).map(|column| {
                let index = line * columns + column;
                let place = rect().width(Size::flex(1.0)).height(Size::fill());
                match listing.rows.get(index) {
                    Some(row) => {
                        let (shown, action) = tile(index, row, small, 0.0);
                        let shown = shown.corner_radius(continuous_corner(WIDGET_SHORTCUT_RADIUS));
                        place.child(acting(shown, Size::fill(), &row.title, action, changes))
                    }
                    None => place.child(
                        rect()
                            .expanded()
                            .corner_radius(continuous_corner(WIDGET_SHORTCUT_RADIUS))
                            .background(color(tones.pane())),
                    ),
                }
                .into_element()
            }))
            .into_element()
    };
    rect()
        .expanded()
        .content(Content::flex())
        .padding(WIDGET_SHORTCUT_INSET)
        .spacing(WIDGET_SHORTCUT_GAP)
        .children((0..lines).map(line))
        .into_element()
}

#[derive(PartialEq)]
pub(super) struct Journal {
    pub(super) streak: String,
    pub(super) whole: Option<Action>,
    pub(super) size: WidgetSize,
    pub(super) tones: Tones,
    pub(super) changes: State<u32>,
}

impl Component for Journal {
    fn render(&self) -> impl IntoElement {
        let (tones, changes) = (self.tones, self.changes);
        let today = bk::date::CivilDate::today();
        let mut turn = use_state(|| today.day as usize);
        let small = self.size == WidgetSize::Small;
        let weekday: u32 = today.weekday_from_monday() + 1;
        let weekday = tr!("widget-weekday", weekday = weekday);
        let day = match small {
            true => weekday,
            false => {
                let date = tr!("clock-date", month = today.month, day = today.day);
                format!("{weekday} {date}")
            }
        };
        let (font, lines) = match small {
            true => (TITLE_3, 4),
            false => (TITLE.scaled(PROMPT), 3),
        };
        let prompt: usize = *turn.read() % PROMPTS;
        let prompt = tr!("widget-journal-prompt", prompt = prompt);
        let ink = match resolved().scheme.is_dark() {
            true => WIDGET_JOURNAL_INK,
            false => WIDGET_JOURNAL_BUTTON,
        };
        let ink = blended(ink, [tones.label; 2], tones.faded);
        let [pink, violet] = blended(WIDGET_JOURNAL_BUTTON, [tones.fill; 2], tones.faded);
        let middle = pink.blend(violet, 0.5);
        let button = |symbol, shade, name: &str, tapped: Callback<(), ()>| Tap {
            shown: rect()
                .width(Size::px(WIDGET_BADGE))
                .height(Size::px(WIDGET_BADGE))
                .corner_radius(WIDGET_BADGE / 2.0)
                .background(beside(shade))
                .center()
                .child(
                    Image::system(symbol)
                        .size(WIDGET_BADGE / 2.0)
                        .color(tones.tinted(WIDGET_SKY_INK)),
                )
                .into_element(),
            room: (Size::Inner, Size::Inner),
            name: name.to_owned(),
            tapped,
        };
        let whole = self.whole.clone();
        let write = move |()| {
            if let Some(action) = &whole {
                act(action.clone(), changes);
            }
        };
        let words = rect()
            .width(Size::fill())
            .spacing(WIDGET_LIST_GAP)
            .child(
                across()
                    .child(
                        text(day, HEADLINE, tones.label)
                            .font_weight(600)
                            .width(Size::flex(1.0))
                            .text_overflow(TextOverflow::Ellipsis),
                    )
                    .child(
                        Image::system(Symbol::BookClosedFill)
                            .size(TITLE.size as f32)
                            .color(tones.label),
                    ),
            )
            .child(
                text(prompt, font, tones.label)
                    .color(beside(ink))
                    .font_weight(600)
                    .width(Size::fill())
                    .max_lines(lines)
                    .text_overflow(TextOverflow::Ellipsis),
            );
        rect()
            .expanded()
            .child(rect().expanded().padding(WIDGET_PADDING).child(acting(
                words,
                Size::Inner,
                tr!("widget-journal"),
                self.whole.clone(),
                changes,
            )))
            .child(
                across()
                    .position(Position::new_absolute().left(0.0).bottom(0.0))
                    .padding(WIDGET_INSET)
                    .child(button(
                        Symbol::Plus,
                        [pink, middle],
                        tr!("widget-journal-write"),
                        write.into(),
                    ))
                    .child(
                        text(self.streak.clone(), CAPTION, tones.secondary)
                            .width(Size::flex(1.0))
                            .text_align(TextAlign::Center),
                    )
                    .child(button(
                        Symbol::Named("arrow.trianglehead.2.clockwise.rotate.90"),
                        [middle, violet],
                        tr!("widget-journal-another"),
                        (move |()| *turn.write() += 1).into(),
                    )),
            )
    }
}

fn week(days: &[u64], (width, height): (f32, f32), tones: Tones) -> Rect {
    let most = days
        .iter()
        .copied()
        .max()
        .unwrap_or(0)
        .div_ceil(7200)
        .max(1)
        * 2;
    let labels = CAPTION_2.line_height as f32;
    let [room, floor] = [width - 2.0 * WIDGET_PADDING, height - labels];
    let step = room / days.len().max(1) as f32;
    let lines: String = [0.0, 0.5, 1.0]
        .map(|share| format!("M0 {0}H{room}", HAIRLINE + share * (floor - 2.0 * HAIRLINE)))
        .concat();
    let dashes: String = (0..days.len())
        .map(|day| format!("M{} 0V{height}", HAIRLINE + day as f32 * step))
        .collect();
    let grid = format!(
        r#"<path d="{lines}" stroke="black"/><path d="{dashes}" stroke="black" stroke-dasharray="2 2"/>"#
    );
    let bars: String = days
        .iter()
        .enumerate()
        .map(|(day, seconds)| {
            let tall = *seconds as f32 / (most * 3600) as f32 * floor;
            let wide = step * BAR_SHARE;
            let left = day as f32 * step + (step - wide) / 2.0;
            let top = floor - tall;
            format!(r#"<rect x="{left}" y="{top}" width="{wide}" height="{tall}" rx="2"/>"#)
        })
        .collect();
    let today = bk::date::CivilDate::today();
    let over = || Position::new_absolute().left(0.0).top(0.0);
    let small = |words: String| text(words, CAPTION_2, tones.secondary);
    rect()
        .width(Size::px(width))
        .height(Size::px(height))
        .child(strip(&grid, (width, height), tones.line()).position(over()))
        .child(strip(&bars, (width, height), tones.tinted(tint(BLUE))).position(over()))
        .children((0..days.len()).map(|day| {
            let ago = days.len() - 1 - day;
            let weekday = today.add_days(-(ago as i64)).weekday_from_monday() + 1;
            rect()
                .position(over().left(day as f32 * step).top(floor))
                .width(Size::px(step))
                .cross_align(Alignment::Center)
                .child(small(tr!("calendar-weekday", weekday = weekday).to_owned()))
                .into_element()
        }))
        .children([0.0, 0.5, 1.0].map(|share| {
            let hours = most as f32 * (1.0 - share);
            rect()
                .position(
                    over()
                        .left(room + WIDGET_DAY_BAR)
                        .top((share * floor - labels / 2.0).max(0.0)),
                )
                .child(small(format!("{hours} h")))
                .into_element()
        }))
}

pub(super) fn screen_time(listing: &Listing, size: WidgetSize, tones: Tones) -> Element {
    if listing.rows.is_empty() {
        return rect()
            .expanded()
            .padding(WIDGET_PADDING)
            .child(nothing(listing, tones))
            .into_element();
    }
    let points = points(size);
    let header = rect()
        .child(text(listing.heading.clone(), CAPTION, tones.secondary))
        .child(text(listing.note.clone(), TITLE_2, tones.label).font_weight(700));
    let header_height = (CAPTION.line_height + TITLE_2.line_height) as f32 + WIDGET_LIST_GAP;
    let [side_pane, low_pane] = WIDGET_PANE;
    let chart = |room: (f32, f32)| {
        rect()
            .width(Size::px(room.0))
            .height(Size::px(room.1))
            .padding(WIDGET_PADDING)
            .spacing(WIDGET_LIST_GAP)
            .child(header)
            .child(week(
                &listing.days,
                (
                    room.0 - 2.0 * WIDGET_PADDING,
                    room.1 - 2.0 * WIDGET_PADDING - header_height,
                ),
                tones,
            ))
    };
    let used = |row: &Row, named: bool| {
        let [small, large] = WIDGET_APP;
        let icon = match &row.lead {
            Lead::Icon(path) => app_icon(path, if named { large } else { small }),
            _ => Image::system(Symbol::MacWindow)
                .size(small)
                .color(tones.secondary)
                .into_element(),
        };
        let name = named.then(|| {
            text(row.title.clone(), CAPTION, tones.label)
                .font_weight(600)
                .width(Size::fill())
                .text_overflow(TextOverflow::Ellipsis)
        });
        across()
            .spacing(WIDGET_LIST_GAP)
            .child(icon)
            .child(rect().width(Size::flex(1.0)).maybe_child(name).child(text(
                row.note.clone(),
                CAPTION,
                tones.secondary,
            )))
            .into_element()
    };
    let shown = rect().expanded();
    match size {
        WidgetSize::Small => shown.child(chart((points.width, points.height))),
        WidgetSize::Medium => shown
            .direction(Direction::Horizontal)
            .child(chart((points.width - side_pane, points.height)))
            .child(
                rect()
                    .width(Size::px(side_pane))
                    .height(Size::fill())
                    .padding(Gaps::new_symmetric(WIDGET_PADDING, WIDGET_INSET))
                    .main_align(Alignment::SpaceBetween)
                    .background(color(tones.pane()))
                    .children(listing.rows.iter().take(4).map(|row| used(row, false))),
            ),
        _ => shown
            .child(chart((points.width, points.height - low_pane)))
            .child(
                across()
                    .height(Size::px(low_pane))
                    .cross_align(Alignment::Start)
                    .padding(WIDGET_PADDING)
                    .spacing(WIDGET_GAP)
                    .background(color(tones.pane()))
                    .children(listing.rows.chunks(3).take(2).map(|rows| {
                        rect()
                            .width(Size::flex(1.0))
                            .height(Size::fill())
                            .main_align(Alignment::SpaceBetween)
                            .children(rows.iter().map(|row| used(row, true)))
                            .into_element()
                    })),
            ),
    }
    .into_element()
}

pub(super) fn tip(listing: &Listing, size: WidgetSize, tones: Tones) -> Element {
    let white = tones.tinted(WIDGET_SKY_INK);
    let pale = blended(WIDGET_TIPS_INK, [tones.label; 2], tones.faded);
    let (first, others) = listing
        .heading
        .split_once(' ')
        .unwrap_or((&listing.heading, ""));
    let title = |words: &str| {
        text(words.to_owned(), TITLE_2, white)
            .font_weight(700)
            .width(Size::fill())
            .max_lines(5)
            .text_overflow(TextOverflow::Ellipsis)
    };
    let title = rect()
        .width(Size::flex(1.0))
        .child(title(first))
        .child(title(others).color(beside(pale)));
    let more = (size != WidgetSize::Small).then(|| {
        text(listing.body.clone(), BODY, white)
            .font_weight(600)
            .width(Size::flex(1.6))
            .max_lines(7)
            .text_overflow(TextOverflow::Ellipsis)
    });
    across()
        .height(Size::fill())
        .cross_align(Alignment::End)
        .padding(WIDGET_PADDING)
        .spacing(WIDGET_GAP)
        .child(
            rect()
                .width(Size::flex(1.0))
                .height(Size::fill())
                .content(Content::flex())
                .child(title),
        )
        .maybe_child(more)
        .into_element()
}
