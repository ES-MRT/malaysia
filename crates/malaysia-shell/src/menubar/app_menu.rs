use std::cell::RefCell;
use std::collections::HashMap;

use bk::menu::MenuItem;

use freya_core::prelude::*;

use super::items::AppMenu;
use crate::apps::App as DesktopApp;
use crate::localize::tr;
use crate::toplevels::Toplevel;

pub(super) struct ActiveApp {
    id: String,
    name: String,
    installed: bool,
}

pub(super) fn active_app(
    toplevels: State<Vec<Toplevel>>,
    names: &RefCell<HashMap<String, (String, bool)>>,
) -> Option<ActiveApp> {
    let toplevels = toplevels.read();
    let id = toplevels
        .iter()
        .find(|toplevel| toplevel.active && !toplevel.app_id.is_empty())
        .map(|toplevel| &toplevel.app_id)?;
    let mut names = names.borrow_mut();
    let (name, installed) = names.entry(id.clone()).or_insert_with(|| {
        DesktopApp::find(id).map_or_else(|| (id.clone(), false), |app| (app.name, true))
    });
    Some(ActiveApp {
        id: id.clone(),
        name: name.clone(),
        installed: *installed,
    })
}

pub(super) const ABOUT_APP: &str = "about-app:";

pub(super) fn titled(app: ActiveApp, mut menus: Vec<AppMenu>) -> Vec<AppMenu> {
    let labels = [
        tr!("about-app", app = app.name.as_str()),
        tr!("about-word").to_owned(),
        format!("{}…", tr!("about-word")),
    ];
    let about = menus
        .iter_mut()
        .find_map(|menu| own_about(&mut menu.items, &labels));
    menus.retain(|menu| !menu.items.is_empty() || menu.title == app.name);
    if menus.first().is_none_or(|first| first.title != app.name) {
        let items = Vec::new();
        menus.insert(
            0,
            AppMenu {
                id: None,
                title: app.name.clone(),
                items,
            },
        );
    }
    let standard = app.installed.then(|| {
        MenuItem::action(
            format!("{ABOUT_APP}{}", app.id),
            tr!("about-app", app = app.name.as_str()),
        )
    });
    if let Some(about) = about.or(standard) {
        let items = &mut menus[0].items;
        if !items.is_empty() && !matches!(items[0], MenuItem::Separator) {
            items.insert(0, MenuItem::Separator);
        }
        items.insert(0, about);
    }
    menus
}

fn own_about(items: &mut Vec<MenuItem>, labels: &[String]) -> Option<MenuItem> {
    let index = items.iter().position(
        |item| matches!(item, MenuItem::Action { label, .. } if labels.iter().any(|about| about == label)),
    );
    let Some(index) = index else {
        let about = items.iter_mut().find_map(|item| match item {
            MenuItem::Submenu { items, .. } => own_about(items, labels),
            _ => None,
        });
        items.retain(|item| !matches!(item, MenuItem::Submenu { items, .. } if items.is_empty()));
        return about;
    };
    let about = items.remove(index);
    let separator_left = |at: Option<&MenuItem>| matches!(at, None | Some(MenuItem::Separator));
    if index < items.len()
        && matches!(items[index], MenuItem::Separator)
        && (index == 0 || separator_left(items.get(index - 1)))
    {
        items.remove(index);
    } else if index == items.len() && index > 0 && matches!(items[index - 1], MenuItem::Separator) {
        items.pop();
    }
    Some(about)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(items: &[MenuItem]) -> Vec<String> {
        items
            .iter()
            .map(|item| match item {
                MenuItem::Action { id, .. } => id.clone(),
                _ => "-".into(),
            })
            .collect()
    }

    #[test]
    fn the_app_menu_starts_with_the_apps_own_about_or_else_the_standard_panel() {
        let app = || ActiveApp {
            id: "org.x".into(),
            name: "X".into(),
            installed: true,
        };
        let about = MenuItem::action("9", tr!("about-app", app = "X"));
        let menu = |title: &str, items: Vec<MenuItem>| AppMenu {
            id: None,
            title: title.into(),
            items,
        };
        assert_eq!(
            ids(&titled(app(), Vec::new())[0].items),
            ["about-app:org.x"]
        );
        let own = titled(
            app(),
            vec![menu(
                "X",
                vec![
                    about.clone(),
                    MenuItem::Separator,
                    MenuItem::action("2", "Quit X"),
                ],
            )],
        );
        assert_eq!(ids(&own[0].items), ["9", "-", "2"]);
        let in_help = titled(
            app(),
            vec![
                menu("File", vec![MenuItem::action("1", "Open")]),
                menu(
                    "Help",
                    vec![
                        MenuItem::action("3", format!("{} Plugins", tr!("about-word"))),
                        MenuItem::Separator,
                        about,
                    ],
                ),
            ],
        );
        assert_eq!(in_help[0].title, "X");
        assert_eq!(ids(&in_help[0].items), ["9"]);
        assert_eq!(ids(&in_help[2].items), ["3"]);
        let unlisted = ActiveApp {
            installed: false,
            ..app()
        };
        assert!(titled(unlisted, Vec::new())[0].items.is_empty());
    }
}
