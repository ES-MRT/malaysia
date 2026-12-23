use bk::drag::{DragPayload, use_drag_source};
use bk::prelude::{Palette, ScrollView};
use bk::symbol::Image;
use bk::theme::color;
use ctdesign::{CALLOUT, SUBHEADLINE};
use freya_core::prelude::*;
use malaysia_design::{
    SPOTLIGHT_APPS_CELL_HEIGHT as CELL_HEIGHT, SPOTLIGHT_APPS_CELL_WIDTH as CELL_WIDTH,
    SPOTLIGHT_APPS_COLUMNS as COLUMNS, SPOTLIGHT_APPS_ICON as ICON, SPOTLIGHT_CHIP_HEIGHT as CHIP,
    SPOTLIGHT_DIVIDER_INSET as INSET, SPOTLIGHT_ROW_RADIUS as RADIUS,
};
use torin::prelude::{Alignment, Direction, Gaps, Size};

use super::rank::History;
use crate::apps::{App as DesktopApp, generic_icon};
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

fn in_category(app: &DesktopApp, category: Option<usize>) -> bool {
    category.is_none_or(|index| {
        CATEGORIES[index]
            .1
            .iter()
            .any(|wanted| app.entry.categories.iter().any(|has| has == wanted))
    })
}

pub fn arranged(
    apps: &[DesktopApp],
    filter: &str,
    category: Option<usize>,
    history: &History,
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
        .take(COLUMNS)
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
    pub on_open: Callback<DesktopApp, ()>,
}

impl Component for AppsView {
    fn render(&self) -> impl IntoElement {
        let palette = Palette::current();
        let mut category = self.category;
        let chosen = *category.read();
        let chips = CATEGORIES
            .iter()
            .enumerate()
            .filter(|(index, _)| self.present[*index])
            .map(|(index, (label, _))| {
                let on = chosen == Some(index);
                let (fill, ink) = match on {
                    true => (palette.accent, palette.on_accent),
                    false => (palette.system_fill, palette.secondary_label),
                };
                rect()
                    .a11y_role(AccessibilityRole::Button)
                    .a11y_alt(label())
                    .height(Size::px(CHIP))
                    .padding(Gaps::new_symmetric(0.0, CHIP / 3.0))
                    .corner_radius(CHIP / 2.0)
                    .background(color(fill))
                    .center()
                    .on_press(move |_| category.set((!on).then_some(index)))
                    .child(bk::style::text(label(), SUBHEADLINE, ink))
                    .into_element()
            });
        let cell = |index: usize, app: &DesktopApp| {
            Cell {
                app: app.clone(),
                selected: self.selected == Some(index),
                on_open: self.on_open.clone(),
            }
            .into_element()
        };
        let grid_rows = |start: usize, apps: &[DesktopApp]| -> Vec<Element> {
            apps.chunks(COLUMNS)
                .enumerate()
                .map(|(row, chunk)| {
                    rect()
                        .direction(Direction::Horizontal)
                        .children(
                            chunk
                                .iter()
                                .enumerate()
                                .map(|(column, app)| cell(start + row * COLUMNS + column, app)),
                        )
                        .into_element()
                })
                .collect()
        };
        let (recents, all) = self.apps.split_at(self.recents);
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
                    .direction(Direction::Horizontal)
                    .spacing(INSET / 2.5)
                    .padding(Gaps::new_symmetric(INSET / 2.0, INSET))
                    .children(chips),
            )
            .child(
                ScrollView::new().child(
                    rect()
                        .a11y_role(AccessibilityRole::Grid)
                        .padding(Gaps::new_symmetric(0.0, INSET))
                        .children(grid_rows(0, recents))
                        .maybe_child((!recents.is_empty()).then_some(divider))
                        .children(grid_rows(recents.len(), all)),
                ),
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
    on_open: Callback<DesktopApp, ()>,
}

impl Component for Cell {
    fn render(&self) -> impl IntoElement {
        let palette = Palette::current();
        let icon = use_hook(|| self.app.picture());
        let (on_open, opened) = (self.on_open.clone(), self.app.clone());
        let entry = self.app.entry.path.clone();
        let cell = rect()
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(self.app.name.clone())
            .width(Size::px(CELL_WIDTH))
            .height(Size::px(CELL_HEIGHT))
            .corner_radius(RADIUS)
            .background(color(match self.selected {
                true => palette.system_fill,
                false => ctdesign::Rgba::TRANSPARENT,
            }))
            .cross_align(Alignment::Center)
            .on_press(move |_| on_open.call(opened.clone()))
            .child(
                rect()
                    .width(Size::px(ICON))
                    .height(Size::px(ICON))
                    .center()
                    .maybe_child(
                        icon.map(|path| Image::contents_of_file(path).size(ICON).app_icon()),
                    ),
            )
            .child(
                bk::style::text(self.app.name.clone(), CALLOUT, palette.label)
                    .text_overflow(TextOverflow::Ellipsis)
                    .text_align(TextAlign::Center)
                    .width(Size::fill()),
            );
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
