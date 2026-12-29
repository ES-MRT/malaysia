use bk::app::Shortcut;
use bk::canvas::Canvas;
use bk::gesture::{Attachable, DragGesture, DragValue, TapGesture};
use bk::interaction::use_interaction;
use bk::modifiers::ViewModifiers;
use bk::prelude::{Button, ControlSize, Palette, ScrollView, SearchField, SidebarItem};
use bk::style::{continuous_corner, text};
use bk::styles::{ButtonStyle, ControlStyle, SidebarItemStyle};
use bk::symbol::{Image, Symbol};
use bk::theme::{color, resolved};
use config::{Widget, WidgetKind, WidgetSize};
use ctdesign::{BODY, CAPTION, HAIRLINE, HEADLINE, SIDEBAR, TITLE_3};
use design::{
    CONTROL_CENTER_LABEL_GAP, CONTROLS_GALLERY_GAP, CONTROLS_GALLERY_INSET,
    CONTROLS_GALLERY_SIDEBAR, WIDGET_GALLERY_BLUR, WIDGET_GALLERY_CORNER, WIDGET_GALLERY_HEIGHT,
    WIDGET_GALLERY_PREVIEW, WIDGET_GALLERY_PREVIEW_GAP, WIDGET_GALLERY_PREVIEW_SCALE,
    WIDGET_GALLERY_ROW, WIDGET_GALLERY_VEIL_DARK, WIDGET_GALLERY_VEIL_LIGHT, WIDGET_GALLERY_WIDTH,
    WIDGET_GAP, WIDGET_RADIUS, WIDGET_SUGGESTION_SCALE,
};
use freya_core::prelude::*;
use torin::prelude::{Alignment, Area, Content, Direction, Gaps, Point2D, Position, Size, Size2D};

use super::desktop::{BADGE_LAYER, Edit, GALLERY_LAYER};
use super::{
    Editing, WidgetView, description, fits_notification_center, flowed, points, size_title, title,
};
use crate::localize::tr;
use crate::menubar::control_center::{GREEN, badge, row_style, tint};
use crate::notifications::view::{blur_beneath, veil_of};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum App {
    Batteries,
    Calendar,
    Clock,
    Contacts,
    Journal,
    Music,
    News,
    Notes,
    Photos,
    Podcasts,
    ReadingList,
    Reminders,
    ScreenTime,
    Shortcuts,
    Stocks,
    Tips,
    Tv,
    Weather,
}

impl App {
    pub(crate) const ALL: [App; 18] = [
        App::Batteries,
        App::Calendar,
        App::Clock,
        App::Contacts,
        App::Journal,
        App::Music,
        App::News,
        App::Notes,
        App::Photos,
        App::Podcasts,
        App::ReadingList,
        App::Reminders,
        App::ScreenTime,
        App::Shortcuts,
        App::Stocks,
        App::Tips,
        App::Tv,
        App::Weather,
    ];

    pub(crate) fn of(kind: WidgetKind) -> App {
        match kind {
            WidgetKind::Battery => App::Batteries,
            WidgetKind::Calendar | WidgetKind::Date | WidgetKind::UpNext | WidgetKind::Events => {
                App::Calendar
            }
            WidgetKind::Clock
            | WidgetKind::City
            | WidgetKind::CityDigital
            | WidgetKind::WorldClock => App::Clock,
            WidgetKind::Contact => App::Contacts,
            WidgetKind::Journal => App::Journal,
            WidgetKind::NowPlaying
            | WidgetKind::TopAlbums
            | WidgetKind::Vinyl
            | WidgetKind::Cover => App::Music,
            WidgetKind::News => App::News,
            WidgetKind::Note | WidgetKind::Notes | WidgetKind::QuickNote => App::Notes,
            WidgetKind::Photos | WidgetKind::Album => App::Photos,
            WidgetKind::Podcasts => App::Podcasts,
            WidgetKind::ReadingList => App::ReadingList,
            WidgetKind::Reminders => App::Reminders,
            WidgetKind::ScreenTime => App::ScreenTime,
            WidgetKind::Shortcuts => App::Shortcuts,
            WidgetKind::Symbol | WidgetKind::Watchlist => App::Stocks,
            WidgetKind::Tips => App::Tips,
            WidgetKind::Movies => App::Tv,
            WidgetKind::Forecast
            | WidgetKind::DailyForecast
            | WidgetKind::WeatherDetails
            | WidgetKind::SunriseAndSunset
            | WidgetKind::UvIndex
            | WidgetKind::NextHourRain
            | WidgetKind::AirQuality => App::Weather,
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            App::Batteries => tr!("widget-battery"),
            App::Calendar => tr!("calendar"),
            App::Clock => tr!("widget-clock"),
            App::Contacts => tr!("widget-contacts"),
            App::Journal => tr!("widget-journal"),
            App::Music => tr!("widget-music"),
            App::News => tr!("widget-news"),
            App::Notes => tr!("widget-notes"),
            App::Photos => tr!("widget-photos"),
            App::Podcasts => tr!("widget-podcasts"),
            App::ReadingList => tr!("widget-reading-list"),
            App::Reminders => tr!("widget-reminders"),
            App::ScreenTime => tr!("widget-screen-time"),
            App::Shortcuts => tr!("widget-shortcuts"),
            App::Stocks => tr!("widget-stocks"),
            App::Tips => tr!("widget-tips"),
            App::Tv => tr!("widget-tv"),
            App::Weather => tr!("widget-weather"),
        }
    }

