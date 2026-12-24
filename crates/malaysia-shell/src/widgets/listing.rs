use std::path::{Path, PathBuf};

use bk::gesture::TapGesture;
use bk::modifiers::ViewModifiers;
use bk::prelude::Bytes;
use bk::style::{continuous_corner, text};
use bk::symbol::{Image, Symbol};
use bk::theme::color;
use ctdesign::{BODY, CAPTION, HEADLINE, TITLE_2, TITLE_3};
use freya_core::elements::image::{AspectRatio, ImageCover, ImageHandle};
use freya_core::prelude::*;
use malaysia_config::{Source, WidgetKind, WidgetSize};
use malaysia_design::{WIDGET_GAP, WIDGET_LIST_GAP, WIDGET_PADDING, WIDGET_PICTURE};
use torin::prelude::{Alignment, Content, Direction, Size};

use super::net::{picture, use_refreshed};
use super::photos::decoded;
use super::{Tones, cards, feed, files, has_band, points, tiles, tips, usage};
use crate::thumbnails::{thumbnail, use_made};

pub(super) const MOST_ROWS: usize = 16;
const PICTURE_PIXELS: u32 = 256;

#[derive(Clone, Default, PartialEq)]
pub(super) enum Lead {
    #[default]
    None,
    Check(bool),
    Picture(String),
    Icon(PathBuf),
}

#[derive(Clone, PartialEq)]
pub(super) enum Action {
    Link(String),
    File(PathBuf),
    New(PathBuf),
    NewNote,
    Folder(WidgetKind),
    Toggle(PathBuf, String),
    Run(PathBuf),
}

#[derive(Clone, Default, PartialEq)]
pub(super) struct Row {
    pub(super) lead: Lead,
    pub(super) title: String,
    pub(super) detail: String,
    pub(super) note: String,
    pub(super) action: Option<Action>,
}

#[derive(Default, PartialEq)]
pub(super) struct Listing {
    pub(super) heading: String,
    pub(super) note: String,
    pub(super) body: String,
    pub(super) rows: Vec<Row>,
    pub(super) days: Vec<u64>,
    pub(super) whole: Option<Action>,
    pub(super) empty: &'static str,
    pub(super) title_lines: usize,
}

fn read(kind: WidgetKind, source: Source) -> Listing {
    let source = source.name();
    match kind {
        WidgetKind::News => feed::news(source),
        WidgetKind::Podcasts => feed::podcasts(),
        WidgetKind::TopAlbums => feed::albums(),
        WidgetKind::Movies => feed::movies(),
        WidgetKind::Reminders => files::reminders(source),
        WidgetKind::Note => files::note(source),
        WidgetKind::Notes => files::notes(),
        WidgetKind::QuickNote => files::quick_note(),
        WidgetKind::Contact => files::contacts(source),
        WidgetKind::Journal => files::journal(),
        WidgetKind::ReadingList => files::reading_list(),
        WidgetKind::Shortcuts => files::shortcuts(source),
        WidgetKind::ScreenTime => usage::listing(),
        _ => tips::listing(),
    }
}

fn report(done: std::io::Result<()>) {
    if let Err(error) = done {
        eprintln!("the widget could not do that: {error}");
    }
}

fn open_new(path: PathBuf) {
    let made = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| {
            std::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(&path)
        });
    match made {
        Ok(_) => {
            spawn(bk::portal::open_file(path, false));
        }
        Err(error) => report(Err(error)),
    }
}

pub(super) fn open_folder(kind: WidgetKind) {
    let Some(folder) = files::folder(kind) else {
        return;
    };
    report(std::fs::create_dir_all(&folder));
    let uri = ctappearance::file_uri(&folder);
    spawn(async move { bk::portal::open_uri(&uri, false).await });
}

pub(super) fn act(action: Action, mut changes: State<u32>) {
    match action {
        Action::Link(uri) => {
            let known = ["https://", "http://", "mailto:", "tel:"];
            if known.iter().any(|scheme| uri.starts_with(scheme)) {
                spawn(async move { bk::portal::open_uri(&uri, false).await });
            }
        }
        Action::File(path) => {
            spawn(bk::portal::open_file(path, false));
        }
        Action::New(path) => open_new(path),
        Action::NewNote => {
            if let Some(path) = files::new_note() {
                open_new(path);
            }
        }
        Action::Folder(kind) => open_folder(kind),
        Action::Toggle(path, line) => {
            report(files::toggle(&path, &line));
            *changes.write() += 1;
        }
        Action::Run(script) => {
            std::thread::spawn(move || report(files::run(&script)));
        }
    }
}

