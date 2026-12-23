use std::cell::Cell;

use bk::gesture::Point;
use bk::menu::{CheckState, MenuItem, pop_up_tracking};
use bk::platform::{PopupId, Popups};
use freya_core::prelude::*;
use malaysia_config::{City, Widget};
use torin::prelude::{Area, Point2D, Size2D};

use super::clock::city_name;
use super::size_title;
use crate::localize::tr;

thread_local! {
    static OPEN: Cell<Option<(PopupId, Point)>> = const { Cell::new(None) };
}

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

fn items(widget: Widget, editing: bool) -> Vec<MenuItem> {
    let mut items = vec![MenuItem::header(tr!("widgets-size"))];
    items.extend(widget.kind.sizes().iter().map(|&size| {
        MenuItem::action(format!("{size:?}"), size_title(size))
            .with_check(CheckState::Checkbox(size == widget.size))
    }));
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
    editing: bool,
    at: Point,
    mut chosen: impl FnMut(Choice) + 'static,
) {
    let pointer = Area::new(Point2D::from(at), Size2D::new(1.0, 1.0));
    let chosen = move |id: String| {
        if let Some(choice) = choice(widget, &id) {
            chosen(choice);
        }
    };
    let menu = pop_up_tracking(items(widget, editing), pointer, chosen, || OPEN.set(None));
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
}
