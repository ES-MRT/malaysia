use bk::style::{continuous_corner, text};
use bk::symbol::{Image, Symbol};
use bk::theme::color;
use ctdesign::{BODY, CAPTION, HAIRLINE, HEADLINE, LARGE_TITLE, Rgba, TITLE, TITLE_2, TITLE_3};
use freya_core::prelude::*;
use malaysia_config::{WidgetKind, WidgetSize};
use malaysia_design::{
    WIDGET_BADGE, WIDGET_BAND, WIDGET_BIG_COUNT, WIDGET_COVER, WIDGET_GAP, WIDGET_HERO,
    WIDGET_HERO_COVER, WIDGET_LIST_GAP, WIDGET_NOTE_ROW, WIDGET_PADDING, WIDGET_RADIUS,
    WIDGET_SKY_INK,
};
use torin::prelude::{Alignment, Content, Direction, Gaps, Position, Size};

use super::listing::{Lead, Listing, Picture, Row, acting, rows};
use super::{Tones, points, strip};
use crate::localize::tr;
use crate::menubar::control_center::{BLUE, ORANGE, PINK, PURPLE, tint};

const DOT: f32 = 1.3;
const DOT_PITCH: f32 = 3.7;
const DOTS_BELOW: f32 = 5.6;

type Changes = State<u32>;

pub(super) fn across() -> Rect {
    rect()
        .width(Size::fill())
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .cross_align(Alignment::Center)
}

pub(super) fn separator(tones: Tones) -> Rect {
    rect()
        .width(Size::fill())
        .height(Size::px(HAIRLINE))
        .background(color(tones.line()))
}

fn dots(width: f32, tones: Tones) -> Rect {
    let end = width - 2.0 * WIDGET_LIST_GAP;
    let line = format!(
        r#"<path d="M{DOT} {DOT}H{end}" stroke="black" stroke-width="{DOT}" stroke-linecap="round" stroke-dasharray="0.01 {DOT_PITCH}"/>"#
    );
    strip(&line, (end, 2.0 * DOT), tones.line()).position(
        Position::new_absolute()
            .top(WIDGET_BAND + DOTS_BELOW - DOT)
            .left(WIDGET_LIST_GAP),
    )
}

pub(super) fn notes(
    listing: &Listing,
    kind: WidgetKind,
    size: WidgetSize,
    tones: Tones,
    changes: Changes,
) -> Element {
    let points = points(size);
    let ink = tones.tinted(WIDGET_SKY_INK);
    let symbol = match kind {
        WidgetKind::QuickNote => Symbol::SquareAndPencil,
        _ => Symbol::Folder,
    };
    let band = across()
        .height(Size::px(WIDGET_BAND))
        .padding(Gaps::new_symmetric(0.0, WIDGET_PADDING))
        .spacing(2.0 * WIDGET_LIST_GAP)
        .child(
            Image::system(symbol)
                .size(WIDGET_BADGE / 2.0 + DOT_PITCH)
                .color(ink),
        )
        .child(
            text(tr!("widget-notes"), TITLE_3, ink)
                .font_weight(600)
                .width(Size::flex(1.0)),
        );
    let paper = rect()
        .expanded()
        .child(band)
        .child(dots(points.width, tones));
    if listing.rows.is_empty() {
        let (title, body) = match listing.empty.is_empty() {
            true => (&*listing.heading, &*listing.body),
            false => ("", listing.empty),
        };
        let taken = WIDGET_BAND + 2.0 * WIDGET_PADDING + CAPTION.line_height as f32;
        let titled = f32::from(u8::from(!title.is_empty())) * 2.0;
        let lines = (points.height - taken) / HEADLINE.line_height as f32 - titled;
        let words = |words: &str, ink: Rgba, lines: usize| {
            (!words.is_empty()).then(|| {
                text(words.to_owned(), BODY, ink)
                    .width(Size::fill())
                    .max_lines(lines.max(1))
                    .text_overflow(TextOverflow::Ellipsis)
            })
        };
        let shown = paper.child(
            rect()
                .width(Size::fill())
                .padding(WIDGET_PADDING)
                .maybe_child(words(title, tones.text, 2).map(|title| title.font_weight(600)))
                .maybe_child(words(body, tones.secondary, lines as usize))
                .maybe_child((!listing.note.is_empty()).then(|| {
                    rect().padding((WIDGET_LIST_GAP, 0.0, 0.0, 0.0)).child(text(
                        listing.note.clone(),
                        CAPTION,
                        tones.secondary,
                    ))
                })),
        );
        return acting(
            shown,
            Size::fill(),
            &listing.heading,
            listing.whole.clone(),
            changes,
        );
    }
    let detailed = size != WidgetSize::Medium;
    let height = WIDGET_NOTE_ROW[usize::from(detailed)];
    let fitting = ((points.height - WIDGET_BAND) / height) as usize;
    let row =
        |index: usize, row: &Row| {
            let shown = rect()
                .width(Size::fill())
                .height(Size::px(height))
                .main_align(Alignment::Center)
                .child(
                    text(row.title.clone(), BODY, tones.text)
                        .font_weight(600)
                        .width(Size::fill())
                        .text_overflow(TextOverflow::Ellipsis),
                )
                .maybe_child(detailed.then(|| {
                    let detail = match &*row.detail {
                        "" => tr!("widget-note-no-text"),
                        detail => detail,
                    };
                    text(format!("{}  {detail}", row.note), CAPTION, tones.secondary)
                        .width(Size::fill())
                        .text_overflow(TextOverflow::Ellipsis)
                }));
            rect()
                .width(Size::fill())
                .maybe_child((index > 0).then(|| {
                    separator(tones).position(Position::new_absolute().top(0.0).left(0.0))
                }))
                .child(acting(
                    shown,
                    Size::Inner,
                    &row.title,
                    row.action.clone(),
                    changes,
                ))
                .into_element()
        };
    let columns = if size == WidgetSize::ExtraLarge { 2 } else { 1 };
    paper
        .child(
            across()
                .cross_align(Alignment::Start)
                .padding((WIDGET_LIST_GAP, WIDGET_PADDING, 0.0, WIDGET_PADDING))
                .spacing(2.0 * WIDGET_GAP)
                .children(listing.rows.chunks(fitting).take(columns).map(|rows| {
                    rect()
                        .width(Size::flex(1.0))
                        .children(
                            rows.iter()
                                .enumerate()
                                .map(|(index, shown)| row(index, shown)),
                        )
                        .into_element()
                })),
        )
        .into_element()
}

