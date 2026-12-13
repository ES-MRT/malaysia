use std::cell::RefCell;
use std::collections::HashMap;

use super::Bar;
use super::items::AppMenu;
use crate::apps::App as DesktopApp;

impl Bar {
    pub(super) fn active_app(&self, names: &RefCell<HashMap<String, String>>) -> Option<String> {
        let toplevels = self.0.toplevels.read();
        let id = toplevels
            .iter()
            .find(|toplevel| toplevel.active && !toplevel.app_id.is_empty())
            .map(|toplevel| &toplevel.app_id)?;
        let mut names = names.borrow_mut();
        let name = names
            .entry(id.clone())
            .or_insert_with(|| DesktopApp::find(id).map_or_else(|| id.clone(), |app| app.name));
        Some(name.clone())
    }
}

pub(super) fn titled(name: String, mut menus: Vec<AppMenu>) -> Vec<AppMenu> {
    if menus.first().is_none_or(|first| first.title != name) {
        let items = Vec::new();
        menus.insert(0, AppMenu { title: name, items });
    }
    menus
}
