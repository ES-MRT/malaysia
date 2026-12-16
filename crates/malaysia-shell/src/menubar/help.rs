use std::sync::OnceLock;

use bk::menu::search::fold;
use bk::menu::{MenuItem, strip_mnemonic};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use super::items::AppMenu;
use crate::localize::tr;

const PATH_SEPARATOR: &str = " ▸ ";

static HELP_REQUESTS: OnceLock<UnboundedSender<()>> = OnceLock::new();

pub(super) fn help_requests() -> UnboundedReceiver<()> {
    let (requests, received) = unbounded();
    let _ = HELP_REQUESTS.set(requests);
    received
}

pub(super) fn request_help() {
    if let Some(requests) = HELP_REQUESTS.get() {
        let _ = requests.unbounded_send(());
    }
}

pub(super) fn is_help(menu: &AppMenu) -> bool {
    [tr!("help"), "Help"].contains(&menu.title.as_str())
}

pub fn with_help_menu(mut menus: Vec<AppMenu>, query: &str) -> Vec<AppMenu> {
    let results = results(&menus, query);
    let help = match menus.iter().position(is_help) {
        Some(index) => index,
        None => {
            menus.push(AppMenu {
                id: None,
                title: tr!("help").into(),
                items: Vec::new(),
            });
            menus.len() - 1
        }
    };
    let items = &mut menus[help].items;
    let separated = !results.is_empty() && !items.is_empty();
    let head = std::iter::once(MenuItem::search(tr!("help-search")))
        .chain(results)
        .chain(separated.then_some(MenuItem::Separator));
    items.splice(0..0, head);
    menus
}

fn results(menus: &[AppMenu], query: &str) -> Vec<MenuItem> {
    let query = fold(query.trim());
    if query.is_empty() {
        return Vec::new();
    }
    let (mut menu_items, mut topics) = (Vec::new(), Vec::new());
    for menu in menus {
        let found = if is_help(menu) {
            &mut topics
        } else {
            &mut menu_items
        };
        matching(&menu.items, &query, &menu.title, found);
    }
    let mut found: Vec<MenuItem> = [
        (tr!("menu-items"), menu_items),
        (tr!("help-topics"), topics),
    ]
    .into_iter()
    .filter(|(_, found)| !found.is_empty())
    .flat_map(|(title, found)| std::iter::once(MenuItem::header(title)).chain(found))
    .collect();
    if found.is_empty() {
        found.push(MenuItem::placeholder(tr!("no-results")));
    }
    found
}

fn matching(items: &[MenuItem], query: &str, path: &str, found: &mut Vec<MenuItem>) {
    for item in items {
        match item {
            MenuItem::Action { id, label, .. }
                if !id.is_empty() && fold(&strip_mnemonic(label)).contains(query) =>
            {
                found.push(item.clone().with_badge(path.to_owned()))
            }
            MenuItem::Submenu { label, items, .. } => {
                let path = format!("{path}{PATH_SEPARATOR}{}", strip_mnemonic(label));
                matching(items, query, &path, found)
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_help_search_lists_every_action_whose_title_holds_the_query_above_the_help_items() {
        let menus = || {
            vec![
                AppMenu {
                    id: None,
                    title: "File".into(),
                    items: vec![
                        MenuItem::action("1", "Save"),
                        MenuItem::submenu("Export", vec![MenuItem::action("2", "Save as PDF")]),
                    ],
                },
                AppMenu {
                    id: None,
                    title: "Help".into(),
                    items: vec![MenuItem::action("3", "Manual")],
                },
            ]
        };
        let search = MenuItem::search(tr!("help-search"));
        let idle = with_help_menu(menus(), " ");
        assert_eq!(
            idle[1].items,
            [search.clone(), MenuItem::action("3", "Manual")]
        );
        let found = with_help_menu(menus(), "sáve");
        assert_eq!(
            found[1].items,
            [
                search.clone(),
                MenuItem::header(tr!("menu-items")),
                MenuItem::action("1", "Save").with_badge("File"),
                MenuItem::action("2", "Save as PDF").with_badge("File ▸ Export"),
                MenuItem::Separator,
                MenuItem::action("3", "Manual"),
            ]
        );
        let topic = with_help_menu(menus(), "manual");
        assert_eq!(
            topic[1].items[1..3],
            [
                MenuItem::header(tr!("help-topics")),
                MenuItem::action("3", "Manual").with_badge("Help"),
            ]
        );
        let none = with_help_menu(menus()[..1].to_vec(), "zzz");
        assert_eq!(
            none[1].items,
            [search, MenuItem::placeholder(tr!("no-results"))]
        );
    }
}
