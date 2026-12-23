use std::cell::Cell;

use bk::gesture::Point;
use bk::menu::{CheckState, MenuItem, pop_up_tracking};
use bk::platform::{PopupId, Popups};
use freya_core::prelude::*;
use malaysia_config::{Album, City, Widget, WidgetKind};
use torin::prelude::{Area, Point2D, Size2D};

use super::clock::city_name;
use super::photos::albums;
use super::weather::SERVICE;
use super::{fits_notification_center, size_title};
use crate::localize::tr;

thread_local! {
    static OPEN: Cell<Option<(PopupId, Point)>> = const { Cell::new(None) };
}

const ALBUM: &str = "album/";

pub(crate) enum Choice {
    Edit,
    Remove,
    Change(Widget),
}

fn regions(slot: usize, shown: City) -> Vec<MenuItem> {
    let cities: Vec<City> = City::all().collect();
    cities
        .chunk_by(|a, b| a.region() == b.region())
        .map(|cities| {
            let items = cities.iter().map(|&city| {
                MenuItem::action(format!("{slot} {}", city.zone()), city_name(city))
                    .with_check(CheckState::Checkbox(city == shown))
            });
            let region = tr!("city-region", region = cities[0].region());
            MenuItem::submenu(region, items.collect())
        })
        .collect()
}

fn album_items(shown: Album) -> impl Iterator<Item = MenuItem> {
    std::iter::once(Album::default())
        .chain(albums())
        .map(move |album| {
            let name = match album.is_every_photo() {
                true => tr!("widget-album-every-photo").to_owned(),
                false => album.folder().to_owned(),
            };
            MenuItem::action(format!("{ALBUM}{}", album.folder()), name)
                .with_check(CheckState::Checkbox(album == shown))
        })
}

fn items(widget: Widget, in_column: bool, editing: bool) -> Vec<MenuItem> {
    let mut items = vec![MenuItem::header(tr!("widgets-size"))];
    let sizes = widget.kind.sizes().iter().copied();
    items.extend(
        sizes
            .filter(|&size| !in_column || fits_notification_center(size))
            .map(|size| {
                MenuItem::action(format!("{size:?}"), size_title(size))
                    .with_check(CheckState::Checkbox(size == widget.size))
            }),
    );
    let cities = &widget.cities.0[..widget.kind.cities()];
    if !cities.is_empty() {
        items.push(MenuItem::Separator);
        items.push(MenuItem::header(tr!("widgets-cities")));
        items.extend(
            cities
                .iter()
                .enumerate()
                .map(|(slot, &city)| MenuItem::submenu(city_name(city), regions(slot, city))),
        );
    }
    if widget.kind == WidgetKind::Album {
        items.push(MenuItem::Separator);
        items.push(MenuItem::header(tr!("widget-album")));
        items.extend(album_items(widget.album));
    }
    if widget.kind.is_weather() {
        items.push(MenuItem::Separator);
        items.push(MenuItem::action(SERVICE, tr!("weather-source")));
    }
    items.push(MenuItem::Separator);
    items.push(MenuItem::action("remove", tr!("widgets-remove")));
    if !editing {
        items.push(MenuItem::Separator);
        items.push(MenuItem::action("edit", tr!("widgets-edit")));
    }
    items
}

fn choice(widget: Widget, id: &str) -> Option<Choice> {
    match id {
        "edit" => return Some(Choice::Edit),
        "remove" => return Some(Choice::Remove),
        _ => {}
    }
    let mut changed = widget;
    if let Some(folder) = id.strip_prefix(ALBUM) {
        changed.album = folder.to_owned().into();
        return Some(Choice::Change(changed));
    }
    match id.split_once(' ') {
        Some((slot, zone)) => {
            let city = City::all().find(|city| city.zone() == zone)?;
            *changed.cities.0.get_mut(slot.parse::<usize>().ok()?)? = city;
        }
        None => {
            changed.size = *widget
                .kind
                .sizes()
                .iter()
                .find(|size| format!("{size:?}") == id)?;
        }
    }
    Some(Choice::Change(changed))
}

pub(crate) fn widget_menu(
    widget: Widget,
    in_column: bool,
    editing: bool,
    at: Point,
    mut chosen: impl FnMut(Choice) + 'static,
) {
    let pointer = Area::new(Point2D::from(at), Size2D::new(1.0, 1.0));
    let chosen = move |id: String| {
        if id == SERVICE {
            spawn(async { bk::portal::open_uri(SERVICE, false).await });
            return;
        }
        if let Some(choice) = choice(widget, &id) {
            chosen(choice);
        }
    };
    let menu = pop_up_tracking(items(widget, in_column, editing), pointer, chosen, || {
        OPEN.set(None)
    });
    OPEN.set(Some((menu, at)));
}

pub(crate) fn close_menu_unless_opened_by(press: &Event<PointerEventData>) {
    let pressed = press.global_location();
    if let Some((menu, at)) = OPEN.get()
        && at != (pressed.x as f32, pressed.y as f32)
    {
        Popups::get().close(menu);
    }
}

#[cfg(test)]
mod tests {
    use malaysia_config::{WidgetKind, WidgetSize};

    use super::*;

    #[test]
    fn choosing_a_city_changes_only_its_clock() {
        let widget = Widget::new(WidgetKind::WorldClock, WidgetSize::Medium);
        let Some(Choice::Change(changed)) = choice(widget, "2 Asia/Seoul") else {
            panic!("the city is in the menu");
        };
        assert_eq!(changed.cities.0[2].zone(), "Asia/Seoul");
        assert_eq!(changed.cities.0[..2], widget.cities.0[..2]);
        assert!(choice(widget, "9 Asia/Seoul").is_none());
    }

    #[test]
    fn an_album_named_with_spaces_is_not_read_as_a_city() {
        let widget = Widget::new(WidgetKind::Album, WidgetSize::Small);
        let Some(Choice::Change(changed)) = choice(widget, "album/2 Asia/Seoul") else {
            panic!("the album is in the menu");
        };
        assert_eq!(changed.album.folder(), "2 Asia/Seoul");
    }
}