#[derive(PartialEq)]
pub(super) struct Tap {
    pub(super) shown: Element,
    pub(super) room: (Size, Size),
    pub(super) name: String,
    pub(super) tapped: Callback<(), ()>,
}

impl Component for Tap {
    fn render(&self) -> impl IntoElement {
        let tapped = self.tapped.clone();
        rect()
            .width(self.room.0.clone())
            .height(self.room.1.clone())
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(self.name.clone())
            .gesture(TapGesture::new().on_ended(move |_| tapped.call(())))
            .child(self.shown.clone())
    }
}

pub(super) fn acting(
    shown: Rect,
    height: Size,
    name: &str,
    action: Option<Action>,
    changes: State<u32>,
) -> Element {
    let Some(action) = action else {
        return shown.into_element();
    };
    Tap {
        shown: shown.into_element(),
        room: (Size::fill(), height),
        name: name.to_owned(),
        tapped: (move |()| act(action.clone(), changes)).into(),
    }
    .into_element()
}

pub(super) fn covered(shown: Option<ImageHandle>, side: f32, tones: Tones) -> Rect {
    let corner = continuous_corner(WIDGET_LIST_GAP);
    rect()
        .width(Size::px(side))
        .height(Size::px(side))
        .corner_radius(corner)
        .background(color(tones.fill))
        .center()
        .maybe_child(shown.map(|shown| {
            image(shown)
                .width(Size::px(side))
                .height(Size::px(side))
                .aspect_ratio(AspectRatio::Max)
                .image_cover(ImageCover::Center)
                .corner_radius(corner)
        }))
}

#[derive(PartialEq)]
pub(super) struct Picture {
    pub(super) url: String,
    pub(super) side: f32,
    pub(super) tones: Tones,
}

impl Component for Picture {
    fn render_key(&self) -> DiffKey {
        (&self.url).into()
    }

    fn render(&self) -> impl IntoElement {
        let url = self.url.clone();
        let made = use_made(|| {});
        let (path, _) = use_refreshed(|| None, move || picture(&url));
        let shown = use_memo(move || {
            made.read();
            let bytes = thumbnail(path.read().as_ref()?, PICTURE_PIXELS)?;
            decoded(Bytes::from(bytes))
        });
        covered(shown.read().clone(), self.side, self.tones)
    }
}

pub(super) fn app_icon(path: &Path, side: f32) -> Element {
    let read = path.to_owned();
    Image::deferred(path, Symbol::MacWindow, move || {
        std::fs::read(&read).ok().map(Into::into)
    })
    .frame(side, side)
    .into_element()
}

fn lead(lead: &Lead, tones: Tones) -> Option<Element> {
    let symbol = |symbol, ink| Image::system(symbol).font(TITLE_3).color(ink);
    Some(match lead {
        Lead::None => return None,
        Lead::Check(false) => symbol(Symbol::Circle, tones.secondary).into_element(),
        Lead::Check(true) => symbol(Symbol::CheckmarkCircleFill, tones.good).into_element(),
        Lead::Picture(url) => Picture {
            url: url.clone(),
            side: WIDGET_PICTURE,
            tones,
        }
        .into_element(),
        Lead::Icon(path) => app_icon(path, TITLE_2.line_height as f32),
    })
}

fn row(row: &Row, lines: usize, small: bool, tones: Tones, changes: State<u32>) -> Element {
    let done = matches!(row.lead, Lead::Check(true));
    let pictured = matches!(row.lead, Lead::Picture(_));
    let shown = rect()
        .width(Size::fill())
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(WIDGET_LIST_GAP)
        .maybe_child(lead(&row.lead, tones).filter(|_| !(small && pictured)))
        .child(
            rect()
                .width(Size::flex(1.0))
                .child(
                    text(
                        row.title.clone(),
                        BODY,
                        match done {
                            true => tones.secondary,
                            false => tones.text,
                        },
                    )
                    .width(Size::fill())
                    .max_lines(lines)
                    .text_overflow(TextOverflow::Ellipsis),
                )
                .maybe_child((!row.detail.is_empty()).then(|| {
                    text(row.detail.clone(), CAPTION, tones.secondary)
                        .width(Size::fill())
                        .text_overflow(TextOverflow::Ellipsis)
                })),
        )
        .maybe_child(
            (!row.note.is_empty()).then(|| text(row.note.clone(), CAPTION, tones.secondary)),
        );
    acting(shown, Size::Inner, &row.title, row.action.clone(), changes)
}

