use bk::app::Shortcut;
use bk::canvas::Canvas;
use bk::gesture::{Attachable, DragGesture, DragValue, TapGesture};
use bk::interaction::use_interaction;
use bk::modifiers::ViewModifiers;
use bk::prelude::{Button, ControlSize, Palette, ScrollView, SearchField, SidebarItem};
use bk::style::{continuous_corner, text};
use bk::styles::ButtonStyle;
use bk::symbol::{Image, Symbol};
use bk::theme::color;
use config::{Widget, WidgetKind, WidgetSize};
use ctdesign::{BODY, CAPTION, HAIRLINE, HEADLINE, TITLE_3};
use design::{
    CONTROL_CENTER_LABEL_GAP, CONTROLS_GALLERY_GAP, CONTROLS_GALLERY_INSET,
    CONTROLS_GALLERY_SIDEBAR, WIDGET_GALLERY_BLUR, WIDGET_GALLERY_CORNER, WIDGET_GALLERY_HEIGHT,
    WIDGET_GALLERY_PREVIEW, WIDGET_GALLERY_PREVIEW_GAP, WIDGET_GALLERY_PREVIEW_SCALE,
    WIDGET_GALLERY_VEIL_DARK, WIDGET_GALLERY_VEIL_LIGHT, WIDGET_GALLERY_WIDTH, WIDGET_GAP,
    WIDGET_RADIUS, WIDGET_SUGGESTION_SCALE,
};
use freya_core::prelude::*;
use torin::prelude::{Alignment, Area, Content, Direction, Gaps, Point2D, Position, Size, Size2D};

use super::desktop::{BADGE_LAYER, Edit, GALLERY_LAYER};
use crate::localize::tr;
use crate::shared::cards::place::flowed;
use crate::shared::cards::{
    WidgetView, description, fits_notification_center, points, size_title, title,
};
use crate::shared::edit::{App, badge, gallery_row, tile_row};
use crate::shared::look::colors::{GREEN, tint};
use crate::shared::look::veil::{blur_beneath, veil_of};
use crate::shared::orders::Editing;

pub(crate) fn gallery_area(screen: Size2D, right: f32, shown: f32) -> Area {
    let width = WIDGET_GALLERY_WIDTH.min(right - 2.0 * WIDGET_GAP);
    let height = WIDGET_GALLERY_HEIGHT.min(screen.height - WIDGET_GAP);
    Area::new(
        Point2D::new(
            ((screen.width - width) / 2.0).min(right - WIDGET_GAP - width),
            screen.height - height * shown,
        ),
        Size2D::new(width, height + WIDGET_GALLERY_CORNER),
    )
}

#[derive(PartialEq)]
pub(crate) struct Gallery {
    pub(crate) edit: Edit,
    pub(crate) shown: f32,
    pub(crate) screen: Size2D,
    pub(crate) right: f32,
    pub(crate) editing: Editing,
}

