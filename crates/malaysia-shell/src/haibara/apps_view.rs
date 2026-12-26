use bk::drag::{DragPayload, use_drag_source};
use bk::prelude::{Palette, ScrollView, use_scroll_controller};
use bk::symbol::Image;
use bk::theme::color;
use ctdesign::{CALLOUT, HEADLINE, TITLE_2};
use freya_core::prelude::*;
use malaysia_design::{
    HAIBARA_APP_ICON as ROW_ICON, HAIBARA_APPS_CELL_HEIGHT as CELL_HEIGHT, HAIBARA_APPS_COLUMNS,
    HAIBARA_APPS_ICON as ICON, HAIBARA_APPS_WIDTH, HAIBARA_CHIP_HEIGHT as CHIP,
    HAIBARA_DIVIDER_INSET as INSET, HAIBARA_FILES_COLUMNS, HAIBARA_ROW_HEIGHT as ROW,
    HAIBARA_ROW_INSET as ROW_INSET, HAIBARA_ROW_RADIUS as RADIUS,
    HAIBARA_TITLE_INSET as TITLE_INSET, HAIBARA_WIDTH as WIDTH,
};
use torin::prelude::{Alignment, Direction, Gaps, Size};

use super::rank::History;
use super::views::chip;
use crate::apps::{App as DesktopApp, FUSHI, SETTINGS, generic_icon};
use crate::localize::tr;

type Label = fn() -> &'static str;

const CATEGORIES: &[(Label, &[&str])] = &[
    (|| tr!("productivity"), &["Office"]),
    (|| tr!("utilities"), &["Utility", "System", "Settings"]),
    (
        || tr!("social"),
        &["Network", "Chat", "InstantMessaging", "Email"],
    ),
    (|| tr!("creativity"), &["Graphics"]),
    (|| tr!("games"), &["Game"]),
    (
        || tr!("information"),
        &["Education", "Science", "Documentation"],
    ),
    (|| tr!("entertainment"), &["AudioVideo", "Audio", "Video"]),
    (|| tr!("developer"), &["Development"]),
];
const OWN: &str = "org.malaysia.";
const OTHER: usize = 2;

pub type Sections = [usize; 3];

fn in_other(id: &str) -> bool {
    id.starts_with(OWN) && ![FUSHI, SETTINGS].contains(&id)
}

fn in_category(app: &DesktopApp, category: Option<usize>) -> bool {
    category.is_none_or(|index| {
        CATEGORIES[index]
            .1
            .iter()
            .any(|wanted| app.entry.categories.iter().any(|has| has == wanted))
    })
}

pub fn columns(list: bool) -> usize {
    match list {
        true => HAIBARA_FILES_COLUMNS,
        false => HAIBARA_APPS_COLUMNS,
    }
}

fn across(section: usize, list: bool) -> usize {
    match list && section > 0 {
        true => 1,
        false => columns(list),
    }
}

fn section_of(at: usize, sections: &Sections) -> (usize, usize) {
    let mut start = 0;
    for (section, count) in sections.iter().enumerate() {
        if at < start + count {
            return (section, start);
        }
        start += count;
    }
    (0, 0)
}

pub fn stepped(at: usize, key: NamedKey, sections: &Sections, list: bool) -> usize {
    let count: usize = sections.iter().sum();
    let (section, start) = section_of(at, sections);
    let (width, end) = (across(section, list), start + sections[section]);
    let (row, column) = ((at - start) / width, (at - start) % width);
    match key {
        NamedKey::ArrowDown if start + (row + 1) * width < end => (at + width).min(end - 1),
        NamedKey::ArrowDown if end < count => {
            let (below, _) = section_of(end, sections);
            end + column.min(across(below, list).min(sections[below]) - 1)
        }
        NamedKey::ArrowUp if row > 0 => at - width,
        NamedKey::ArrowUp if start > 0 => {
            let (above, first) = section_of(start - 1, sections);
            let width = across(above, list);
            let last_row = (sections[above] - 1) / width;
            (first + last_row * width + column.min(width - 1)).min(start - 1)
        }
        NamedKey::Tab => (at + 1).min(count.saturating_sub(1)),
        _ => at,
    }
}

