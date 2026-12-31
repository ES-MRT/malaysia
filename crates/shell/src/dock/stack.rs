use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use bk::menu::{measure_text_weight, truncate_middle};
use bk::platform::{
    PopoverShape, PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupId, PopupSpec, Popups,
};
use bk::prelude::{Bytes, ScrollView};
use bk::style::text;
use bk::symbol::{Image, Symbol};
use bk::theme::{color, over_glass, popover_palette, resolved};
use config::{Dock as Settings, Orientation, StackSort, StackView};
use ctdesign::{BODY, POPOVER};
use design::{DOCK_LABEL_PADDING_X, DOCK_LABEL_PADDING_Y, shell_palette};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use torin::prelude::{Alignment, Direction, Gaps, Position, Size};

use crate::localize::tr;
use crate::shared::base::apps::{App as DesktopApp, colored_folder, file_icon};
use crate::shared::base::thumbnails::{fitted, thumbnail, use_made};

const STACK_ITEMS: usize = 30;
const PILE_TILTS: [f32; 3] = [0.0, -7.0, 6.0];
const PILE_SHARE: f32 = 0.86;
const FAN_ITEMS: usize = 10;
const FAN_TILE: f32 = 64.0;
const FAN_ICON: f32 = 56.0;
const FAN_ARROW_SHARE: f32 = 0.72;
const FAN_ROW: f32 = 64.0;
const FAN_GAP: f32 = 29.0;
const FAN_ARC_RADIUS: f32 = 3700.0;
const FAN_ARC_ROWS_BELOW: f32 = 1.5;
const FAN_LABEL_GAP: f32 = 4.0;
const FAN_LABEL_WIDTH: f32 = 260.0;
const GRID_ICON: f32 = 64.0;
const GRID_CELL: f32 = 96.0;
const GRID_LABEL_LINES: usize = 2;
const GRID_VISIBLE_ROWS: usize = 4;
const GRID_HOVER_RADIUS: f32 = 6.0;
const GRID_HOVER_SHARE_OF_INK: f32 = 0.25;
const GRID_PADDING: f32 = 16.0;
const GRID_TITLE: f32 = 36.0;
const GRID_FOOTER: f32 = 40.0;
const GRID_GAP: f32 = 10.0;
const GRID_BACK: f32 = 14.0;

#[derive(Clone, PartialEq)]
pub struct Opened {
    pub folder: PathBuf,
    pub entries: Vec<PathBuf>,
    pub sort: StackSort,
    pub view: StackView,
}

pub fn opened(folder: &Path, settings: &Settings) -> Opened {
    let (sort, _, view) = super::folder_options(settings, folder);
    let entries = entries(folder, sort);
    Opened {
        folder: folder.to_owned(),
        view: shown_as(view, entries.len(), settings.orientation),
        entries,
        sort,
    }
}