pub(super) fn nothing(listing: &Listing, tones: Tones) -> Rect {
    rect().expanded().center().child(
        text(listing.empty, BODY, tones.secondary)
            .width(Size::fill())
            .text_align(TextAlign::Center)
            .max_lines(4)
            .text_overflow(TextOverflow::Ellipsis),
    )
}

pub(super) fn reminders(
    listing: &Listing,
    size: WidgetSize,
    tones: Tones,
    changes: Changes,
) -> Element {
    let blue = tones.tinted(tint(BLUE));
    let room = points(size).height - 2.0 * WIDGET_PADDING;
    let name = text(listing.heading.clone(), TITLE_3, blue)
        .font_weight(600)
        .text_overflow(TextOverflow::Ellipsis);
    let count = |font| text(listing.note.clone(), font, tones.label).font_weight(700);
    let big = LARGE_TITLE.scaled(WIDGET_BIG_COUNT);
    let badge = || {
        rect()
            .width(Size::px(WIDGET_BADGE))
            .height(Size::px(WIDGET_BADGE))
            .corner_radius(WIDGET_BADGE / 2.0)
            .background(color(blue))
            .center()
            .child(
                Image::system(Symbol::ListBullet)
                    .size(TITLE.size as f32)
                    .color(tones.on_accent),
            )
    };
    let list = |room: f32, columns: usize| match listing.rows.is_empty() {
        true => nothing(listing, tones),
        false => rows(listing, room, columns, false, tones, changes),
    };
    let headed = |header: Rect| {
        acting(
            header,
            Size::Inner,
            &listing.heading,
            listing.whole.clone(),
            changes,
        )
    };
    let shown = rect().expanded();
    match size {
        WidgetSize::Small => {
            let header = TITLE.line_height as f32;
            shown
                .padding((
                    WIDGET_PADDING / 2.0,
                    WIDGET_PADDING,
                    WIDGET_PADDING,
                    WIDGET_PADDING,
                ))
                .spacing(WIDGET_LIST_GAP)
                .child(headed(
                    across()
                        .child(name.width(Size::flex(1.0)))
                        .child(count(TITLE)),
                ))
                .child(list(room + WIDGET_PADDING / 2.0 - header, 1))
        }
        WidgetSize::Medium => {
            let side = rect()
                .height(Size::fill())
                .main_align(Alignment::SpaceBetween)
                .child(badge())
                .child(
                    rect()
                        .width(Size::fill())
                        .child(count(big))
                        .child(name.width(Size::fill()).max_lines(2)),
                );
            shown
                .padding(WIDGET_PADDING)
                .direction(Direction::Horizontal)
                .content(Content::flex())
                .spacing(WIDGET_LIST_GAP)
                .child(
                    rect()
                        .width(Size::flex(1.05))
                        .height(Size::fill())
                        .child(acting(
                            side,
                            Size::fill(),
                            &listing.heading,
                            listing.whole.clone(),
                            changes,
                        )),
                )
                .child(
                    rect()
                        .width(Size::flex(2.0))
                        .height(Size::fill())
                        .child(list(room + WIDGET_LIST_GAP, 1)),
                )
        }
        _ => {
            let header = big.line_height as f32 + TITLE_3.line_height as f32;
            let columns = if size == WidgetSize::ExtraLarge { 2 } else { 1 };
            shown
                .padding(WIDGET_PADDING)
                .spacing(WIDGET_LIST_GAP)
                .child(headed(
                    across()
                        .child(rect().width(Size::flex(1.0)).child(count(big)).child(name))
                        .child(badge()),
                ))
                .child(separator(tones))
                .child(list(room - header - 2.0 * WIDGET_LIST_GAP, columns))
        }
    }
    .into_element()
}

