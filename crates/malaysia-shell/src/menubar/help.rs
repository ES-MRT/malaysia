use bk::menu::search::fold;
use bk::menu::{MenuItem, strip_mnemonic};

use super::items::AppMenu;
use crate::localize::tr;

pub fn with_help_menu(mut menus: Vec<AppMenu>, query: &str) -> Vec<AppMenu> {
    let results = results(&menus, query);
    let help = match menus
        .iter()
        .position(|menu| [tr!("help"), "Help"].contains(&menu.title.as_str()))
    {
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
    let mut found = Vec::new();
    for menu in menus {
        matching(&menu.items, &query, &mut found);
    }
    if found.is_empty() {
        found.push(MenuItem::placeholder(tr!("no-results")));
    }
    found
}

fn matching(items: &[MenuItem], query: &str, found: &mut Vec<MenuItem>) {
    for item in items {
        match item {
            MenuItem::Action { id, label, .. }
                if !id.is_empty() && fold(&strip_mnemonic(label)).contains(query) =>
            {
                found.push(item.clone())
            }
            MenuItem::Submenu { items, .. } => matching(items, query, found),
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
                MenuItem::action("1", "Save"),
                MenuItem::action("2", "Save as PDF"),
                MenuItem::Separator,
                MenuItem::action("3", "Manual"),
            ]
        );
        let none = with_help_menu(menus()[..1].to_vec(), "zzz");
        assert_eq!(
            none[1].items,
            [search, MenuItem::placeholder(tr!("no-results"))]
        );
    }
}
