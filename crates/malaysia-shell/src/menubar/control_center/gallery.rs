use bk::app::Shortcut;
use bk::gesture::{DragGesture, DragValue};
use bk::modifiers::ViewModifiers;
use bk::prelude::{Button, ControlSize, ScrollView, SearchField, SidebarItem};
use bk::style::text;
use bk::styles::{ButtonStyle, SearchFieldStyle, ShapeStyle, SidebarItemStyle, StateValue};
use bk::symbol::Symbol;
use bk::theme::{color, over_glass, resolved};
use ctdesign::{
    BODY, CAPTION, HAIRLINE, HEADLINE, MenuPalette, Rgba, SETTINGS, SYSTEM_COLORS,
    SYSTEM_COLORS_DARK,
};
use cursetools::backlight::Backlight;
use freya_core::prelude::*;
use malaysia_design::{
    CONTROL_CENTER_GAP, CONTROL_CENTER_LABEL_GAP, CONTROL_CENTER_TINT_DARK,
    CONTROL_CENTER_TINT_LIGHT, CONTROLS_GALLERY_CORNER, CONTROLS_GALLERY_GAP,
    CONTROLS_GALLERY_HEADING_DARK, CONTROLS_GALLERY_ICON, CONTROLS_GALLERY_INSET,
    CONTROLS_GALLERY_ROW, CONTROLS_GALLERY_SEARCH, CONTROLS_GALLERY_SEARCH_FILL_DARK,
    CONTROLS_GALLERY_SEARCH_RIM_DARK, CONTROLS_GALLERY_SELECTION_DARK,
    CONTROLS_GALLERY_SELECTION_LIGHT, CONTROLS_GALLERY_SIDEBAR, CONTROLS_GALLERY_WIDTH,
};
use torin::prelude::{Alignment, Area, Content, Direction, Gaps, Position, Size};

use super::catalog::{CATALOG, Category, Control};
use super::edit::{Edit, Held, badge};
use super::tiles::Tile;
use super::{Feeds, GALLERY, GALLERY_VIEW, Glasses, OnGlass, PREVIEW, glass_shown, scheme, span};
use crate::localize::tr;

const RED: usize = 0;
pub(crate) const ORANGE: usize = 1;
const YELLOW: usize = 2;
pub(crate) const GREEN: usize = 3;
pub(crate) const BLUE: usize = 7;
const INDIGO: usize = 8;
pub(crate) const PURPLE: usize = 9;
pub(crate) const PINK: usize = 10;
const GRAY: usize = 12;

const BADGES: [(Symbol, usize); 17] = [
    (Symbol::MusicNote, RED),
    (Symbol::SquareGrid, INDIGO),
    (Symbol::LockFill, GRAY),
    (Symbol::PersonCropCircle, GRAY),
    (Symbol::Camera, GRAY),
    (Symbol::House, ORANGE),
    (Symbol::Wifi, BLUE),
    (Symbol::MoonFill, INDIGO),
    (Symbol::MenubarDockRectangle, GRAY),
    (Symbol::Battery, GREEN),
    (Symbol::SquareAndPencil, YELLOW),
    (Symbol::Mic, RED),
    (Symbol::CircleHalf, BLUE),
    (Symbol::Clock, GRAY),
    (Symbol::SpeakerWave, PINK),
    (Symbol::WrenchAndScrewdriver, GRAY),
    (Symbol::Accessibility, BLUE),
];

pub(crate) fn tint(index: usize) -> ctdesign::Rgba {
    scheme(SYSTEM_COLORS[index], SYSTEM_COLORS_DARK[index])
}

pub(crate) fn row_style(style: SidebarItemStyle) -> SidebarItemStyle {
    SidebarItemStyle {
        height: CONTROLS_GALLERY_ROW,
        tile_size: CONTROLS_GALLERY_ICON,
        selected_background: StateValue::new(ShapeStyle::Color(scheme(
            CONTROLS_GALLERY_SELECTION_LIGHT,
            CONTROLS_GALLERY_SELECTION_DARK,
        ))),
        selected_label: style.label.clone(),
        ..style
    }
}

