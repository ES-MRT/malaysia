use bk::gesture::Point;
use bk::menu::{CheckState, MenuItem, pop_up};
use freya_core::prelude::spawn;
use malaysia_config::{City, Source, Widget, WidgetKind};
use torin::prelude::{Area, Point2D, Size2D};

use super::clock::city_name;
use super::listing::open_folder;
use super::photos::albums;
use super::{feed, files, fits_notification_center, size_title, stocks, title};
use crate::localize::tr;

const SOURCE: &str = "source/";
const FOLDER: &str = "folder";
const OPEN_METEO: (&str, &str) = ("https://open-meteo.com/", "Open-Meteo.com");
const FRED: (&str, &str) = ("https://fred.stlouisfed.org/", "FRED");
const FRANKFURTER: (&str, &str) = ("https://frankfurter.dev/", "Frankfurter");
const APPLE: (&str, &str) = ("https://rss.marketingtools.apple.com/", "Apple");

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

fn sources(widget: Widget) -> Vec<(Source, String, bool)> {
    let shown = widget.source;
    let named = |name: &str, usual: bool| {
        let source = Source::from(name.to_owned());
        (source, name.to_owned(), source == shown || usual)
    };
    let usual = match widget.kind {
        WidgetKind::Album => tr!("widget-album-every-photo"),
        WidgetKind::Reminders => tr!("widget-reminders-all"),
        WidgetKind::Note => tr!("widget-note-latest"),
        WidgetKind::Shortcuts => tr!("widget-shortcuts-all"),
        WidgetKind::Contact => "",
        WidgetKind::News => {
            let site = feed::site_named(shown.name()).name;
            let sites = feed::SITES.iter();
            return sites
                .map(|other| named(other.name, other.name == site))
                .collect();
        }
        WidgetKind::Symbol => {
            let symbol = stocks::symbol_named(shown).name;
            let symbols = stocks::SYMBOLS.iter();
            return symbols
                .map(|other| named(other.name, other.name == symbol))
                .collect();
        }
        WidgetKind::Watchlist => {
            let watched = stocks::watched(shown);
            let watched = |name| watched.iter().any(|symbol| symbol.name == name);
            let symbols = stocks::SYMBOLS.iter();
            return symbols
                .map(|other| named(other.name, watched(other.name)))
                .collect();
        }
        _ => return Vec::new(),
    };
    let names: Vec<String> = match widget.kind {
        WidgetKind::Album => albums(),
        kind => files::files(kind)
            .iter()
            .map(|path| files::stem(path))
            .collect(),
    };
    (!usual.is_empty())
        .then(|| (Source::default(), usual.to_owned(), shown.is_usual()))
        .into_iter()
        .chain(names.iter().map(|name| named(name, false)))
        .collect()
}

fn credits(kind: WidgetKind) -> &'static [(&'static str, &'static str)] {
    match kind {
        weather if weather.is_weather() => &[OPEN_METEO],
        WidgetKind::Symbol | WidgetKind::Watchlist => &[FRED, FRANKFURTER],
        WidgetKind::Podcasts | WidgetKind::TopAlbums | WidgetKind::Movies => &[APPLE],
        _ => &[],
    }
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
    let sources = sources(widget);
    if !sources.is_empty() {
        items.push(MenuItem::Separator);
        let choices = sources.into_iter().map(|(source, name, shown)| {
            MenuItem::action(format!("{SOURCE}{}", source.name()), name)
                .with_check(CheckState::Checkbox(shown))
        });
        items.push(MenuItem::submenu(title(widget.kind), choices.collect()));
    }
    if files::folder(widget.kind).is_some() {
        items.push(MenuItem::Separator);
        items.push(MenuItem::action(FOLDER, tr!("widgets-open-folder")));
    }
    let credits = credits(widget.kind);
    if !credits.is_empty() {
        items.push(MenuItem::Separator);
        items.extend(
            credits
                .iter()
                .map(|&(url, name)| MenuItem::action(url, tr!("widgets-credit", name = name))),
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
    if let Some(name) = id.strip_prefix(SOURCE) {
        changed.source = match widget.kind {
            WidgetKind::Watchlist => stocks::with_toggled(widget.source, name),
            _ => name.to_owned().into(),
        };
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
        if id == FOLDER {
            return open_folder(widget.kind);
        }
        if id.starts_with("https://") {
            spawn(async move { bk::portal::open_uri(&id, false).await });
            return;
        }
        if let Some(choice) = choice(widget, &id) {
            chosen(choice);
        }
    };
    pop_up(items(widget, in_column, editing), pointer, chosen);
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
        let Some(Choice::Change(changed)) = choice(widget, "source/2 Asia/Seoul") else {
            panic!("the album is in the menu");
        };
        assert_eq!(changed.source.name(), "2 Asia/Seoul");
    }
}
