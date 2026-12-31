use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::LazyLock;

use bk::menu::{MenuItem, normalize_separators, strip_mnemonic};
use config::Action;
use futures_channel::mpsc::UnboundedReceiver;
use i18n_embed::LanguageLoader;
use i18n_embed::fluent::FluentLanguageLoader;

use super::items::AppMenu;
use super::with_keys;
use crate::localize::{LOADER, tr};
use crate::shared::base::apps::App as DesktopApp;
use crate::shared::base::bus::Requests;
use crate::shared::base::toplevels::Toplevel;

static ENGLISH: LazyLock<FluentLanguageLoader> =
    LazyLock::new(|| LOADER.select_languages(&[LOADER.fallback_language()]));

pub(super) struct ActiveApp {
    pub(super) id: String,
    pub(super) name: String,
    installed: bool,
}

pub(super) fn active_id(toplevels: &[Toplevel]) -> String {
    toplevels
        .iter()
        .find(|toplevel| toplevel.active && !toplevel.app_id.is_empty())
        .map_or_else(String::new, |toplevel| toplevel.app_id.clone())
}

pub(super) fn app_named(
    id: &str,
    names: &RefCell<HashMap<String, (String, bool)>>,
) -> Option<ActiveApp> {
    if id.is_empty() {
        return None;
    }
    let mut names = names.borrow_mut();
    let (name, installed) = names.entry(id.to_owned()).or_insert_with(|| {
        DesktopApp::find(id).map_or_else(|| (name_from_id(id), false), |app| (app.name, true))
    });
    Some(ActiveApp {
        id: id.to_owned(),
        name: name.clone(),
        installed: *installed,
    })
}

fn name_from_id(id: &str) -> String {
    let last = id.rsplit('.').next().unwrap_or(id);
    let mut chars = last.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

pub(super) const ABOUT_APP: &str = "about-app:";
pub(super) const HIDE_APP: &str = "hide-app";
pub(super) const HIDE_OTHERS: &str = "hide-others";
pub(super) const SHOW_ALL: &str = "show-all";
pub(super) const QUIT_APP: &str = "quit-app";

static KEYED_ITEMS: Requests<&'static str> = Requests::new();

pub(super) fn keyed_items() -> UnboundedReceiver<&'static str> {
    KEYED_ITEMS.receiver()
}

pub(super) fn choose_by_key(item: &'static str) {
    KEYED_ITEMS.send(item);
}

pub(super) fn standard_items(menus: &[AppMenu]) -> HashMap<&'static str, String> {
    let items = menus.first().map_or(&[][..], |menu| &menu.items);
    let chosen = |item: &MenuItem| match item {
        MenuItem::Action {
            id, enabled: true, ..
        } => Some(id.clone()),
        _ => None,
    };
    let named = |wanted: &str| items.iter().filter_map(chosen).find(|id| id == wanted);
    let hide = named(HIDE_APP);
    let quit = hide.as_ref().and(items.last()).and_then(chosen);
    [
        (HIDE_APP, hide),
        (HIDE_OTHERS, named(HIDE_OTHERS)),
        (QUIT_APP, quit),
    ]
    .into_iter()
    .filter_map(|(key, id)| Some((key, id?)))
    .collect()
}