#[derive(PartialEq)]
pub(super) struct Gallery {
    pub(super) edit: Edit,
    pub(super) feeds: Feeds,
    pub(super) backlight: Option<Backlight>,
    pub(super) height: f32,
}

fn gallery_palette() -> MenuPalette {
    let plain = resolved().menu;
    match glass_shown() {
        true => MenuPalette {
            fg: plain.glass_fg,
            shortcut_color: plain.glass_shortcut_color,
            ..over_glass(plain)
        },
        false => over_glass(plain),
    }
}

impl Component for Gallery {
    fn render(&self) -> impl IntoElement {
        let query = use_state(String::new);
        let category = use_state(|| None::<Category>);
        let menu = gallery_palette();
        let wanted = query.read().to_lowercase();
        let chosen = *category.read();
        let rows =
            std::iter::once(
                SidebarItem::new(tr!("cc-all-controls"))
                    .symbol_tile(Symbol::SquareGrid, tint(GRAY))
                    .tag(category, None)
                    .style(row_style)
                    .into_element(),
            )
            .chain(Category::ALL.iter().zip(BADGES).map(
                |(&shown, (symbol, index))| {
                    SidebarItem::new(shown.title())
                        .symbol_tile(symbol, tint(index))
                        .tag(category, Some(shown))
                        .style(row_style)
                        .into_element()
                },
            ));
        let sidebar = rect()
            .width(Size::px(CONTROLS_GALLERY_SIDEBAR))
            .height(Size::fill())
            .padding(Gaps::new_all(CONTROLS_GALLERY_INSET))
            .spacing(CONTROLS_GALLERY_GAP)
            .content(Content::flex())
            .child(
                SearchField::new(query, tr!("cc-search-controls")).style(|style| {
                    SearchFieldStyle {
                        height: CONTROLS_GALLERY_SEARCH - 2.0 * HAIRLINE,
                        background: StateValue::new(ShapeStyle::Color(scheme(
                            SETTINGS.search_fill[0],
                            CONTROLS_GALLERY_SEARCH_FILL_DARK,
                        ))),
                        border: StateValue::new(ShapeStyle::Color(scheme(
                            SETTINGS.search_rim[0],
                            CONTROLS_GALLERY_SEARCH_RIM_DARK,
                        )))
                        .focused(ShapeStyle::Accent),
                        ..style
                    }
                }),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .child(ScrollView::new().children(rows)),
            );
        let sections = Category::ALL
            .into_iter()
            .filter(|shown| chosen.is_none_or(|chosen| chosen == *shown))
            .filter_map(|shown| {
                let controls: Vec<Control> = CATALOG
                    .iter()
                    .filter(|entry| {
                        entry.category == shown
                            && entry.control.title().to_lowercase().contains(&wanted)
                    })
                    .map(|entry| entry.control)
                    .collect();
                (!controls.is_empty()).then_some((shown, controls))
            })
            .enumerate()
            .map(|(index, (shown, controls))| {
                rect()
                    .width(Size::fill())
                    .spacing(CONTROL_CENTER_GAP)
                    .maybe_child((index > 0).then(|| {
                        rect()
                            .width(Size::fill())
                            .height(Size::px(menu.separator_height))
                            .background(color(menu.separator_color))
                    }))
                    .child(text(
                        shown.title(),
                        HEADLINE,
                        scheme(menu.shortcut_color, CONTROLS_GALLERY_HEADING_DARK),
                    ))
                    .children(controls.chunks(2).map(|pair| {
                        rect()
                            .width(Size::fill())
                            .direction(Direction::Horizontal)
                            .children(pair.iter().map(|&control| {
                                GalleryItem {
                                    control,
                                    edit: self.edit,
                                    feeds: self.feeds,
                                    backlight: self.backlight.clone(),
                                }
                                .into_element()
                            }))
                            .into_element()
                    }))
                    .into_element()
            });
        let edit = self.edit;
        let footer = rect()
            .width(Size::fill())
            .padding(Gaps::new_all(CONTROLS_GALLERY_INSET))
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(CONTROL_CENTER_GAP)
            .child(
                text(tr!("cc-gallery-hint"), BODY, menu.fg)
                    .width(Size::flex(1.0))
                    .max_lines(2),
            )
            .child(
                Button::new(tr!("cc-done"))
                    .size(ControlSize::Large)
                    .style(ButtonStyle::glass_prominent)
                    .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                    .on_press(move |_| edit.leave()),
            );
        let content = rect()
            .width(Size::flex(1.0))
            .height(Size::fill())
            .content(Content::flex())
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .on_sized(use_consume::<Glasses>().measure(GALLERY_VIEW))
                    .child(
                        ScrollView::new().child(
                            rect()
                                .width(Size::fill())
                                .padding(Gaps::new_all(CONTROLS_GALLERY_INSET))
                                .spacing(CONTROL_CENTER_GAP)
                                .children(sections),
                        ),
                    ),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(menu.separator_height))
                    .background(color(menu.separator_color)),
            )
            .child(footer);
        rect()
            .width(Size::px(CONTROLS_GALLERY_WIDTH))
            .height(Size::px(self.height))
            .on_sized(use_consume::<Glasses>().measure(GALLERY))
            .background(color(match glass_shown() {
                true => Rgba::TRANSPARENT,
                false => {
                    let tint = scheme(CONTROL_CENTER_TINT_LIGHT, CONTROL_CENTER_TINT_DARK);
                    resolved().menu.bg.mix(tint, tint.a)
                }
            }))
            .corner_radius(CONTROLS_GALLERY_CORNER)
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .child(sidebar)
            .child(content)
    }
}

