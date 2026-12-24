use std::path::PathBuf;

use bk::prelude::*;
use ctappearance::desktop_entry::DesktopEntry;
use cursetools::apps::{entry, generic_icon, themed_icon};

use crate::controls::{GRAY, app_icon};

#[derive(Clone, Debug, PartialEq)]
pub struct ListedApp {
    pub id: String,
    pub name: String,
    pub icon: Option<PathBuf>,
    pub file: PathBuf,
}

impl From<DesktopEntry> for ListedApp {
    fn from(entry: DesktopEntry) -> ListedApp {
        ListedApp {
            id: entry.id.trim_end_matches(".desktop").to_owned(),
            icon: entry
                .icon
                .as_deref()
                .and_then(themed_icon)
                .or_else(generic_icon),
            name: entry.name,
            file: entry.path,
        }
    }
}

pub fn named(id: &str) -> ListedApp {
    entry(id).map_or_else(
        || ListedApp {
            id: id.to_owned(),
            name: id.to_owned(),
            icon: generic_icon(),
            file: PathBuf::new(),
        },
        ListedApp::from,
    )
}

pub fn installed_except(left_out: &[String]) -> Vec<DesktopEntry> {
    let mut apps = cursetools::apps::installed();
    apps.retain(|app| {
        let id = app.id.trim_end_matches(".desktop");
        !left_out.iter().any(|left_out| left_out == id)
    });
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

pub fn app_row(app: &ListedApp) -> Row {
    let row = Row::new(app.name.clone());
    match &app.icon {
        Some(icon) => row.icon(app_icon(icon)),
        None => row.symbol(Symbol::SquareGrid, GRAY),
    }
}