pub(super) fn titled(app: ActiveApp, mut menus: Vec<AppMenu>) -> Vec<AppMenu> {
    let name = app.name.as_str();
    let filled_on_open: Vec<Option<String>> = menus
        .iter()
        .filter(|menu| menu.items.is_empty() && menu.id.is_some())
        .map(|menu| menu.id.clone())
        .collect();
    let about = take_own(
        &mut menus,
        &[
            tr!("about-app", app = name).as_str(),
            tr!("about-word"),
            ctappearance::tr!(ENGLISH, "about-app", app = name).as_str(),
            ctappearance::tr!(ENGLISH, "about-word"),
        ],
    );
    let settings = take_own(
        &mut menus,
        &[
            tr!("settings-word"),
            tr!("preferences-word"),
            tr!("configure-app", app = name).as_str(),
            ctappearance::tr!(ENGLISH, "settings-word"),
            ctappearance::tr!(ENGLISH, "preferences-word"),
            ctappearance::tr!(ENGLISH, "configure-app", app = name).as_str(),
        ],
    );
    let quit = take_own(
        &mut menus,
        &[
            tr!("quit"),
            tr!("quit-app", app = name).as_str(),
            tr!("exit-word"),
            ctappearance::tr!(ENGLISH, "quit"),
            ctappearance::tr!(ENGLISH, "quit-app", app = name).as_str(),
            ctappearance::tr!(ENGLISH, "exit-word"),
        ],
    );
    if let Some(first) = menus.first_mut().filter(|first| first.title.is_empty()) {
        first.title = app.name.clone();
    }
    menus.retain(|menu| {
        !menu.items.is_empty() || filled_on_open.contains(&menu.id) || menu.title == app.name
    });
    if menus.first().is_none_or(|first| first.title != app.name) {
        menus.insert(
            0,
            AppMenu {
                id: None,
                title: app.name.clone(),
                items: Vec::new(),
            },
        );
    }
    let standard_about = app.installed.then(|| {
        MenuItem::action(
            format!("{ABOUT_APP}{}", app.id),
            tr!("about-app", app = name),
        )
    });
    let settings = match settings {
        Some(settings) => relabelled(settings, tr!("settings-ellipsis")),
        None => MenuItem::action("", tr!("settings-ellipsis")).with_enabled(false),
    };
    let quit = relabelled(
        quit.unwrap_or_else(|| MenuItem::action(QUIT_APP, "")),
        tr!("quit-app", app = name),
    );
    let quit = match &quit {
        MenuItem::Action { shortcut: None, .. } => with_keys(quit, Action::QuitApp),
        _ => quit,
    };
    let hide = tr!("hide-app", app = name);
    let english_hide = ctappearance::tr!(ENGLISH, "hide-app", app = name);
    let standard = [
        hide.as_str(),
        english_hide.as_str(),
        tr!("hide-others"),
        ctappearance::tr!(ENGLISH, "hide-others"),
        tr!("show-all"),
        ctappearance::tr!(ENGLISH, "show-all"),
        tr!("services"),
        ctappearance::tr!(ENGLISH, "services"),
    ];
    let mut own = std::mem::take(&mut menus[0].items);
    own.retain(|item| !item.label().is_some_and(|label| named(label, &standard)));
    let about = about.map(|about| relabelled(about, tr!("about-app", app = name)));
    let mut items: Vec<MenuItem> = about.or(standard_about).into_iter().collect();
    items.extend([MenuItem::Separator, settings]);
    items.extend(own);
    items.extend([
        MenuItem::Separator,
        MenuItem::submenu(
            tr!("services"),
            vec![MenuItem::placeholder(tr!("no-services"))],
        ),
        MenuItem::Separator,
        with_keys(
            MenuItem::action(HIDE_APP, tr!("hide-app", app = name)),
            Action::HideApp,
        ),
        with_keys(
            MenuItem::action(HIDE_OTHERS, tr!("hide-others")),
            Action::HideOthers,
        ),
        MenuItem::action(SHOW_ALL, tr!("show-all")),
        MenuItem::Separator,
        quit,
    ]);
    normalize_separators(&mut items);
    menus[0].items = items;
    menus
}

pub(super) fn relabelled(mut item: MenuItem, new: impl Into<Cow<'static, str>>) -> MenuItem {
    if let MenuItem::Action { label, .. } = &mut item {
        *label = new.into();
    }
    item
}

fn named(label: &str, words: &[&str]) -> bool {
    let label = strip_mnemonic(label);
    words.contains(&label.trim_end_matches(['…', '.']))
}

fn take_own(menus: &mut [AppMenu], words: &[&str]) -> Option<MenuItem> {
    menus
        .iter_mut()
        .find_map(|menu| take_from(&mut menu.items, words))
}

