use std::path::{Path, PathBuf};

use bk::prelude::{Palette, ScrollPosition, ScrollView};
use bk::symbol::Image;
use bk::theme::color;
use ctdesign::{BODY, CALLOUT, HEADLINE, SUBHEADLINE, TITLE_2, TITLE_3};
use freya_core::prelude::*;
use malaysia_design::{
    SPOTLIGHT_APPS_CELL_HEIGHT as CELL_HEIGHT, SPOTLIGHT_CHIP_HEIGHT as CHIP,
    SPOTLIGHT_DIVIDER_INSET as INSET, SPOTLIGHT_FILES_COLUMNS as COLUMNS,
    SPOTLIGHT_QUICK_LOOK_HEIGHT as LOOK_HEIGHT, SPOTLIGHT_QUICK_LOOK_WIDTH as LOOK_WIDTH,
    SPOTLIGHT_ROW_RADIUS as RADIUS, SPOTLIGHT_WIDTH,
};
use torin::prelude::{Alignment, Content, Direction, Gaps, Size};

use super::hits::{self, Hit, name};
use super::rank::History;
use super::scope::FileKind;
use crate::localize::tr;

const RECENTS_KEPT: usize = 20;
const THUMBNAIL: f32 = (SPOTLIGHT_WIDTH - 2.0 * INSET) / COLUMNS as f32 - INSET / 2.0;

type Label = fn() -> &'static str;

pub const FILTERS: [(FileKind, Label); 4] = [
    (FileKind::Document, || tr!("kind-documents")),
    (FileKind::Pdf, || tr!("kind-pdf")),
    (FileKind::Image, || tr!("kind-images")),
    (FileKind::Folder, || tr!("kind-folders")),
];

pub fn recent_files(opened_by: Option<&str>, after: &str) -> Vec<PathBuf> {
    let text = ctappearance::xdg::data_home()
        .and_then(|home| std::fs::read_to_string(home.join("recently-used.xbel")).ok())
        .unwrap_or_default();
    used_after(&text, opened_by, after)
        .into_iter()
        .filter(|path| match opened_by {
            None => path.is_file(),
            Some("fushi") => path.is_dir(),
            Some(_) => path.exists(),
        })
        .take(RECENTS_KEPT)
        .collect()
}

fn used_after(xbel: &str, opened_by: Option<&str>, after: &str) -> Vec<PathBuf> {
    let attribute = |tag: &str, key: &str| {
        let start = tag.find(&format!("{key}=\""))? + key.len() + 2;
        tag[start..].split('"').next().map(str::to_owned)
    };
    let mut marks: Vec<(String, PathBuf)> = xbel
        .split("<bookmark ")
        .skip(1)
        .filter(|bookmark| opened_by.is_none_or(|program| opened_with(bookmark, program)))
        .filter_map(|tag| {
            let tag = tag.split('>').next()?;
            let path = ctappearance::file_path(&attribute(tag, "href")?)?;
            Some((attribute(tag, "modified").unwrap_or_default(), path))
        })
        .filter(|(modified, _)| after.is_empty() || modified.as_str() > after)
        .collect();
    marks.sort_by(|a, b| b.0.cmp(&a.0));
    marks.into_iter().map(|(_, path)| path).collect()
}

fn opened_with(bookmark: &str, program: &str) -> bool {
    bookmark.split(" exec=\"").skip(1).any(|exec| {
        exec.split('"')
            .next()
            .unwrap_or_default()
            .replace("&apos;", "'")
            .trim_start_matches('\'')
            .split_whitespace()
            .next()
            .and_then(|command| Path::new(command).file_name())
            .is_some_and(|name| name == program)
    })
}

pub fn suggested_files(history: &History) -> Vec<PathBuf> {
    history
        .recent()
        .filter_map(|key| key.strip_prefix("file:"))
        .map(PathBuf::from)
        .filter(|path| path.exists())
        .take(COLUMNS)
        .collect()
}

pub fn wanted(path: &Path, filter: &str, kind: Option<FileKind>) -> bool {
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let kind_fits = kind.is_none_or(|kind| match kind {
        FileKind::Folder => path.is_dir(),
        kind => kind.extensions().contains(&extension.as_str()),
    });
    kind_fits
        && bk::views::search::fold(&name(path)).contains(&bk::views::search::fold(filter.trim()))
}

