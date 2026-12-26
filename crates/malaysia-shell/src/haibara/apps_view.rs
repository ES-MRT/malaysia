use bk::drag::{DragPayload, use_drag_source};
use bk::prelude::{Palette, ScrollView, use_scroll_controller};
use bk::symbol::Image;
use bk::theme::color;
use ctdesign::{CALLOUT, TITLE_2};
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
use crate::apps::{App as DesktopApp, generic_icon};
use crate::localize::tr;

type Label = fn() -> &'static str;

const CATEGORIES: &[(Label, &[&str])] = &[
    (|| tr!("productivity"), &["Office"]),
    (|| tr!("utilities"), &["Utility", "System", "Settings"]),
    (|| tr!("other"), &[]),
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

fn in_category(app: &DesktopApp, category: Option<usize>) -> bool {
    category.is_none_or(|index| match CATEGORIES[index].1 {
        [] => app.id.starts_with(OWN),
        wanted => wanted
            .iter()
            .any(|wanted| app.entry.categories.iter().any(|has| has == wanted)),
    })
}

pub fn columns(list: bool) -> usize {
    match list {
        true => HAIBARA_FILES_COLUMNS,
        false => HAIBARA_APPS_COLUMNS,
    }
}

fn across(list: bool) -> usize {
    match list {
        true => 1,
        false => HAIBARA_APPS_COLUMNS,
    }
}

pub fn stepped(at: usize, key: NamedKey, recents: usize, count: usize, list: bool) -> usize {
    let across = across(list);
    let next = match key {
        NamedKey::ArrowDown if at < recents => recents + at.min(across - 1),
        NamedKey::ArrowDown => at + across,
        NamedKey::ArrowUp if at < recents => at,
        NamedKey::ArrowUp if at < recents + across => match recents {
            0 => at,
            _ => (at - recents).min(recents - 1),
        },
        NamedKey::ArrowUp => at - across,
        NamedKey::Tab => at + 1,
        _ => at,
    };
    next.min(count.saturating_sub(1))
}

fn span(at: usize, recents: usize, list: bool) -> (f32, f32) {
    let height = match list && at >= recents {
        true => ROW,
        false => CELL_HEIGHT,
    };
    let top = match at.checked_sub(recents) {
        None => 0.0,
        Some(after) => {
            let above = match recents {
                0 => 0.0,
                _ => CELL_HEIGHT + INSET + 1.0,
            };
            above + (after / across(list)) as f32 * height
        }
    };
    (top, top + height)
}

pub fn arranged(
    apps: &[DesktopApp],
    filter: &str,
    category: Option<usize>,
    history: &History,
    columns: usize,
) -> (Vec<DesktopApp>, Vec<DesktopApp>) {
    let filter = bk::views::search::fold(filter.trim());
    let wanted = |app: &&DesktopApp| {
        in_category(app, category) && bk::views::search::fold(&app.name).contains(&filter)
    };
    let recents = history
        .recent()
        .filter_map(|key| key.strip_prefix("app:"))
        .filter_map(|id| apps.iter().find(|app| app.id == id))
        .filter(wanted)
        .take(columns)
        .cloned()
        .collect();
    (recents, apps.iter().filter(wanted).cloned().collect())
}

#[derive(PartialEq)]
pub struct AppsView {
    pub apps: Vec<DesktopApp>,
    pub recents: usize,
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
            &(self.selected, self.recents, self.list),
            move |(selected, recents, list)| {
                if let Some(at) = selected {
                    let (top, bottom) = span(*at, *recents, *list);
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
        let (recents, all) = self.apps.split_at(self.recents);
        let grid = |rows: Vec<Element>| {
            rect()
                .a11y_role(AccessibilityRole::Grid)
                .padding(Gaps::new_symmetric(0.0, INSET))
                .children(rows)
                .into_element()
        };
        let every = match self.list {
            true => rect()
                .a11y_role(AccessibilityRole::List)
                .width(Size::fill())
                .children(
                    all.iter()
                        .enumerate()
                        .map(|(index, app)| cell(recents.len() + index, app, None)),
                )
                .into_element(),
            false => grid(grid_rows(recents.len(), all)),
        };
        let divider = rect()
            .width(Size::fill())
            .padding(Gaps::new_symmetric(INSET / 2.0, INSET))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(1.0))
                    .background(color(palette.separator)),
            );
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
                    .maybe_child((!recents.is_empty()).then(|| grid(grid_rows(0, recents))))
                    .maybe_child((!recents.is_empty()).then_some(divider))
                    .child(every),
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
    fn arrows_cross_between_the_recent_apps_and_all_of_them_in_a_grid_and_in_a_list() {
        use NamedKey::{ArrowDown, ArrowUp, Tab};
        assert_eq!(stepped(1, ArrowDown, 3, 20, false), 4);
        assert_eq!(stepped(8, ArrowUp, 3, 20, false), 2);
        assert_eq!(stepped(4, ArrowDown, 3, 20, false), 11);
        assert_eq!(stepped(1, ArrowDown, 3, 20, true), 3);
        assert_eq!(stepped(3, ArrowUp, 3, 20, true), 0);
        assert_eq!(stepped(7, ArrowDown, 3, 20, true), 8);
        assert_eq!(stepped(0, ArrowUp, 0, 20, true), 0);
        assert_eq!(stepped(19, Tab, 3, 20, true), 19);
        assert_eq!(stepped(0, ArrowDown, 0, 0, true), 0);
    }

    #[test]
    fn a_row_starts_below_the_recent_apps_and_their_line() {
        assert_eq!(span(2, 3, true), (0.0, CELL_HEIGHT));
        let below = CELL_HEIGHT + INSET + 1.0;
        assert_eq!(span(4, 3, true), (below + ROW, below + 2.0 * ROW));
        assert_eq!(span(3, 0, true), (3.0 * ROW, 4.0 * ROW));
        let second = 3 + HAIBARA_APPS_COLUMNS;
        assert_eq!(span(second, 3, false).0, below + CELL_HEIGHT);
    }
}
