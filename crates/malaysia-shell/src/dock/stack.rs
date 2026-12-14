use std::cmp::Reverse;
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use bk::style::{continuous_corner, text};
use bk::symbol::{Image, Symbol};
use bk::theme::color;
use ctdesign::{BODY, DOCK_LABEL_RADIUS};
use freya_core::prelude::*;
use malaysia_config::{Orientation, StackSort, StackView};
use torin::prelude::{Alignment, Direction, Position, Size};

use crate::localize::tr;

const STACK_ITEMS: usize = 30;
const FAN_ITEMS: usize = 10;
const FAN_ICON: f32 = 48.0;
const FAN_ROW: f32 = 58.0;
const FAN_CURVE: f32 = 0.7;
const FAN_LABEL_GAP: f32 = 8.0;
const FAN_LABEL_WIDTH: f32 = 260.0;
const GRID_ICON: f32 = 56.0;
const GRID_CELL: f32 = 96.0;
const GRID_PADDING: f32 = 16.0;
const GRID_TITLE: f32 = 36.0;
const GRID_FOOTER: f32 = 40.0;
const GRID_RADIUS: f32 = 18.0;
const GRID_GAP: f32 = 10.0;

#[derive(Clone, PartialEq)]
pub struct Opened {
    pub folder: PathBuf,
    pub entries: Vec<PathBuf>,
    pub view: StackView,
}

pub fn entries(folder: &Path, sort: StackSort) -> Vec<PathBuf> {
    let mut entries: Vec<(Metadata, PathBuf)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|entry| Some((entry.metadata().ok()?, entry.path())))
        .collect();
    let name = |path: &Path| {
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
    };
    match sort {
        StackSort::Added => {
            entries.sort_by_key(|(metadata, _)| Reverse((metadata.ctime(), metadata.ctime_nsec())))
        }
        StackSort::Modified => {
            entries.sort_by_key(|(metadata, _)| Reverse(metadata.modified().ok()))
        }
        StackSort::Created => entries.sort_by_key(|(metadata, _)| Reverse(metadata.created().ok())),
        StackSort::Name => entries.sort_by_cached_key(|(_, path)| name(path)),
        StackSort::Kind => entries.sort_by_cached_key(|(metadata, path)| {
            let kind = path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            (!metadata.is_dir(), kind, name(path))
        }),
    }
    entries
        .into_iter()
        .take(STACK_ITEMS)
        .map(|(_, path)| path)
        .collect()
}

pub fn shown_as(view: StackView, count: usize, orientation: Orientation) -> StackView {
    match (view, orientation) {
        (_, Orientation::Left | Orientation::Right) => StackView::List,
        (StackView::Automatic, _) if count <= FAN_ITEMS => StackView::Fan,
        (StackView::Automatic, _) => StackView::Grid,
        (view, _) => view,
    }
}

fn grid_columns(count: usize) -> usize {
    ((count as f32).sqrt().ceil() as usize).clamp(3, 6)
}

pub fn extent(opened: &Opened) -> f32 {
    match opened.view {
        StackView::Fan => (opened.entries.len().min(FAN_ITEMS) + 1) as f32 * FAN_ROW + GRID_GAP,
        _ => {
            let rows = opened
                .entries
                .len()
                .div_ceil(grid_columns(opened.entries.len()))
                .max(1);
            rows as f32 * GRID_CELL + GRID_TITLE + GRID_FOOTER + 2.0 * GRID_PADDING + GRID_GAP
        }
    }
}