pub fn chip(label: &str, on: bool, on_press: impl FnMut(Event<PressEventData>) + 'static) -> Rect {
    let palette = Palette::current();
    let (fill, ink) = match on {
        true => (palette.accent, palette.on_accent),
        false => (palette.system_fill, palette.secondary_label),
    };
    rect()
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(label.to_owned())
        .height(Size::px(CHIP))
        .padding(Gaps::new_symmetric(0.0, CHIP / 3.0))
        .corner_radius(CHIP / 2.0)
        .background(color(fill))
        .center()
        .on_press(on_press)
        .child(bk::style::text(label.to_owned(), SUBHEADLINE, ink))
}

fn heading(title: &str) -> Rect {
    let palette = Palette::current();
    rect()
        .width(Size::fill())
        .padding(Gaps::new(INSET / 2.0, INSET, INSET / 4.0, INSET))
        .child(bk::style::text(title.to_owned(), HEADLINE, palette.label))
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(1.0))
                .background(color(palette.separator)),
        )
}

#[derive(PartialEq)]
pub struct FilesView {
    pub suggested: Vec<PathBuf>,
    pub recents: Vec<PathBuf>,
    pub selected: Option<usize>,
    pub kind: State<Option<FileKind>>,
    pub on_open: Callback<PathBuf, ()>,
}

impl Component for FilesView {
    fn render(&self) -> impl IntoElement {
        let mut kind = self.kind;
        let chosen = *kind.read();
        let chips = FILTERS.iter().map(|(filter, label)| {
            let (filter, on) = (*filter, chosen == Some(*filter));
            chip(label(), on, move |_| kind.set((!on).then_some(filter)))
                .width(Size::flex(1.0))
                .into_element()
        });
        let grid = |start: usize, paths: &[PathBuf]| -> Vec<Element> {
            paths
                .chunks(COLUMNS)
                .enumerate()
                .map(|(row, chunk)| {
                    rect()
                        .direction(Direction::Horizontal)
                        .spacing(INSET / 2.0)
                        .children(chunk.iter().enumerate().map(|(column, path)| {
                            FileCell {
                                path: path.clone(),
                                selected: self.selected == Some(start + row * COLUMNS + column),
                                on_open: self.on_open.clone(),
                            }
                            .into_element()
                        }))
                        .into_element()
                })
                .collect()
        };
        rect()
            .width(Size::fill())
            .height(Size::fill())
            .child(
                rect()
                    .direction(Direction::Horizontal)
                    .content(Content::flex())
                    .spacing(INSET / 2.0)
                    .padding(Gaps::new_symmetric(INSET / 2.0, INSET))
                    .children(chips),
            )
            .child(
                ScrollView::new().child(
                    rect()
                        .a11y_role(AccessibilityRole::Grid)
                        .width(Size::fill())
                        .maybe_child(
                            (!self.suggested.is_empty()).then(|| heading(tr!("suggestions"))),
                        )
                        .child(
                            rect()
                                .padding(Gaps::new_symmetric(0.0, INSET))
                                .children(grid(0, &self.suggested)),
                        )
                        .child(heading(tr!("recents")))
                        .child(
                            rect()
                                .padding(Gaps::new_symmetric(0.0, INSET))
                                .children(grid(self.suggested.len(), &self.recents)),
                        ),
                ),
            )
    }
}

#[derive(PartialEq)]
struct FileCell {
    path: PathBuf,
    selected: bool,
    on_open: Callback<PathBuf, ()>,
}

impl Component for FileCell {
    fn render(&self) -> impl IntoElement {
        let palette = Palette::current();
        let picture = use_hook(|| picture(&self.path, THUMBNAIL));
        let (on_open, opened) = (self.on_open.clone(), self.path.clone());
        rect()
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(name(&self.path))
            .width(Size::px(THUMBNAIL))
            .height(Size::px(
                THUMBNAIL + CELL_HEIGHT - THUMBNAIL.min(CELL_HEIGHT) + INSET,
            ))
            .corner_radius(RADIUS)
            .background(color(match self.selected {
                true => palette.system_fill,
                false => ctdesign::Rgba::TRANSPARENT,
            }))
            .cross_align(Alignment::Center)
            .on_press(move |_| on_open.call(opened.clone()))
            .child(
                rect()
                    .width(Size::px(THUMBNAIL))
                    .height(Size::px(THUMBNAIL))
                    .center()
                    .child(picture),
            )
            .child(
                label()
                    .text(name(&self.path))
                    .max_lines(2)
                    .text_overflow(TextOverflow::Ellipsis)
                    .text_align(TextAlign::Center)
                    .font_size(CALLOUT.size as f32)
                    .color(color(palette.label))
                    .width(Size::fill()),
            )
    }

    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.path.display().to_string())
    }
}