fn row_height(section: usize, list: bool) -> f32 {
    match list && section > 0 {
        true => ROW,
        false => CELL_HEIGHT,
    }
}

fn above(section: usize, start: usize) -> f32 {
    let divider = match start {
        0 => 0.0,
        _ => INSET + 1.0,
    };
    let heading = match section {
        OTHER => CHIP,
        _ => 0.0,
    };
    divider + heading
}

fn span(at: usize, sections: &Sections, list: bool) -> (f32, f32) {
    let (chosen, first) = section_of(at, sections);
    let (mut top, mut start) = (0.0, 0);
    for section in (0..chosen).filter(|section| sections[*section] > 0) {
        let rows = sections[section].div_ceil(across(section, list));
        top += above(section, start) + rows as f32 * row_height(section, list);
        start += sections[section];
    }
    let row = (at - first) / across(chosen, list);
    let height = row_height(chosen, list);
    top += above(chosen, first) + row as f32 * height;
    (top, top + height)
}

pub fn arranged(
    apps: &[DesktopApp],
    filter: &str,
    category: Option<usize>,
    history: &History,
    columns: usize,
) -> (Vec<DesktopApp>, Sections) {
    let filter = bk::views::search::fold(filter.trim());
    let wanted = |app: &&DesktopApp| {
        in_category(app, category) && bk::views::search::fold(&app.name).contains(&filter)
    };
    let mut shown: Vec<DesktopApp> = history
        .recent()
        .filter_map(|key| key.strip_prefix("app:"))
        .filter_map(|id| apps.iter().find(|app| app.id == id))
        .filter(wanted)
        .take(columns)
        .cloned()
        .collect();
    let recents = shown.len();
    let (own, others): (Vec<&DesktopApp>, Vec<&DesktopApp>) = apps
        .iter()
        .filter(wanted)
        .partition(|app| category.is_none() && in_other(&app.id));
    let sections = [recents, others.len(), own.len()];
    shown.extend(others.into_iter().chain(own).cloned());
    (shown, sections)
}

#[derive(PartialEq)]
pub struct AppsView {
    pub apps: Vec<DesktopApp>,
    pub sections: Sections,
    pub selected: Option<usize>,
    pub category: State<Option<usize>>,
    pub present: Vec<bool>,
    pub list: bool,
    pub on_open: Callback<DesktopApp, ()>,
}

