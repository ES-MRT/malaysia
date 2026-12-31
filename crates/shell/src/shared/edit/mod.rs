pub(crate) mod gallery;

use bk::styles::{ControlStyle, ShapeStyle, SidebarItemStyle, StateValue};
use bk::symbol::Symbol;
use bk::theme::{color, resolved};
use config::WidgetKind;
use ctdesign::{CAPTION, Rgba, SIDEBAR_ICON_WIDTHS};
use design::{
    CONTROL_CENTER_BADGE, CONTROL_CENTER_BADGE_INK, CONTROL_CENTER_BADGE_OFFSET,
    CONTROLS_GALLERY_ICON, CONTROLS_GALLERY_ROW, CONTROLS_GALLERY_SELECTION_DARK,
    CONTROLS_GALLERY_SELECTION_LIGHT, WIDGET_GALLERY_ROW,
};
use freya_core::prelude::*;
use torin::prelude::{Position, Size};

use crate::localize::tr;
use crate::shared::look::colors::scheme;
use crate::shared::look::glyph::Glyph;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Grab<T> {
    Free,
    Held(T),
    Cancelled,
}

impl<T> Grab<T> {
    pub(crate) fn held(self) -> Option<T> {
        match self {
            Grab::Held(held) => Some(held),
            _ => None,
        }
    }
}

pub(crate) fn cancel_drag<T: Copy + 'static>(mut grab: State<Grab<T>>) -> bool {
    let is_held = grab.peek().held().is_some();
    if is_held {
        grab.set(Grab::Cancelled);
    }
    is_held
}

pub(crate) fn badge(fill: Rgba, symbol: Symbol) -> Rect {
    inked_badge(fill, CONTROL_CENTER_BADGE_INK, symbol)
}

pub(crate) fn inked_badge(fill: Rgba, ink: Rgba, symbol: Symbol) -> Rect {
    let [x, y] = CONTROL_CENTER_BADGE_OFFSET;
    rect()
        .position(
            Position::new_absolute()
                .left(x - CONTROL_CENTER_BADGE / 2.0)
                .top(y - CONTROL_CENTER_BADGE / 2.0),
        )
        .width(Size::px(CONTROL_CENTER_BADGE))
        .height(Size::px(CONTROL_CENTER_BADGE))
        .corner_radius(CONTROL_CENTER_BADGE / 2.0)
        .background(color(fill))
        .center()
        .a11y_role(AccessibilityRole::Button)
        .child(Glyph::Symbol(symbol).image(ink, CAPTION))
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
    let appearance = resolved();
    let row = row_style(SidebarItemStyle::tengen()).accessible(&appearance);
    (row.tile_size - SIDEBAR_ICON_WIDTHS[appearance.sidebar_icon_size as usize]) / 2.0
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
