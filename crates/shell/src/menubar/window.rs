use std::fmt::Write;

use bk::extension::Runtime;
use bk::menu::{CheckState, MenuIcon, MenuItem, normalize_separators};
use config::Action;
use limitless::client::arrange::limitless_arrange_v1::limitless_arrange_v1::{
    Event, Layout, LimitlessArrangeV1,
};
use wayland_client::{Connection, Dispatch, QueueHandle};

use super::items::AppMenu;
use super::with_keys;
use crate::localize::tr;
use crate::shared::base::layer::Shell;
use crate::shared::base::toplevels::{Toplevel, app_windows};

const ARRANGE: &str = "arrange-";
pub const WINDOW: &str = "window:";
pub const CLOSE_WINDOW: &str = "close-window";
pub const BRING_ALL_TO_FRONT: &str = "bring-all-to-front";

pub fn arrangement(id: &str) -> Option<Layout> {
    Layout::try_from(id.strip_prefix(ARRANGE)?.parse::<u32>().ok()?).ok()
}

pub fn window_items(toplevels: &[Toplevel], app_id: &str, app_name: &str) -> Vec<MenuItem> {
    app_windows(toplevels, app_id)
        .map(|toplevel| {
            let title = toplevel.title();
            let label = if title.is_empty() {
                app_name.to_owned()
            } else {
                title
            };
            let check = match (toplevel.active, toplevel.minimized) {
                (true, _) => CheckState::Checkbox(true),
                (false, true) => CheckState::Minimized,
                (false, false) => CheckState::None,
            };
            MenuItem::action(format!("{WINDOW}{}", toplevel.key()), label).with_check(check)
        })
        .collect()
}

pub fn with_window_menu(
    mut menus: Vec<AppMenu>,
    layouts: Vec<MenuItem>,
    windows: Vec<MenuItem>,
) -> Vec<AppMenu> {
    let system_items = system_items().into_iter().chain(layouts);
    let is = |menu: &AppMenu, titles: [&str; 2]| titles.contains(&menu.title.as_str());
    if let Some(menu) = menus
        .iter_mut()
        .find(|menu| is(menu, [tr!("window"), "Window"]))
    {
        let size_group_end = menu
            .items
            .iter()
            .position(|item| *item == MenuItem::Separator)
            .unwrap_or(menu.items.len());
        menu.items
            .splice(size_group_end..size_group_end, system_items);
        if !windows.is_empty() {
            menu.items.push(MenuItem::Separator);
            menu.items.extend(windows);
        }
    } else {
        let help = menus
            .iter()
            .position(|menu| is(menu, [tr!("help"), "Help"]));
        let mut items = vec![
            with_keys(
                MenuItem::action("minimize", tr!("minimize")),
                Action::Minimize,
            ),
            arrange(Layout::Zoom, tr!("zoom"), Action::Zoom, None),
        ];
        items.extend(system_items);
        items.extend([
            MenuItem::Separator,
            MenuItem::action(CLOSE_WINDOW, tr!("close")),
            MenuItem::Separator,
            MenuItem::action(BRING_ALL_TO_FRONT, tr!("bring-all-to-front")),
            MenuItem::Separator,
        ]);
        items.extend(windows);
        normalize_separators(&mut items);
        let menu = AppMenu {
            id: None,
            title: tr!("window").into(),
            items,
        };
        menus.insert(help.unwrap_or(menus.len()), menu);
    }
    menus
}

fn system_items() -> [MenuItem; 5] {
    let divided = [[0.0, 0.0, 0.47, 1.0, 0.45], [0.53, 0.0, 0.47, 1.0, 0.45]];
    [
        arrange(Layout::Fill, tr!("fill"), Action::Fill, None),
        arrange(Layout::Center, tr!("center"), Action::Center, None),
        MenuItem::Separator,
        MenuItem::submenu(tr!("move-and-resize"), move_and_resize())
            .with_icon(icon(&[[0.0, 0.0, 0.5, 1.0, 1.0]])),
        MenuItem::submenu(
            tr!("full-screen-tile"),
            vec![
                arrange(
                    Layout::FullScreenLeft,
                    tr!("tile-left-of-screen"),
                    Action::SplitLeft,
                    None,
                ),
                arrange(
                    Layout::FullScreenRight,
                    tr!("tile-right-of-screen"),
                    Action::SplitRight,
                    None,
                ),
            ],
        )
        .with_icon(icon(&divided)),
    ]
}