impl Component for Gallery {
    fn render(&self) -> impl IntoElement {
        let palette = Palette::system();
        let edit = self.edit;
        let query = use_state(String::new);
        let app = use_state(|| None::<App>);
        let chosen = *app.read();
        let wanted = query.read().to_lowercase();
        let area = gallery_area(self.screen, self.right, self.shown);
        let Size2D { width, height, .. } = area.size;
        let kinds = || {
            WidgetKind::ALL.into_iter().filter(|&kind| {
                let app = App::of(kind);
                chosen.is_none_or(|chosen| chosen == app)
                    && [app.title(), title(kind)]
                        .iter()
                        .any(|title| title.to_lowercase().contains(&wanted))
            })
        };
        let offers: Vec<(WidgetKind, WidgetSize)> = kinds()
            .flat_map(|kind| kind.sizes().iter().map(move |&size| (kind, size)))
            .filter(|&(_, size)| {
                self.editing != Editing::NotificationCenter || fits_notification_center(size)
            })
            .collect();
        let described = chosen.is_some();
        let previews = offers.iter().map(|&(kind, size)| Preview {
            kind,
            size,
            edit,
            described,
        });
        let rows = std::iter::once(
            SidebarItem::new(tr!("widgets-all"))
                .symbol(Symbol::SquareGrid)
                .tag(app, None)
                .style(gallery_row)
                .into_element(),
        )
        .chain(App::ALL.map(|shown| {
            SidebarItem::new(shown.title())
                .image(Image::data(shown.icon()))
                .tag(app, Some(shown))
                .style(tile_row)
                .into_element()
        }));
        let sidebar = rect()
            .width(Size::px(CONTROLS_GALLERY_SIDEBAR))
            .height(Size::fill())
            .padding(Gaps::new_all(CONTROLS_GALLERY_INSET))
            .spacing(CONTROLS_GALLERY_GAP)
            .content(Content::flex())
            .child(SearchField::new(query, tr!("widgets-search")))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .child(ScrollView::new().children(rows)),
            );
        let inner = width - CONTROLS_GALLERY_SIDEBAR - HAIRLINE - 2.0 * CONTROLS_GALLERY_INSET;
        let sizes: Vec<Size2D> = offers
            .iter()
            .map(|(_, size)| points(*size) * WIDGET_SUGGESTION_SCALE)
            .collect();
        let areas = flowed(&sizes, inner);
        let previews = match described {
            true => rect()
                .width(Size::fill())
                .direction(Direction::Horizontal)
                .content(Content::wrap_spacing(WIDGET_GALLERY_PREVIEW_GAP))
                .spacing(WIDGET_GALLERY_PREVIEW_GAP)
                .children(previews.map(IntoElement::into_element)),
            false => rect()
                .width(Size::fill())
                .height(Size::px(areas.iter().map(Area::max_y).fold(0.0, f32::max)))
                .children(previews.zip(&areas).map(|(preview, area)| {
                    rect()
                        .key((preview.kind as u8, preview.size as u8))
                        .position(
                            Position::new_absolute()
                                .left(area.min_x())
                                .top(area.min_y()),
                        )
                        .child(preview)
                        .into_element()
                })),
        };
        let line = || rect().background(color(palette.separator));
        let list = rect()
            .width(Size::fill())
            .padding(Gaps::new_all(CONTROLS_GALLERY_INSET))
            .spacing(WIDGET_GAP)
            .child(text(
                chosen.map_or(tr!("widgets-suggestions"), App::title),
                TITLE_3,
                palette.label,
            ))
            .child(previews);
        let footer = rect()
            .width(Size::fill())
            .padding(Gaps::new_all(CONTROLS_GALLERY_INSET))
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(WIDGET_GAP)
            .child(
                text(
                    match self.editing {
                        Editing::NotificationCenter => tr!("widgets-hint-notification-center"),
                        _ => tr!("widgets-hint"),
                    },
                    HEADLINE,
                    palette.label,
                )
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
        let panel = rect()
            .width(Size::fill())
            .height(Size::fill())
            .layer(1)
            .corner_radius(continuous_corner(WIDGET_GALLERY_CORNER))
            .overflow(Overflow::Clip)
            .background(color(veil_of(
                WIDGET_GALLERY_VEIL_LIGHT,
                WIDGET_GALLERY_VEIL_DARK,
            )))
            .padding(Gaps::new(0.0, 0.0, WIDGET_GALLERY_CORNER, 0.0))
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .child(sidebar)
            .child(line().width(Size::px(HAIRLINE)).height(Size::fill()))
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .height(Size::fill())
                    .content(Content::flex())
                    .child(
                        rect()
                            .width(Size::fill())
                            .height(Size::flex(1.0))
                            .child(ScrollView::new().child(list)),
                    )
                    .child(line().width(Size::fill()).height(Size::px(HAIRLINE)))
                    .child(footer),
            );
        rect()
            .position(
                Position::new_absolute()
                    .left(area.min_x())
                    .top(area.min_y()),
            )
            .width(Size::px(width))
            .height(Size::px(height))
            .layer(GALLERY_LAYER)
            .child(
                rect()
                    .position(Position::new_absolute().left(0.0).top(0.0))
                    .width(Size::fill())
                    .height(Size::fill())
                    .child(Canvas::new(
                        0,
                        blur_beneath(WIDGET_GALLERY_CORNER, WIDGET_GALLERY_BLUR),
                    )),
            )
            .child(panel)
    }
}