impl Component for AppsView {
    fn render(&self) -> impl IntoElement {
        let palette = Palette::current();
        let controller = use_scroll_controller();
        use_side_effect_with_deps(
            &(self.selected, self.sections, self.list),
            move |(selected, sections, list)| {
                if let Some(at) = selected {
                    let (top, bottom) = span(*at, sections, *list);
                    controller.reveal_y(top, bottom);
                }
            },
        );
        let mut category = self.category;
        let chosen = *category.read();
        let chips = CATEGORIES
            .iter()
            .enumerate()
            .filter(|(index, _)| self.present[*index])
            .map(|(index, (label, _))| {
                let on = chosen == Some(index);
                chip(label(), on, move |_| category.set((!on).then_some(index))).into_element()
            });
        let columns = columns(self.list);
        let window = match self.list {
            true => WIDTH,
            false => HAIBARA_APPS_WIDTH,
        };
        let cell_width = (window - 2.0 * INSET) / columns as f32;
        let cell = |index: usize, app: &DesktopApp, width: Option<f32>| {
            Cell {
                app: app.clone(),
                selected: self.selected == Some(index),
                width,
                on_open: self.on_open.clone(),
            }
            .into_element()
        };
        let grid_rows = |start: usize, apps: &[DesktopApp]| -> Vec<Element> {
            apps.chunks(columns)
                .enumerate()
                .map(|(row, chunk)| {
                    rect()
                        .direction(Direction::Horizontal)
                        .children(chunk.iter().enumerate().map(|(column, app)| {
                            cell(start + row * columns + column, app, Some(cell_width))
                        }))
                        .into_element()
                })
                .collect()
        };
        let grid = |start: usize, apps: &[DesktopApp]| {
            rect()
                .a11y_role(AccessibilityRole::Grid)
                .padding(Gaps::new_symmetric(0.0, INSET))
                .children(grid_rows(start, apps))
                .into_element()
        };
        let rows = |start: usize, apps: &[DesktopApp]| {
            rect()
                .a11y_role(AccessibilityRole::List)
                .width(Size::fill())
                .children(
                    apps.iter()
                        .enumerate()
                        .map(|(index, app)| cell(start + index, app, None)),
                )
                .into_element()
        };
        let divider = || {
            rect()
                .width(Size::fill())
                .padding(Gaps::new_symmetric(INSET / 2.0, INSET))
                .child(
                    rect()
                        .width(Size::fill())
                        .height(Size::px(1.0))
                        .background(color(palette.separator)),
                )
                .into_element()
        };
        let heading = || {
            rect()
                .height(Size::px(CHIP))
                .padding(Gaps::new_symmetric(0.0, INSET))
                .child(bk::style::text(tr!("other"), HEADLINE, palette.label))
                .into_element()
        };
        let mut contents = Vec::new();
        let mut start = 0;
        for (section, &count) in self.sections.iter().enumerate() {
            if count == 0 {
                continue;
            }
            if start > 0 {
                contents.push(divider());
            }
            if section == OTHER {
                contents.push(heading());
            }
            let apps = &self.apps[start..start + count];
            contents.push(match self.list && section > 0 {
                true => rows(start, apps),
                false => grid(start, apps),
            });
            start += count;
        }
        rect()
            .width(Size::fill())
            .height(Size::fill())
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(CHIP + INSET))
                    .child(
                        ScrollView::new()
                            .direction(Direction::Horizontal)
                            .scroll_bar(false)
                            .child(
                                rect()
                                    .direction(Direction::Horizontal)
                                    .spacing(INSET / 2.5)
                                    .padding(Gaps::new_symmetric(INSET / 2.0, INSET))
                                    .children(chips),
                            ),
                    ),
            )
            .child(
                ScrollView::new()
                    .controller(controller)
                    .top_line(true)
                    .children(contents),
            )
    }
}

pub fn present(apps: &[DesktopApp]) -> Vec<bool> {
    (0..CATEGORIES.len())
        .map(|index| apps.iter().any(|app| in_category(app, Some(index))))
        .collect()
}

#[derive(PartialEq)]
struct Cell {
    app: DesktopApp,
    selected: bool,
    width: Option<f32>,
    on_open: Callback<DesktopApp, ()>,
}