pub(super) fn reading_list(
    listing: &Listing,
    size: WidgetSize,
    tones: Tones,
    changes: Changes,
) -> Element {
    let header = across()
        .spacing(WIDGET_LIST_GAP / 2.0)
        .child(
            Image::system(Symbol::Safari)
                .font_size(TITLE_2.size as f32)
                .color(tones.secondary),
        )
        .child(
            text(listing.heading.clone(), HEADLINE, tones.secondary)
                .font_weight(600)
                .width(Size::flex(1.0))
                .text_overflow(TextOverflow::Ellipsis),
        );
    let room = points(size).height - 2.0 * WIDGET_PADDING - TITLE_2.line_height as f32;
    let columns = if size == WidgetSize::ExtraLarge { 2 } else { 1 };
    rect()
        .expanded()
        .padding(WIDGET_PADDING)
        .spacing(WIDGET_LIST_GAP)
        .child(acting(
            header,
            Size::Inner,
            &listing.heading,
            listing.whole.clone(),
            changes,
        ))
        .child(match listing.rows.is_empty() {
            true => nothing(listing, tones),
            false => rows(listing, room, columns, false, tones, changes),
        })
        .into_element()
}

fn covered_row(row: &Row, side: f32, tones: Tones, changes: Changes) -> Element {
    let url = match &row.lead {
        Lead::Picture(url) => url.clone(),
        _ => String::new(),
    };
    let [_, large] = WIDGET_COVER;
    let shown = across()
        .cross_align(match side > large {
            true => Alignment::End,
            false => Alignment::Center,
        })
        .spacing(2.0 * WIDGET_LIST_GAP)
        .child(Picture { url, side, tones })
        .child(
            rect()
                .width(Size::flex(1.0))
                .child(
                    text(row.title.clone(), BODY, tones.text)
                        .font_weight(600)
                        .width(Size::fill())
                        .max_lines(2)
                        .text_overflow(TextOverflow::Ellipsis),
                )
                .child(
                    text(row.detail.clone(), CAPTION, tones.secondary)
                        .width(Size::fill())
                        .text_overflow(TextOverflow::Ellipsis),
                ),
        );
    acting(shown, Size::Inner, &row.title, row.action.clone(), changes)
}

pub(super) fn chart(
    listing: &Listing,
    kind: WidgetKind,
    size: WidgetSize,
    tones: Tones,
    changes: Changes,
) -> Element {
    let (symbol, index) = match kind {
        WidgetKind::Podcasts => (Symbol::Mic, PURPLE),
        WidgetKind::TopAlbums => (Symbol::MusicNote, PINK),
        _ => (Symbol::Tv, ORANGE),
    };
    let icon = Image::system(symbol)
        .size(TITLE.size as f32)
        .color(tones.tinted(tint(index)));
    let shown = rect().expanded();
    let heading = text(listing.heading.clone(), TITLE_2, tones.label)
        .font_weight(700)
        .width(Size::flex(1.0))
        .text_overflow(TextOverflow::Ellipsis);
    let [small, large] = WIDGET_COVER;
    let Some((first, others)) = listing.rows.split_first() else {
        return shown
            .padding(WIDGET_PADDING)
            .child(across().child(heading).child(icon))
            .child(nothing(listing, tones))
            .into_element();
    };
    if size == WidgetSize::Medium {
        let shown_rows = listing.rows.iter().take(2);
        return shown
            .padding(WIDGET_PADDING)
            .main_align(Alignment::SpaceBetween)
            .child(across().child(heading).child(icon))
            .children(shown_rows.map(|row| covered_row(row, small, tones, changes)))
            .into_element();
    }
    let columns = if size == WidgetSize::ExtraLarge { 2 } else { 1 };
    let mut top_corners = continuous_corner(WIDGET_RADIUS);
    top_corners.fill_bottom(0.0);
    let hero = rect()
        .width(Size::fill())
        .height(Size::px(WIDGET_HERO))
        .padding(WIDGET_PADDING)
        .main_align(Alignment::Center)
        .corner_radius(top_corners)
        .background(color(tones.pane()))
        .child(covered_row(first, WIDGET_HERO_COVER, tones, changes))
        .child(
            rect()
                .position(Position::new_absolute().top(0.0).right(0.0))
                .child(icon),
        );
    shown
        .child(hero)
        .child(
            across()
                .height(Size::fill())
                .cross_align(Alignment::Start)
                .padding(WIDGET_PADDING)
                .spacing(2.0 * WIDGET_GAP)
                .children(others.chunks(3).take(columns).map(|rows| {
                    rect()
                        .width(Size::flex(1.0))
                        .height(Size::fill())
                        .main_align(Alignment::SpaceBetween)
                        .children(
                            rows.iter()
                                .map(|row| covered_row(row, large, tones, changes)),
                        )
                        .into_element()
                })),
        )
        .into_element()
}