fn take_from(items: &mut Vec<MenuItem>, words: &[&str]) -> Option<MenuItem> {
    let index = items
        .iter()
        .position(|item| matches!(item, MenuItem::Action { label, .. } if named(label, words)));
    let Some(index) = index else {
        return items
            .iter_mut()
            .enumerate()
            .find_map(|(index, item)| {
                let MenuItem::Submenu { items: inner, .. } = item else {
                    return None;
                };
                let own = take_from(inner, words)?;
                Some((index, inner.is_empty(), own))
            })
            .map(|(index, emptied, own)| {
                if emptied {
                    items.remove(index);
                }
                own
            });
    };
    let own = items.remove(index);
    normalize_separators(items);
    Some(own)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(items: &[MenuItem]) -> Vec<String> {
        items
            .iter()
            .map(|item| match item {
                MenuItem::Action { id, .. } => id.clone(),
                MenuItem::Submenu { .. } => ">".into(),
                _ => "-".into(),
            })
            .collect()
    }

    fn menu(title: &str, items: Vec<MenuItem>) -> AppMenu {
        AppMenu {
            id: None,
            title: title.into(),
            items,
        }
    }

    fn app() -> ActiveApp {
        ActiveApp {
            id: "org.x".into(),
            name: "X".into(),
            installed: true,
        }
    }

    #[test]
    fn an_app_without_a_desktop_file_is_named_after_the_last_part_of_its_id() {
        assert_eq!(name_from_id("org.xfce.mousepad"), "Mousepad");
        assert_eq!(name_from_id("chromium-browser"), "Chromium-browser");
        assert_eq!(name_from_id(""), "");
    }

    #[test]
    fn the_app_menu_is_appkits_with_the_apps_own_about_settings_and_quit_moved_into_it() {
        let standard = ["-", ">", "-", HIDE_APP, HIDE_OTHERS, SHOW_ALL, "-"];
        let fallback = titled(app(), Vec::new());
        let mut expected = vec!["about-app:org.x", "-", ""];
        expected.extend(standard);
        expected.push(QUIT_APP);
        assert_eq!(ids(&fallback[0].items), expected);

        let about = MenuItem::action("9", tr!("about-app", app = "X"));
        let own = titled(
            app(),
            vec![
                menu("File", vec![MenuItem::action("1", "Open")]),
                menu(
                    "Edit",
                    vec![
                        MenuItem::action("5", format!("{}…", tr!("preferences-word"))),
                        MenuItem::Separator,
                        MenuItem::action("2", tr!("quit")),
                    ],
                ),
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
        let titles: Vec<_> = own.iter().map(|menu| menu.title.as_str()).collect();
        assert_eq!(titles, ["X", "File", "Help"]);
        let mut expected = vec!["9", "-", "5"];
        expected.extend(standard);
        expected.push("2");
        assert_eq!(ids(&own[0].items), expected);
        assert_eq!(own[0].items[2].label(), Some(tr!("settings-ellipsis")));
        assert_eq!(
            own[0].items.last().and_then(MenuItem::label),
            Some(tr!("quit-app", app = "X").as_str())
        );
        assert_eq!(ids(&own[2].items), ["3"]);
        assert_eq!(standard_items(&fallback)[QUIT_APP], QUIT_APP);
        assert_eq!(standard_items(&own)[QUIT_APP], "2");
        assert_eq!(standard_items(&own)[HIDE_APP], HIDE_APP);
        assert!(standard_items(&[menu("Edit", vec![MenuItem::action("7", "Copy")])]).is_empty());

        let unlisted = ActiveApp {
            installed: false,
            ..app()
        };
        assert_eq!(ids(&titled(unlisted, Vec::new())[0].items)[0], "");
    }

    #[test]
    fn an_apps_own_services_hide_and_show_all_do_not_double_the_standard_ones() {
        let own = titled(
            app(),
            vec![menu(
                "X",
                vec![
                    MenuItem::action("1", "About X"),
                    MenuItem::action("2", "Check for Updates"),
                    MenuItem::submenu("Services", Vec::new()),
                    MenuItem::Separator,
                    MenuItem::action("3", "Hide X"),
                    MenuItem::action("4", "Hide Others"),
                    MenuItem::action("5", "Show All"),
                    MenuItem::Separator,
                    MenuItem::action("6", "Quit X"),
                ],
            )],
        );
        let standard = ["1", "-", "", "2", "-", ">", "-"];
        let standard = standard
            .into_iter()
            .chain([HIDE_APP, HIDE_OTHERS, SHOW_ALL, "-", "6"]);
        assert_eq!(ids(&own[0].items), standard.collect::<Vec<_>>());
    }

    #[test]
    fn an_english_apps_about_settings_and_exit_move_to_the_app_menu_in_any_language() {
        let english = titled(
            app(),
            vec![
                menu(
                    "File",
                    vec![MenuItem::action("1", "Open"), MenuItem::action("2", "Exit")],
                ),
                menu("Edit", vec![MenuItem::action("3", "Settings…")]),
                menu("Help", vec![MenuItem::action("4", "About")]),
            ],
        );
        let own = ids(&english[0].items);
        assert_eq!(own[..3], ["4", "-", "3"]);
        assert_eq!(own.last().map(String::as_str), Some("2"));
        let titles: Vec<_> = english.iter().map(|menu| menu.title.as_str()).collect();
        assert_eq!(titles, ["X", "File"]);
    }

    #[test]
    fn a_menu_filled_only_when_it_opens_stays_and_one_emptied_by_the_app_menu_goes() {
        let with_id = |id: &str, title: &str, items| AppMenu {
            id: Some(id.into()),
            ..menu(title, items)
        };
        let menus = titled(
            app(),
            vec![
                with_id(
                    "1",
                    "File",
                    vec![
                        MenuItem::submenu("Recent", Vec::new()),
                        MenuItem::submenu("Exit", vec![MenuItem::action("4", tr!("quit"))]),
                    ],
                ),
                with_id("2", "Selection", Vec::new()),
                with_id("3", "Tools", vec![MenuItem::action("5", tr!("about-word"))]),
            ],
        );
        let titles: Vec<_> = menus.iter().map(|menu| menu.title.as_str()).collect();
        assert_eq!(titles, ["X", "File", "Selection"]);
        assert_eq!(ids(&menus[1].items), [">"]);
    }
}