fn move_and_resize() -> Vec<MenuItem> {
    let cell = |x: f32, y: f32, w: f32, h: f32| [x, y, w, h, 1.0];
    let pair = |front: [f32; 5], [x, y, w, h, _]: [f32; 5]| icon(&[front, [x, y, w, h, 0.45]]);
    let (left, right) = (cell(0.0, 0.0, 0.5, 1.0), cell(0.5, 0.0, 0.5, 1.0));
    let (top, bottom) = (cell(0.0, 0.0, 1.0, 0.5), cell(0.0, 0.5, 1.0, 0.5));
    let quarter = |x, y| cell(x, y, 0.5, 0.5);
    let with = |layout, label, action, shape: [f32; 5]| {
        arrange(layout, label, action, Some(icon(&[shape])))
    };
    vec![
        MenuItem::header(tr!("halves")),
        with(Layout::Left, tr!("left"), Action::TileLeft, left),
        with(Layout::Right, tr!("right"), Action::TileRight, right),
        with(Layout::Top, tr!("top"), Action::TileTop, top),
        with(Layout::Bottom, tr!("bottom"), Action::TileBottom, bottom),
        MenuItem::Separator,
        MenuItem::header(tr!("quarters")),
        with(
            Layout::TopLeft,
            tr!("top-left"),
            Action::TileTopLeft,
            quarter(0.0, 0.0),
        ),
        with(
            Layout::TopRight,
            tr!("top-right"),
            Action::TileTopRight,
            quarter(0.5, 0.0),
        ),
        with(
            Layout::BottomLeft,
            tr!("bottom-left"),
            Action::TileBottomLeft,
            quarter(0.0, 0.5),
        ),
        with(
            Layout::BottomRight,
            tr!("bottom-right"),
            Action::TileBottomRight,
            quarter(0.5, 0.5),
        ),
        MenuItem::Separator,
        MenuItem::header(tr!("arrange")),
        arrange(
            Layout::LeftRight,
            tr!("left-and-right"),
            Action::TileLeftRight,
            Some(pair(left, right)),
        ),
        arrange(
            Layout::RightLeft,
            tr!("right-and-left"),
            Action::TileRightLeft,
            Some(pair(right, left)),
        ),
        arrange(
            Layout::TopBottom,
            tr!("top-and-bottom"),
            Action::TileTopBottom,
            Some(pair(top, bottom)),
        ),
        arrange(
            Layout::BottomTop,
            tr!("bottom-and-top"),
            Action::TileBottomTop,
            Some(pair(bottom, top)),
        ),
        arrange(
            Layout::Quarters,
            tr!("in-quarters"),
            Action::TileQuarters,
            Some(icon(&[
                quarter(0.0, 0.0),
                [0.5, 0.0, 0.5, 0.5, 0.45],
                [0.0, 0.5, 0.5, 0.5, 0.45],
                quarter(0.5, 0.5),
            ])),
        ),
        MenuItem::Separator,
        arrange(
            Layout::Restore,
            tr!("return-to-previous-size"),
            Action::RestoreSize,
            None,
        ),
    ]
}

fn arrange(
    layout: Layout,
    label: &'static str,
    action: Action,
    icon: Option<MenuIcon>,
) -> MenuItem {
    let item = MenuItem::action(format!("{ARRANGE}{}", layout as u32), label);
    with_keys(item.with_icon(icon), action)
}

fn icon(cells: &[[f32; 5]]) -> MenuIcon {
    let mut svg = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">"#,
    );
    for [x, y, w, h, opacity] in cells {
        let _ = write!(
            svg,
            r#"<rect x="{}" y="{}" width="{}" height="{}" fill="currentColor" fill-opacity="{opacity}"/>"#,
            2.0 + 12.0 * x,
            3.0 + 10.0 * y,
            12.0 * w,
            10.0 * h,
        );
    }
    svg.push_str(r#"<rect x="1.25" y="2.25" width="13.5" height="11.5" rx="2.2" fill="none" stroke="currentColor" stroke-width="1.3"/></svg>"#);
    MenuIcon::svg(svg)
}

impl Dispatch<LimitlessArrangeV1, Shell> for Runtime {
    fn event(
        _: &mut Self,
        _: &LimitlessArrangeV1,
        _: Event,
        _: &Shell,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(title: &str, items: Vec<MenuItem>) -> AppMenu {
        AppMenu {
            id: None,
            title: title.into(),
            items,
        }
    }

    #[test]
    fn the_arrangements_join_an_apps_window_menu_after_its_size_group_or_a_new_one_before_help_that_ends_with_its_windows()
     {
        let size_group = vec![
            MenuItem::action("1", "Minimize"),
            MenuItem::Separator,
            MenuItem::action("2", "Bring All to Front"),
        ];
        let joined = with_window_menu(
            vec![menu("Fushi", Vec::new()), menu("Window", size_group)],
            vec![MenuItem::submenu(tr!("domain"), Vec::new())],
            Vec::new(),
        );
        let fill = format!("{ARRANGE}{}", Layout::Fill as u32);
        assert!(matches!(&joined[1].items[1], MenuItem::Action { id, .. } if *id == fill));
        assert_eq!(joined[1].items.len(), 4 + system_items().len());
        assert_eq!(
            joined[1].items[6..8],
            [
                MenuItem::submenu(tr!("domain"), Vec::new()),
                MenuItem::Separator
            ]
        );

        let added = with_window_menu(
            vec![menu("KCalc", Vec::new()), menu(tr!("help"), Vec::new())],
            Vec::new(),
            vec![MenuItem::action(format!("{WINDOW}1"), "KCalc")],
        );
        let titles: Vec<_> = added.iter().map(|menu| menu.title.as_str()).collect();
        assert_eq!(titles, ["KCalc", tr!("window"), tr!("help")]);
        let window = &added[1].items;
        assert_eq!(
            window.last(),
            Some(&MenuItem::action(format!("{WINDOW}1"), "KCalc"))
        );
        assert!(window.contains(&MenuItem::action(
            BRING_ALL_TO_FRONT,
            tr!("bring-all-to-front")
        )));
        assert_eq!(
            arrangement(&format!("{ARRANGE}{}", Layout::Quarters as u32)),
            Some(Layout::Quarters)
        );
        assert_eq!(arrangement("12"), None);
    }
}
