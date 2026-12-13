use bk::menu::MenuItem;
use bk::symbol::Symbol;

use crate::localize::tr;

pub(super) const SYSTEM_SYMBOL: Symbol = Symbol::DesktopComputer;

pub(super) fn system_items() -> Vec<MenuItem> {
    let pending = |id: &str, title: &'static str| MenuItem::action(id, title).with_enabled(false);
    vec![
        pending("about", tr!("about")),
        MenuItem::Separator,
        pending("settings", tr!("settings")),
        MenuItem::Separator,
        pending("sleep", tr!("sleep")),
        pending("restart", tr!("restart")),
        pending("shut-down", tr!("shut-down")),
    ]
}