    pub(crate) fn icon(self) -> &'static [u8] {
        match self {
            App::Batteries => include_bytes!("icons/batteries.svg"),
            App::Calendar => include_bytes!("icons/calendar.svg"),
            App::Clock => include_bytes!("icons/clock.svg"),
            App::Contacts => include_bytes!("icons/contacts.svg"),
            App::Journal => include_bytes!("icons/journal.svg"),
            App::Music => include_bytes!("icons/music.svg"),
            App::News => include_bytes!("icons/news.svg"),
            App::Notes => include_bytes!("icons/notes.svg"),
            App::Photos => include_bytes!("icons/photos.svg"),
            App::Podcasts => include_bytes!("icons/podcasts.svg"),
            App::ReadingList => include_bytes!("icons/reading-list.svg"),
            App::Reminders => include_bytes!("icons/reminders.svg"),
            App::ScreenTime => include_bytes!("icons/screen-time.svg"),
            App::Shortcuts => include_bytes!("icons/shortcuts.svg"),
            App::Stocks => include_bytes!("icons/stocks.svg"),
            App::Tips => include_bytes!("icons/tips.svg"),
            App::Tv => include_bytes!("icons/tv.svg"),
            App::Weather => include_bytes!("icons/weather.svg"),
        }
    }
}

fn icon_overhang() -> f32 {
    let row = row_style(SidebarItemStyle::tengen()).accessible(&resolved());
    (row.tile_size - SIDEBAR.app_icon as f32) / 2.0
}

pub(crate) fn gallery_row(style: SidebarItemStyle) -> SidebarItemStyle {
    SidebarItemStyle {
        height: WIDGET_GALLERY_ROW,
        spacing: style.spacing + icon_overhang(),
        selected_symbol: style.label.clone(),
        ..row_style(style)
    }
}

pub(crate) fn tile_row(style: SidebarItemStyle) -> SidebarItemStyle {
    SidebarItemStyle {
        padding_x: style.padding_x - icon_overhang(),
        spacing: style.spacing,
        ..gallery_row(style)
    }
}

fn app_row(style: SidebarItemStyle) -> SidebarItemStyle {
    SidebarItemStyle {
        symbol_size: 0.0,
        ..gallery_row(style)
    }
}

pub(crate) fn app_item(item: SidebarItem, app: App) -> Rect {
    let row = app_row(SidebarItemStyle::tengen()).accessible(&resolved());
    let side = row.tile_size;
    rect().width(Size::fill()).child(item.style(app_row)).child(
        rect()
            .position(
                Position::new_absolute()
                    .left(row.padding_x - icon_overhang())
                    .top((row.height - side) / 2.0),
            )
            .layer(1)
            .interactive(false)
            .child(Image::data(app.icon()).frame(side, side)),
    )
}

pub(super) fn gallery_area(screen: Size2D, right: f32, shown: f32) -> Area {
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
pub(super) struct Gallery {
    pub(super) edit: Edit,
    pub(super) shown: f32,
    pub(super) screen: Size2D,
    pub(super) right: f32,
    pub(super) editing: Editing,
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
            let row = SidebarItem::new(shown.title())
                .symbol(Symbol::SquareGrid)
                .tag(app, Some(shown));
            app_item(row, shown).into_element()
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