fn row_height(rows: &[Row], lines: usize, small: bool) -> f32 {
    let pictured = !small && rows.iter().any(|row| matches!(row.lead, Lead::Picture(_)));
    let detailed = rows.iter().any(|row| !row.detail.is_empty());
    match (pictured, detailed) {
        (true, _) => WIDGET_PICTURE,
        (_, true) => (BODY.line_height + CAPTION.line_height) as f32,
        _ => (lines as f32 * BODY.line_height as f32).max(TITLE_3.line_height as f32),
    }
}

pub(super) fn rows(
    listing: &Listing,
    room: f32,
    columns: usize,
    small: bool,
    tones: Tones,
    changes: State<u32>,
) -> Rect {
    let lines = listing.title_lines.max(1);
    let fitting = (room / (row_height(&listing.rows, lines, small) + WIDGET_LIST_GAP)) as usize;
    let columns = listing
        .rows
        .chunks(fitting.max(1))
        .take(columns)
        .map(|rows| {
            rect()
                .width(Size::flex(1.0))
                .spacing(WIDGET_LIST_GAP)
                .children(
                    rows.iter()
                        .map(|shown| row(shown, lines, small, tones, changes)),
                )
                .into_element()
        });
    rect()
        .width(Size::fill())
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .spacing(2.0 * WIDGET_GAP)
        .children(columns)
}

#[derive(PartialEq)]
pub struct List {
    pub kind: WidgetKind,
    pub size: WidgetSize,
    pub source: Source,
    pub tones: Tones,
}

impl Component for List {
    fn render_key(&self) -> DiffKey {
        (&(self.kind as u8, self.size as u8, self.source)).into()
    }

    fn render(&self) -> impl IntoElement {
        let (kind, source, tones) = (self.kind, self.source, self.tones);
        let (listing, changes) = use_refreshed(|| None, move || Some(read(kind, source)));
        let listing = listing.read();
        let Some(listing) = &*listing else {
            return rect().expanded().into_element();
        };
        let (size, notes) = (self.size, has_band(kind));
        match kind {
            _ if notes => return cards::notes(listing, kind, size, tones, changes),
            WidgetKind::Reminders => return cards::reminders(listing, size, tones, changes),
            WidgetKind::ReadingList => return cards::reading_list(listing, size, tones, changes),
            WidgetKind::Podcasts | WidgetKind::TopAlbums | WidgetKind::Movies => {
                return cards::chart(listing, kind, size, tones, changes);
            }
            WidgetKind::Contact => return tiles::people(listing, size, tones, changes),
            WidgetKind::Shortcuts => return tiles::shortcuts(listing, size, tones, changes),
            WidgetKind::ScreenTime => return tiles::screen_time(listing, size, tones),
            WidgetKind::Tips => return tiles::tip(listing, size, tones),
            WidgetKind::Journal => {
                return tiles::Journal {
                    streak: listing.note.clone(),
                    whole: listing.whole.clone(),
                    size,
                    tones,
                    changes,
                }
                .into_element();
            }
            _ => {}
        }
        let small = size == WidgetSize::Small;
        let heading = rect()
            .width(Size::fill())
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(WIDGET_LIST_GAP)
            .child(
                text(listing.heading.clone(), HEADLINE, tones.accent)
                    .width(Size::flex(1.0))
                    .text_overflow(TextOverflow::Ellipsis),
            )
            .maybe_child(
                (!listing.note.is_empty())
                    .then(|| text(listing.note.clone(), CAPTION, tones.secondary)),
            );
        let whole = listing.whole.clone();
        let body = &listing.body;
        let room = points(size).height - 2.0 * WIDGET_PADDING - HEADLINE.line_height as f32;
        if !body.is_empty() || listing.rows.is_empty() {
            let (words, ink) = match body.is_empty() {
                true => (listing.empty.to_owned(), tones.secondary),
                false => (body.clone(), tones.text),
            };
            let lines = (room - WIDGET_LIST_GAP) / BODY.line_height as f32;
            let all = rect()
                .expanded()
                .spacing(WIDGET_LIST_GAP)
                .child(heading)
                .child(
                    text(words, BODY, ink)
                        .width(Size::fill())
                        .max_lines(lines as usize)
                        .text_overflow(TextOverflow::Ellipsis),
                );
            return acting(all, Size::fill(), &listing.heading, whole, changes);
        }
        let columns = if size == WidgetSize::ExtraLarge { 2 } else { 1 };
        rect()
            .expanded()
            .spacing(WIDGET_LIST_GAP)
            .child(acting(
                heading,
                Size::Inner,
                &listing.heading,
                whole,
                changes,
            ))
            .child(rows(listing, room, columns, small, tones, changes))
            .into_element()
    }
}