pub fn thumbnail(path: &Path, pixels: u32) -> Option<Vec<u8>> {
    let modified = std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs()
        .to_string();
    let uri = ctappearance::file_uri(path);
    let cache = ctappearance::xdg::cache_home()?;
    simple::thumbnailing::cache::candidates(&cache, &uri, pixels)
        .into_iter()
        .find_map(|file| {
            let png = std::fs::read(file).ok()?;
            simple::thumbnailing::cache::is_current(&png, &uri, &modified).then_some(png)
        })
}

pub fn picture(path: &Path, size: f32) -> Element {
    match thumbnail(path, (size * 2.0) as u32) {
        Some(png) => Image::data(png).size(size).into(),
        None => hits::icon(
            &hits::Target::File {
                path: path.to_path_buf(),
                folder: path.is_dir(),
            },
            hits::file_icon(path, path.is_dir()).as_ref(),
            size * 0.8,
        ),
    }
}

pub const HEADING: f32 = INSET * 0.75 + HEADLINE.line_height as f32 + 1.0;

pub fn headings_through(listed: &[Hit], index: usize) -> usize {
    listed
        .iter()
        .take(index + 1)
        .enumerate()
        .filter(|(at, hit)| *at == 0 || listed[at - 1].subtitle != hit.subtitle)
        .count()
}

pub fn actions(
    listed: &[Hit],
    row: impl Fn(usize, &Hit) -> Element,
    scroll: State<ScrollPosition>,
) -> Rect {
    let palette = Palette::current();
    if listed.is_empty() {
        return rect()
            .width(Size::fill())
            .height(Size::fill())
            .center()
            .child(bk::style::text(
                tr!("no-actions"),
                BODY,
                palette.secondary_label,
            ));
    }
    let rows = listed.iter().enumerate().flat_map(|(index, hit)| {
        let starts_group = index == 0 || listed[index - 1].subtitle != hit.subtitle;
        let heading = starts_group.then(|| heading(&hit.subtitle).into_element());
        heading.into_iter().chain([row(index, hit)])
    });
    rect()
        .a11y_role(AccessibilityRole::List)
        .width(Size::fill())
        .height(Size::fill())
        .child(ScrollView::new().scroll_position(scroll).children(rows))
}

pub fn clipboard(on_answer: impl FnMut(Event<PressEventData>) + Clone + 'static) -> Rect {
    let palette = Palette::current();
    let button = |label: &str, fill: ctdesign::Rgba, ink: ctdesign::Rgba| {
        rect()
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(label.to_owned())
            .padding(Gaps::new_symmetric(INSET / 4.0, INSET))
            .corner_radius(RADIUS / 2.0)
            .background(color(fill))
            .on_press(on_answer.clone())
            .child(bk::style::text(label.to_owned(), BODY, ink))
    };
    rect()
        .width(Size::fill())
        .height(Size::fill())
        .padding(Gaps::new_all(INSET * 2.0))
        .center()
        .spacing(INSET / 2.0)
        .child(bk::style::text(
            tr!("clipboard-title"),
            TITLE_3,
            palette.label,
        ))
        .child(
            label()
                .text(tr!("clipboard-explain"))
                .text_align(TextAlign::Center)
                .font_size(BODY.size as f32)
                .color(color(palette.secondary_label))
                .width(Size::fill()),
        )
        .child(
            rect()
                .direction(Direction::Horizontal)
                .spacing(INSET / 2.0)
                .child(button(tr!("not-now"), palette.accent, palette.on_accent)),
        )
}