#[derive(PartialEq)]
struct Preview {
    kind: WidgetKind,
    size: WidgetSize,
    edit: Edit,
    described: bool,
}

impl Component for Preview {
    fn render_key(&self) -> DiffKey {
        DiffKey::U64((self.kind as u64) << 3 | self.size as u64)
    }

    fn render(&self) -> impl IntoElement {
        let edit = self.edit;
        let widget = Widget::new(self.kind, self.size);
        let palette = Palette::system();
        let interaction = use_interaction();
        let mut hovered = use_state(|| false);
        let mut frame = use_state(Area::default);
        let whole = points(self.size);
        let [column, row] = WIDGET_GALLERY_PREVIEW;
        let scale = match self.described {
            true => WIDGET_GALLERY_PREVIEW_SCALE
                .min(column / whole.width)
                .min(row / whole.height),
            false => WIDGET_SUGGESTION_SCALE,
        };
        let shown = whole * scale;
        let name = format!("{}, {}", title(self.kind), size_title(self.size));
        let drag = DragGesture::new()
            .on_changed(move |value: DragValue| {
                let at = frame.peek().center() - whole.to_vector() / 2.0;
                edit.hold(
                    None,
                    Widget {
                        at: at.to_tuple(),
                        ..widget
                    },
                    value.translation,
                );
            })
            .on_ended(move |_| edit.drop());
        let tap = TapGesture::new().on_ended(move |_| edit.add(widget));
        let add = (*hovered.read()).then(|| {
            badge(tint(GREEN), Symbol::Plus)
                .layer(BADGE_LAYER)
                .interactive(false)
        });
        let view = rect()
            .position(
                Position::new_absolute()
                    .left((shown.width - whole.width) / 2.0)
                    .top((shown.height - whole.height) / 2.0),
            )
            .interactive(false)
            .scale(scale)
            .child(WidgetView {
                widget,
                dimmed: 0.0,
                previewed: true,
                look: None,
                hides_personal: false,
                solid: false,
            });
        let card = interaction
            .attach(rect(), true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(name)
            .width(Size::px(shown.width))
            .height(Size::px(shown.height))
            .corner_radius(continuous_corner(WIDGET_RADIUS * scale))
            .on_sized(move |event: Event<SizedEventData>| frame.set_if_modified(event.area))
            .gesture(drag.exclusively(tap))
            .on_key_down(move |event: Event<KeyboardEventData>| {
                if event.is_press_event() {
                    edit.add(widget);
                }
            })
            .child(view);
        let card = rect()
            .on_pointer_over(move |_| hovered.set_if_modified(true))
            .on_pointer_out(move |_| hovered.set_if_modified(false))
            .child(interaction.focus_ring(card, WIDGET_RADIUS * scale))
            .maybe_child(add);
        if !self.described {
            return card;
        }
        let words = |content: &'static str, face, ink| {
            text(content, face, ink)
                .width(Size::fill())
                .text_align(TextAlign::Center)
        };
        rect()
            .width(Size::px(column))
            .spacing(CONTROL_CENTER_LABEL_GAP)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(row))
                    .center()
                    .child(card),
            )
            .child(words(title(self.kind), BODY, palette.label).font_weight(700))
            .child(words(description(self.kind), CAPTION, palette.secondary_label).max_lines(3))
    }
}