#[derive(PartialEq)]
struct GalleryItem {
    control: Control,
    edit: Edit,
    feeds: Feeds,
    backlight: Option<Backlight>,
}

impl Component for GalleryItem {
    fn render(&self) -> impl IntoElement {
        let mut hovered = use_state(|| false);
        let mut frame = use_state(Area::default);
        let (edit, control) = (self.edit, self.control);
        let glasses = use_consume::<Glasses>();
        let key = PREVIEW | control as u64;
        use_provide_context(|| OnGlass);
        use_drop(move || glasses.place(key, None));
        let size = control.entry().sizes[0];
        let (columns, rows) = size.cells();
        let menu = gallery_palette();
        let add = (*hovered.read()).then(|| {
            badge(tint(GREEN), Symbol::Plus)
                .a11y_alt(control.title())
                .on_press(move |_| edit.add(control))
        });
        rect()
            .width(Size::percent(50.0))
            .on_pointer_down(move |event| edit.press(event))
            .cross_align(Alignment::Center)
            .spacing(CONTROL_CENTER_LABEL_GAP)
            .child(
                rect()
                    .width(Size::px(span(columns as f32)))
                    .height(Size::px(span(rows as f32)))
                    .on_sized(move |event: Event<SizedEventData>| {
                        frame.set_if_modified(event.area);
                        glasses.place(key, Some(event.area));
                    })
                    .on_pointer_enter(move |_| hovered.set(true))
                    .on_pointer_leave(move |_| hovered.set(false))
                    .child(rect().expanded().interactive(false).child(Tile {
                        control,
                        size,
                        feeds: self.feeds,
                        backlight: self.backlight.clone(),
                        expand: None,
                        live: false,
                    }))
                    .child(
                        rect()
                            .position(Position::new_absolute().left(0.0).top(0.0))
                            .width(Size::px(span(columns as f32)))
                            .height(Size::px(span(rows as f32)))
                            .layer(8)
                            .gesture(
                                DragGesture::new()
                                    .on_changed(move |_: DragValue| {
                                        edit.hold(Held::New(control), edit.grab_from(*frame.peek()))
                                    })
                                    .on_ended(move |_| edit.drop()),
                            )
                            .maybe_child(add),
                    ),
            )
            .child(text(control.title(), CAPTION, menu.fg).max_lines(2))
    }
}