fn picture(path: &Path, size: f32, ink: ctdesign::Rgba) -> Element {
    let symbol = match path.is_dir() {
        true => Symbol::Folder,
        false => Symbol::Document,
    };
    Image::system(symbol).size(size * 0.7).color(ink).into()
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

pub fn view(
    opened: &Opened,
    anchor: f32,
    bottom: f32,
    width: f32,
    (fill, ink): (ctdesign::Rgba, ctdesign::Rgba),
    choose: impl Fn(Option<PathBuf>) + Clone + 'static,
) -> Element {
    let closing = choose.clone();
    let backdrop = rect()
        .position(Position::new_absolute().left(0.0).top(0.0))
        .width(Size::fill())
        .height(Size::fill())
        .on_press(move |_| closing(None));
    let shown = match opened.view {
        StackView::Fan => fan(opened, anchor, bottom, (fill, ink), choose),
        _ => grid(opened, anchor, bottom, width, (fill, ink), choose),
    };
    rect()
        .position(Position::new_absolute().left(0.0).top(0.0))
        .width(Size::fill())
        .height(Size::fill())
        .child(backdrop)
        .children(shown)
        .into()
}

fn capsule(name: String, fill: ctdesign::Rgba, ink: ctdesign::Rgba) -> Element {
    rect()
        .padding((4.0, 10.0))
        .corner_radius(continuous_corner(DOCK_LABEL_RADIUS))
        .background(color(fill))
        .max_width(Size::px(FAN_LABEL_WIDTH))
        .child(text(name, BODY, ink))
        .into()
}

fn fan(
    opened: &Opened,
    anchor: f32,
    bottom: f32,
    (fill, ink): (ctdesign::Rgba, ctdesign::Rgba),
    choose: impl Fn(Option<PathBuf>) + Clone + 'static,
) -> Vec<Element> {
    let open_folder = (
        opened.folder.clone(),
        tr!("open-in-fushi").to_owned(),
        Image::system(Symbol::ArrowRight)
            .size(FAN_ICON * 0.45)
            .color(ink)
            .into(),
    );
    let rows = opened
        .entries
        .iter()
        .take(FAN_ITEMS)
        .map(|path| (path.clone(), name_of(path), picture(path, FAN_ICON, ink)))
        .chain([open_folder]);
    rows.enumerate()
        .map(|(row, (path, name, icon))| {
            let curve = FAN_CURVE * (row * row) as f32;
            let top = bottom - (row + 1) as f32 * FAN_ROW;
            let right = anchor + curve + FAN_ICON / 2.0;
            let choose = choose.clone();
            rect()
                .position(
                    Position::new_absolute()
                        .left(right - FAN_LABEL_WIDTH - FAN_ICON - FAN_LABEL_GAP)
                        .top(top),
                )
                .width(Size::px(FAN_LABEL_WIDTH + FAN_LABEL_GAP + FAN_ICON))
                .height(Size::px(FAN_ROW))
                .direction(Direction::Horizontal)
                .main_align(Alignment::End)
                .cross_align(Alignment::Center)
                .spacing(FAN_LABEL_GAP)
                .on_press(move |_| choose(Some(path.clone())))
                .child(capsule(name, fill, ink))
                .child(
                    rect()
                        .width(Size::px(FAN_ICON))
                        .height(Size::px(FAN_ICON))
                        .corner_radius(FAN_ICON / 2.0)
                        .background(color(fill))
                        .center()
                        .child(icon),
                )
                .into()
        })
        .collect()
}

fn grid(
    opened: &Opened,
    anchor: f32,
    bottom: f32,
    width: f32,
    (fill, ink): (ctdesign::Rgba, ctdesign::Rgba),
    choose: impl Fn(Option<PathBuf>) + Clone + 'static,
) -> Vec<Element> {
    let columns = grid_columns(opened.entries.len());
    let panel_width = columns as f32 * GRID_CELL + 2.0 * GRID_PADDING;
    let panel_height = extent(opened) - GRID_GAP;
    let left = (anchor - panel_width / 2.0).clamp(0.0, (width - panel_width).max(0.0));
    let cells = opened.entries.iter().map(|path| {
        let (choose, chosen) = (choose.clone(), path.clone());
        rect()
            .width(Size::px(GRID_CELL))
            .height(Size::px(GRID_CELL))
            .cross_align(Alignment::Center)
            .main_align(Alignment::Center)
            .spacing(4.0)
            .on_press(move |_| choose(Some(chosen.clone())))
            .child(
                rect()
                    .width(Size::px(GRID_ICON))
                    .height(Size::px(GRID_ICON))
                    .center()
                    .child(picture(path, GRID_ICON, ink)),
            )
            .child(rect().max_width(Size::px(GRID_CELL - 8.0)).child(text(
                name_of(path),
                BODY,
                ink,
            )))
            .into()
    });
    let rows: Vec<Element> = cells
        .collect::<Vec<Element>>()
        .chunks(columns)
        .map(|row| {
            rect()
                .direction(Direction::Horizontal)
                .children(row.to_vec())
                .into()
        })
        .collect();
    let folder = opened.folder.clone();
    vec![
        rect()
            .position(
                Position::new_absolute()
                    .left(left)
                    .top(bottom - GRID_GAP - panel_height),
            )
            .width(Size::px(panel_width))
            .height(Size::px(panel_height))
            .padding(GRID_PADDING)
            .corner_radius(continuous_corner(GRID_RADIUS))
            .background(color(fill))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(GRID_TITLE))
                    .center()
                    .child(text(name_of(&opened.folder), BODY, ink)),
            )
            .children(rows)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(GRID_FOOTER))
                    .main_align(Alignment::End)
                    .cross_align(Alignment::End)
                    .on_press(move |_| choose(Some(folder.clone())))
                    .child(text(tr!("open-in-fushi"), BODY, ink)),
            )
            .into(),
    ]
}