fn size_label(bytes: u64) -> String {
    match bytes {
        bytes if bytes >= 1_000_000_000 => format!("{:.1} GB", bytes as f64 / 1e9),
        bytes if bytes >= 1_000_000 => format!("{:.1} MB", bytes as f64 / 1e6),
        bytes if bytes >= 1_000 => format!("{:.0} KB", bytes as f64 / 1e3),
        bytes => tr!("bytes", count = bytes),
    }
}

pub fn quick_look(
    path: &Path,
    fill: ctdesign::Rgba,
    on_close: impl FnMut(Event<PressEventData>) + 'static,
) -> Rect {
    let palette = Palette::current();
    let metadata = std::fs::metadata(path).ok();
    let kind = match path.is_dir() {
        true => tr!("folder").to_owned(),
        false => path
            .extension()
            .map(|extension| {
                tr!(
                    "kind-document",
                    kind = extension.to_string_lossy().to_uppercase()
                )
            })
            .unwrap_or_else(|| tr!("document").to_owned()),
    };
    let size = metadata.as_ref().map(|metadata| size_label(metadata.len()));
    let modified = metadata
        .as_ref()
        .and_then(|metadata| metadata.modified().ok())
        .and_then(|modified| std::time::SystemTime::now().duration_since(modified).ok())
        .map(|age| hits::ago(age.as_secs()));
    let line = |text: String| bk::style::text(text, BODY, palette.secondary_label);
    rect()
        .a11y_role(AccessibilityRole::Dialog)
        .a11y_alt(name(path))
        .width(Size::px(LOOK_WIDTH))
        .height(Size::px(LOOK_HEIGHT))
        .corner_radius(RADIUS + INSET / 4.0)
        .background(color(fill))
        .shadow(Shadow::new().blur(INSET * 2.0).color(color(palette.scrim)))
        .padding(Gaps::new_all(INSET))
        .child(
            rect()
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(tr!("close"))
                .on_press(on_close)
                .child(
                    Image::system(bk::symbol::Symbol::XMark)
                        .size(INSET / 1.5)
                        .color(palette.secondary_label),
                ),
        )
        .child(
            rect()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .direction(Direction::Horizontal)
                .cross_align(Alignment::Center)
                .spacing(INSET)
                .child(picture(path, LOOK_HEIGHT - 3.0 * INSET))
                .child(
                    rect()
                        .width(Size::flex(1.0))
                        .spacing(INSET / 4.0)
                        .child(bk::style::text(name(path), TITLE_2, palette.label))
                        .child(line(kind))
                        .maybe_child(size.map(line))
                        .maybe_child(modified.map(line)),
                ),
        )
        .content(Content::flex())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bookmark_is_opened_with_the_program_its_application_execs_whatever_its_path_or_quotes() {
        let bookmark = r#"href="file:///a.txt" modified="x">
  <info><metadata><bookmark:applications>
    <bookmark:application name="Text Editor" exec="&apos;/usr/bin/gnome-text-editor %u&apos;" count="1"/>
    <bookmark:application name="foot" exec="foot" count="1"/>"#;
        assert!(opened_with(bookmark, "gnome-text-editor"));
        assert!(opened_with(bookmark, "foot"));
        assert!(!opened_with(bookmark, "gedit"));
    }

    #[test]
    fn recently_used_files_come_newest_first_and_only_after_a_clear() {
        let xbel = r#"<?xml version="1.0"?>
<xbel version="1.0">
  <bookmark href="file:///home/ana/Informe%20anual.pdf" added="2026-12-01T10:00:00Z" modified="2026-12-01T10:00:00.5Z" visited="2026-12-01T10:00:00Z"></bookmark>
  <bookmark href="file:///home/ana/notas.txt" added="2026-12-03T09:00:00Z" modified="2026-12-03T09:00:00Z" visited="2026-12-03T09:00:00Z"/>
  <bookmark href="https://example.org/" added="2026-12-04T10:00:00Z" modified="2026-12-04T10:00:00Z" visited="2026-12-04T10:00:00Z"/>
</xbel>"#;
        let notes = PathBuf::from("/home/ana/notas.txt");
        let report = PathBuf::from("/home/ana/Informe anual.pdf");
        assert_eq!(used_after(xbel, None, ""), [notes.clone(), report]);
        assert_eq!(used_after(xbel, None, "2026-12-02T00:00:00Z"), [notes]);
    }
}