impl Component for Cell {
    fn render(&self) -> impl IntoElement {
        let palette = Palette::current();
        let icon = use_hook(|| self.app.picture());
        let (on_open, opened) = (self.on_open.clone(), self.app.clone());
        let entry = self.app.entry.path.clone();
        let side = match self.width {
            Some(_) => ICON,
            None => ROW_ICON,
        };
        let picture = rect()
            .width(Size::px(side))
            .height(Size::px(side))
            .center()
            .maybe_child(icon.map(|path| Image::contents_of_file(path).size(side).app_icon()));
        let plate = rect()
            .height(Size::fill())
            .corner_radius(RADIUS)
            .background(color(match self.selected {
                true => palette.system_fill,
                false => ctdesign::Rgba::TRANSPARENT,
            }))
            .cross_align(Alignment::Center);
        let name = |font| {
            bk::style::text(self.app.name.clone(), font, palette.label)
                .text_overflow(TextOverflow::Ellipsis)
        };
        let cell = rect()
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(self.app.name.clone())
            .on_press(move |_| on_open.call(opened.clone()));
        let cell = match self.width {
            Some(width) => cell
                .width(Size::px(width))
                .height(Size::px(CELL_HEIGHT))
                .child(
                    plate
                        .width(Size::fill())
                        .padding(Gaps::new_symmetric(0.0, ROW_INSET / 5.0))
                        .child(picture)
                        .child(
                            name(CALLOUT)
                                .text_align(TextAlign::Center)
                                .width(Size::fill()),
                        ),
                ),
            None => cell
                .width(Size::fill())
                .height(Size::px(ROW))
                .padding(Gaps::new_symmetric(0.0, ROW_INSET))
                .child(
                    plate
                        .width(Size::fill())
                        .direction(Direction::Horizontal)
                        .child(
                            rect()
                                .width(Size::px(TITLE_INSET - ROW_INSET))
                                .center()
                                .child(picture),
                        )
                        .child(name(TITLE_2)),
                ),
        };
        let dragged = self.app.clone();
        use_drag_source().attach_with_image(
            cell,
            move || DragPayload::Files(vec![entry.clone()]),
            move || {
                let icon = dragged.icon().or_else(generic_icon)?;
                std::fs::read(icon).ok().map(Into::into)
            },
            ICON,
        )
    }

    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.app.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_cross_between_the_sections_of_a_grid_and_of_a_list() {
        use NamedKey::{ArrowDown, ArrowUp, Tab};
        let sections = [3, 17, 5];
        assert_eq!(stepped(1, ArrowDown, &sections, false), 4);
        assert_eq!(stepped(8, ArrowUp, &sections, false), 2);
        assert_eq!(stepped(4, ArrowDown, &sections, false), 11);
        assert_eq!(stepped(14, ArrowDown, &sections, false), 19);
        assert_eq!(stepped(19, ArrowDown, &sections, false), 22);
        assert_eq!(stepped(24, ArrowUp, &sections, false), 19);
        assert_eq!(stepped(22, ArrowDown, &sections, false), 22);
        assert_eq!(stepped(1, ArrowDown, &sections, true), 3);
        assert_eq!(stepped(3, ArrowUp, &sections, true), 0);
        assert_eq!(stepped(19, ArrowDown, &sections, true), 20);
        assert_eq!(stepped(20, ArrowUp, &sections, true), 19);
        assert_eq!(stepped(24, Tab, &sections, true), 24);
        assert_eq!(stepped(0, ArrowUp, &[0, 4, 0], true), 0);
        assert_eq!(stepped(0, ArrowDown, &[0, 0, 0], true), 0);
    }

    #[test]
    fn other_holds_malaysias_apps_but_fushi_and_settings() {
        assert!(in_other("org.malaysia.Screenshot"));
        assert!(![FUSHI, SETTINGS, "foot"].into_iter().any(in_other));
    }

    #[test]
    fn a_row_starts_below_the_sections_before_it_their_lines_and_the_heading() {
        let line = INSET + 1.0;
        let all = CELL_HEIGHT + line;
        assert_eq!(span(2, &[3, 5, 0], true), (0.0, CELL_HEIGHT));
        assert_eq!(span(4, &[3, 5, 0], true), (all + ROW, all + 2.0 * ROW));
        assert_eq!(span(3, &[0, 5, 0], true).0, 3.0 * ROW);
        let own = all + 5.0 * ROW + line + CHIP;
        assert_eq!(span(9, &[3, 5, 4], true).0, own + ROW);
        assert_eq!(
            span(3 + 9, &[3, 9, 4], false).0,
            all + 2.0 * CELL_HEIGHT + line + CHIP
        );
        assert_eq!(span(1, &[0, 0, 4], true).0, CHIP + ROW);
    }
}