pub fn entries(folder: &Path, sort: StackSort) -> Vec<PathBuf> {
    forget_pictures();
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

fn shown_as(view: StackView, count: usize, orientation: Orientation) -> StackView {
    match (view, orientation) {
        (_, Orientation::Left | Orientation::Right) => StackView::List,
        (StackView::Automatic, _) if count <= FAN_ITEMS => StackView::Fan,
        (StackView::Automatic, _) => StackView::Grid,
        (view, _) => view,
    }
}

fn grid_row() -> f32 {
    GRID_ICON + 12.0 + GRID_LABEL_LINES as f32 * BODY.line_height as f32
}

fn text_width(text: &str) -> f32 {
    measure_text_weight(
        text,
        BODY.size as f32,
        FontWeight::from(i32::from(BODY.weight)),
    )
}

fn label_lines(
    name: &str,
    width: f32,
    limit: Option<usize>,
    measure: impl Fn(&str) -> f32,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = name.trim();
    while !rest.is_empty() {
        if measure(rest) <= width {
            lines.push(rest.to_owned());
            break;
        }
        if limit == Some(lines.len() + 1) {
            lines.push(truncate_middle(rest, width, &measure));
            break;
        }
        let fits = rest
            .char_indices()
            .map(|(at, letter)| at + letter.len_utf8())
            .take_while(|end| measure(&rest[..*end]) <= width)
            .last()
            .unwrap_or_else(|| rest.chars().next().map_or(0, char::len_utf8));
        let end = match rest[..fits].rfind(' ') {
            Some(space) if space > 0 && !rest[fits..].starts_with(' ') => space,
            _ => fits,
        };
        lines.push(rest[..end].trim_end().to_owned());
        rest = rest[end..].trim_start();
    }
    lines
}

fn grid_columns(count: usize) -> usize {
    ((count as f32).sqrt().ceil() as usize).clamp(3, 6)
}

fn grid_height(opened: &Opened) -> f32 {
    let rows = opened
        .entries
        .len()
        .div_ceil(grid_columns(opened.entries.len()))
        .max(1);
    rows.min(GRID_VISIBLE_ROWS) as f32 * grid_row() + GRID_TITLE + GRID_FOOTER + 2.0 * GRID_PADDING
}

pub fn pile_icons(entries: &[PathBuf], size: f32) -> Vec<Bytes> {
    entries
        .iter()
        .filter_map(|path| icon_bytes(path, (size * 2.0) as u32))
        .take(PILE_TILTS.len())
        .map(Bytes::from)
        .collect()
}

pub fn pile(icons: &[Bytes], size: f32) -> Element {
    let side = size * PILE_SHARE;
    let inset = (size - side) / 2.0;
    let layer = |icon: &Bytes, tilt: f32| -> Element {
        rect()
            .position(Position::new_absolute().left(inset).top(inset))
            .width(Size::px(side))
            .height(Size::px(side))
            .rotate(tilt)
            .center()
            .child(fitted(icon.clone(), side))
            .into()
    };
    rect()
        .width(Size::px(size))
        .height(Size::px(size))
        .children(
            icons
                .iter()
                .zip(PILE_TILTS)
                .rev()
                .map(|(icon, tilt)| layer(icon, tilt)),
        )
        .into()
}

pub fn launcher(path: &Path) -> Option<DesktopApp> {
    path.extension()
        .filter(|extension| *extension == "desktop")
        .and_then(|_| DesktopApp::find(&path.file_stem()?.to_string_lossy()))
}

pub fn icon_bytes(path: &Path, pixels: u32) -> Option<Vec<u8>> {
    if let Some(app) = launcher(path) {
        return std::fs::read(app.icon()?).ok();
    }
    path.is_file()
        .then(|| thumbnail(path, pixels))
        .flatten()
        .or_else(|| {
            let folder = path.is_dir();
            folder
                .then(|| colored_folder("folder"))
                .flatten()
                .map(|svg| svg.to_vec())
                .or_else(|| std::fs::read(file_icon(path, folder)?).ok())
        })
}

#[derive(Clone)]
enum Picture {
    Document(Image),
    Data(Bytes),
    System(Symbol),
}

thread_local! {
    static PICTURES: RefCell<HashMap<PathBuf, (u32, Picture)>> = RefCell::default();
}

pub fn forget_pictures() {
    PICTURES.with_borrow_mut(HashMap::clear);
}

fn read_picture(path: &Path, pixels: u32) -> Picture {
    if let Some(document) = launcher(path).and_then(|app| app.icon_document()) {
        return Picture::Document(Image::contents_of_file(document));
    }
    match icon_bytes(path, pixels) {
        Some(bytes) => Picture::Data(bytes.into()),
        None if path.is_dir() => Picture::System(Symbol::Folder),
        None => Picture::System(Symbol::Document),
    }
}

fn picture(path: &Path, size: f32, ink: ctdesign::Rgba) -> Element {
    let pixels = (size * 2.0) as u32;
    let cached = PICTURES.with_borrow(|pictures| {
        pictures
            .get(path)
            .filter(|(read, _)| *read == pixels)
            .map(|(_, picture)| picture.clone())
    });
    let picture = cached.unwrap_or_else(|| {
        let read = read_picture(path, pixels);
        PICTURES
            .with_borrow_mut(|pictures| pictures.insert(path.to_owned(), (pixels, read.clone())));
        read
    });
    match picture {
        Picture::Document(image) => image.size(size).app_icon().into(),
        Picture::Data(bytes) => fitted(bytes, size).into(),
        Picture::System(symbol) => Image::system(symbol).size(size * 0.7).color(ink).into(),
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

#[derive(Clone, PartialEq)]
pub struct Placement {
    pub opened: Opened,
    pub anchor: i32,
    pub bottom: i32,
}

pub type Shown = RefCell<Option<(Placement, Vec<PopupId>)>>;

pub type Choose = Rc<dyn Fn(Option<PathBuf>)>;

enum Look {
    Name(String),
    OpenFolder,
    Grid(Opened),
}

struct Piece {
    spec: PopupSpec,
    look: Look,
    path: PathBuf,
}

pub fn backdrop(close: impl Fn() + 'static) -> Element {
    rect()
        .position(Position::new_absolute().left(0.0).top(0.0))
        .width(Size::fill())
        .height(Size::fill())
        .on_press(move |_| close())
        .into()
}

pub fn show(
    shown: &Shown,
    wanted: Option<Placement>,
    latest: State<Option<Opened>>,
    choose: Choose,
) {
    let popups = Popups::get();
    let mut shown = shown.borrow_mut();
    if let Some((current, ids)) = shown.as_mut()
        && let Some((wanted, moved)) = wanted
            .as_ref()
            .filter(|wanted| match wanted.opened.view {
                StackView::Fan => wanted.opened == current.opened,
                _ => wanted.opened.folder == current.opened.folder,
            })
            .map(|wanted| (wanted, pieces(wanted)))
            .filter(|(_, moved)| moved.len() == ids.len())
    {
        if wanted != current {
            for (id, piece) in ids.iter().zip(moved) {
                popups.reposition(*id, piece.spec);
            }
            *current = wanted.clone();
        }
        return;
    }
    for id in shown.take().into_iter().flat_map(|(_, ids)| ids) {
        popups.close(id);
    }
    let Some(wanted) = wanted else {
        return;
    };
    let ids = pieces(&wanted)
        .into_iter()
        .map(|piece| {
            let grid = matches!(piece.look, Look::Grid(_));
            let content = AppComponent::new(Content {
                look: piece.look,
                latest,
                path: piece.path,
                choose: choose.clone(),
                size: piece.spec.size,
                turn: piece.spec.turn,
            });
            match grid {
                true => popups.open_popover(
                    piece.spec,
                    content,
                    PopoverShape::Menu,
                    super::popover_metrics(PopoverShape::Menu),
                ),
                false => popups.open_capsule(piece.spec, content),
            }
        })
        .collect();
    *shown = Some((wanted, ids));
}

fn pieces(placement: &Placement) -> Vec<Piece> {
    match placement.opened.view {
        StackView::Fan => fan(placement),
        _ => vec![grid(placement)],
    }
}

fn placed_at([x, y, width, height]: [f32; 4]) -> PopupSpec {
    PopupSpec {
        anchor_rect: (x.round() as i32, y.round() as i32, 1, 1),
        anchor: PopupAnchor::TopLeft,
        gravity: PopupGravity::BottomRight,
        size: (width.round() as u32, height.round() as u32),
        constraint_adjustment: PopupConstraintAdjustment {
            slide_x: true,
            slide_y: true,
            ..PopupConstraintAdjustment::default()
        },
        ..PopupSpec::default()
    }
}

fn label_width(name: &str) -> f32 {
    let measured = measure_text_weight(
        name,
        BODY.size as f32,
        FontWeight::from(i32::from(BODY.weight)),
    );
    (measured + 2.0 * DOCK_LABEL_PADDING_X)
        .ceil()
        .min(FAN_LABEL_WIDTH)
}

fn fan_count(placement: &Placement) -> usize {
    let fitting = ((placement.bottom as f32 - FAN_GAP) / FAN_ROW) as usize;
    placement
        .opened
        .entries
        .len()
        .min(FAN_ITEMS)
        .min(fitting.saturating_sub(1))
}

fn fan_rows(placement: &Placement) -> impl Iterator<Item = (PathBuf, String, f32, f32, f32)> + '_ {
    let opened = &placement.opened;
    let open_folder = (opened.folder.clone(), tr!("open-in-fushi").to_owned());
    opened
        .entries
        .iter()
        .take(fan_count(placement))
        .map(|path| (path.clone(), name_of(path)))
        .chain([open_folder])
        .enumerate()
        .map(|(row, (path, name))| {
            let top = placement.bottom as f32 - FAN_GAP - (row + 1) as f32 * FAN_ROW;
            let tilt = (row as f32 + FAN_ARC_ROWS_BELOW) * FAN_ROW / FAN_ARC_RADIUS;
            let right =
                placement.anchor as f32 + FAN_ARC_RADIUS * (1.0 - tilt.cos()) + FAN_TILE / 2.0;
            (path, name, top, right, tilt.to_degrees())
        })
}

fn fan(placement: &Placement) -> Vec<Piece> {
    let height = BODY.line_height as f32 + 2.0 * DOCK_LABEL_PADDING_Y;
    let open_row = fan_count(placement);
    fan_rows(placement)
        .enumerate()
        .flat_map(|(row, (path, name, top, right, tilt))| {
            let width = label_width(&name);
            let label_left = right - FAN_TILE - FAN_LABEL_GAP - width;
            let label = Piece {
                spec: PopupSpec {
                    turn: tilt,
                    ..placed_at([label_left, top + (FAN_ROW - height) / 2.0, width, height])
                },
                look: Look::Name(name),
                path: path.clone(),
            };
            let open_folder = (row == open_row).then(|| Piece {
                spec: PopupSpec {
                    turn: tilt,
                    ..placed_at([
                        right - (FAN_TILE + FAN_ICON) / 2.0,
                        top + (FAN_ROW - FAN_ICON) / 2.0,
                        FAN_ICON,
                        FAN_ICON,
                    ])
                },
                look: Look::OpenFolder,
                path,
            });
            std::iter::once(label).chain(open_folder)
        })
        .collect()
}

pub fn icons(placement: &Placement, choose: Choose) -> Vec<Element> {
    if placement.opened.view != StackView::Fan {
        return Vec::new();
    }
    let ink = shell_palette(&resolved()).text;
    fan_rows(placement)
        .take(fan_count(placement))
        .map(|(path, _, top, right, tilt)| {
            let choose = choose.clone();
            rect()
                .position(
                    Position::new_absolute()
                        .left(right - FAN_TILE)
                        .top(top + (FAN_ROW - FAN_TILE) / 2.0),
                )
                .width(Size::px(FAN_TILE))
                .height(Size::px(FAN_TILE))
                .rotate(tilt)
                .center()
                .child(picture(&path, FAN_TILE, ink))
                .on_press(move |_| choose(Some(path.clone())))
                .into()
        })
        .collect()
}

fn grid(placement: &Placement) -> Piece {
    let opened = &placement.opened;
    let width = grid_columns(opened.entries.len()) as f32 * GRID_CELL + 2.0 * GRID_PADDING;
    let height = grid_height(opened) + POPOVER.arrow_height;
    Piece {
        spec: PopupSpec {
            anchor_rect: (
                placement.anchor - 1,
                placement.bottom - GRID_GAP as i32,
                2,
                1,
            ),
            anchor: PopupAnchor::Top,
            gravity: PopupGravity::Top,
            size: (width.ceil() as u32, height.ceil() as u32),
            constraint_adjustment: PopupConstraintAdjustment {
                slide_x: true,
                ..PopupConstraintAdjustment::default()
            },
            ..PopupSpec::default()
        },
        look: Look::Grid(opened.clone()),
        path: opened.folder.clone(),
    }
}

struct Content {
    look: Look,
    latest: State<Option<Opened>>,
    path: PathBuf,
    choose: Choose,
    size: (u32, u32),
    turn: f32,
}

impl App for Content {
    fn render(&self) -> impl IntoElement {
        let palette = over_glass(popover_palette(&resolved()));
        let ink = palette.fg;
        let hovered = use_state(|| None::<usize>);
        let inside = use_state(Vec::<Opened>::new);
        use_made(forget_pictures).read();
        let (choose, path) = (self.choose.clone(), self.path.clone());
        let shown: Element = match &self.look {
            Look::Name(name) => text(name.clone(), BODY, ink).into(),
            Look::OpenFolder => Image::system(Symbol::ArrowshapeTurnUpRightFill)
                .size(FAN_ICON * FAN_ARROW_SHARE)
                .color(ink)
                .into(),
            Look::Grid(opened) => {
                let opened = use_hook(|| Rc::new(RefCell::new(opened.clone())));
                if let Some(latest) = self.latest.read().as_ref()
                    && latest.folder == self.path
                {
                    opened.replace(latest.clone());
                }
                let opened = opened.borrow();
                return grid_view(&opened, ink, hovered, inside, self.choose.clone());
            }
        };
        rect()
            .expanded()
            .center()
            .on_press(move |_| choose(Some(path.clone())))
            .child(
                rect()
                    .width(Size::px(self.size.0 as f32))
                    .height(Size::px(self.size.1 as f32))
                    .rotate(self.turn)
                    .background(color(palette.bg))
                    .center()
                    .child(shown),
            )
            .into()
    }
}

fn grid_view(
    opened: &Opened,
    ink: ctdesign::Rgba,
    hovered: State<Option<usize>>,
    inside: State<Vec<Opened>>,
    choose: Choose,
) -> Element {
    let columns = grid_columns(opened.entries.len());
    let shown_rows = opened
        .entries
        .len()
        .div_ceil(columns)
        .clamp(1, GRID_VISIBLE_ROWS);
    let opened = &inside.read().last().cloned().unwrap_or(opened.clone());
    let over_ink = |channel: f32| {
        channel * GRID_HOVER_SHARE_OF_INK + (1.0 - channel) * (1.0 - GRID_HOVER_SHARE_OF_INK)
    };
    let highlight = ctdesign::Rgba {
        r: over_ink(ink.r),
        g: over_ink(ink.g),
        b: over_ink(ink.b),
        a: 1.0,
    };
    let cells = opened.entries.iter().enumerate().map(|(index, path)| {
        let (choose, chosen) = (choose.clone(), path.clone());
        let (mut hovered, mut inside) = (hovered, inside);
        let (sort, view) = (opened.sort, opened.view);
        let over = *hovered.read() == Some(index);
        let limit = (!over).then_some(GRID_LABEL_LINES);
        let lines = label_lines(&name_of(path), GRID_CELL - 8.0, limit, text_width);
        rect()
            .width(Size::px(GRID_CELL))
            .height(Size::px(grid_row()))
            .cross_align(Alignment::Center)
            .spacing(4.0)
            .on_pointer_enter(move |_| hovered.set(Some(index)))
            .on_pointer_leave(move |_| {
                if *hovered.peek() == Some(index) {
                    hovered.set(None)
                }
            })
            .on_press(
                move |_| match chosen.is_dir() && launcher(&chosen).is_none() {
                    true => {
                        hovered.set(None);
                        inside.write().push(Opened {
                            entries: entries(&chosen, sort),
                            folder: chosen.clone(),
                            sort,
                            view,
                        });
                    }
                    false => choose(Some(chosen.clone())),
                },
            )
            .child(
                rect()
                    .width(Size::px(GRID_ICON))
                    .height(Size::px(GRID_ICON))
                    .center()
                    .child(picture(path, GRID_ICON, ink)),
            )
            .child(
                rect()
                    .position(Position::new_absolute().left(0.0).top(GRID_ICON + 4.0))
                    .width(Size::px(GRID_CELL))
                    .layer(Layer::Relative(i16::from(over)))
                    .cross_align(Alignment::Center)
                    .child(
                        rect()
                            .padding((0.0, 4.0))
                            .corner_radius(GRID_HOVER_RADIUS)
                            .background(color(match over {
                                true => highlight,
                                false => ctdesign::Rgba::TRANSPARENT,
                            }))
                            .cross_align(Alignment::Center)
                            .children(lines.into_iter().map(|line| text(line, BODY, ink))),
                    ),
            )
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
    let visible = shown_rows as f32 * grid_row();
    let scrolls = rows.len() > shown_rows;
    let all_rows = rect().width(Size::fill()).children(rows);
    let cells_area: Element = match scrolls {
        true => ScrollView::new().child(all_rows).into(),
        false => all_rows.into(),
    };
    let folder = opened.folder.clone();
    rect()
        .expanded()
        .padding(Gaps::new(
            GRID_PADDING,
            GRID_PADDING,
            GRID_PADDING + POPOVER.arrow_height,
            GRID_PADDING,
        ))
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(GRID_TITLE))
                .center()
                .child(text(name_of(&opened.folder), BODY, ink))
                .maybe_child((!inside.read().is_empty()).then(|| {
                    let mut inside = inside;
                    rect()
                        .position(Position::new_absolute().left(0.0).top(0.0))
                        .width(Size::px(GRID_TITLE))
                        .height(Size::px(GRID_TITLE))
                        .center()
                        .on_press(move |_| {
                            inside.write().pop();
                        })
                        .child(
                            Image::system(Symbol::ChevronLeft)
                                .size(GRID_BACK)
                                .color(ink),
                        )
                })),
        )
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(visible))
                .child(cells_area),
        )
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(GRID_FOOTER))
                .main_align(Alignment::End)
                .cross_align(Alignment::End)
                .on_press(move |_| choose(Some(folder.clone())))
                .child(
                    rect()
                        .direction(Direction::Horizontal)
                        .cross_align(Alignment::Center)
                        .spacing(6.0)
                        .child(text(tr!("open-in-fushi"), BODY, ink))
                        .child(
                            Image::system(Symbol::ArrowshapeTurnUpRightFill)
                                .size(GRID_BACK)
                                .color(ink),
                        ),
                ),
        )
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eight_per_letter(text: &str) -> f32 {
        text.chars().count() as f32 * 8.0
    }

    #[test]
    fn a_grid_name_wraps_at_a_space_and_keeps_two_lines_cut_in_the_middle() {
        assert_eq!(
            label_lines("Notas.txt", 88.0, Some(2), eight_per_letter),
            ["Notas.txt"]
        );
        assert_eq!(
            label_lines("Documento 6.pdf", 88.0, Some(2), eight_per_letter),
            ["Documento", "6.pdf"]
        );
        assert_eq!(
            label_lines(
                "Informe trimestral de ventas 2026.pdf",
                88.0,
                Some(2),
                eight_per_letter
            ),
            ["Informe", "trime…6.pdf"]
        );
        assert_eq!(
            label_lines(
                "Informe trimestral de ventas 2026.pdf",
                88.0,
                None,
                eight_per_letter
            ),
            ["Informe", "trimestral", "de ventas", "2026.pdf"]
        );
    }
}
