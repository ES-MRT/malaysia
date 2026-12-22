use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use bk::menu::{MenuIcon, MenuItem};
use bk::symbol::Symbol;
use malaysia_config::{MenuBar, RECENT_ITEMS};
use serde::Deserialize;

use crate::apps::{App as DesktopApp, FUSHI};
use crate::haibara::{hits::file_icon, views::recent_files};
use crate::localize::tr;

const KEPT: usize = RECENT_ITEMS[RECENT_ITEMS.len() - 1] as usize;
pub const APP: &str = "app:";
pub const FILE: &str = "file:";
pub const SERVER: &str = "server:";
pub const CLEAR: &str = "clear-recent-items";
const RECENT_SERVERS: &str = "recent_servers";

#[derive(Debug, Default, PartialEq)]
pub struct Recents {
    apps: Vec<String>,
    cleared: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct FushiServers {
    recent_servers: Vec<String>,
}

fn file() -> Option<PathBuf> {
    Some(ctappearance::xdg::data_home()?.join("malaysia/recent-items"))
}

impl Recents {
    pub fn load() -> Self {
        let text = file()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .unwrap_or_default();
        Self::parse(&text)
    }

    fn parse(text: &str) -> Self {
        let mut recents = Self::default();
        for line in text.lines() {
            match line.split_once('\t') {
                Some(("app", id)) if recents.apps.len() < KEPT => recents.apps.push(id.to_owned()),
                Some(("cleared", at)) => recents.cleared = at.to_owned(),
                _ => {}
            }
        }
        recents
    }

    fn text(&self) -> String {
        let apps = self.apps.iter().map(|id| format!("app\t{id}\n"));
        std::iter::once(format!("cleared\t{}\n", self.cleared))
            .chain(apps)
            .collect()
    }

    fn save(&self) {
        let Some(file) = file() else { return };
        let saved = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| ctappearance::replace_file(&file, self.text().as_bytes(), 0o600));
        if let Err(error) = saved {
            eprintln!("the recent items were not saved: {error}");
        }
    }

    fn opened(&mut self, id: &str) -> bool {
        if id.is_empty()
            || id.contains(['\t', '\n'])
            || self.apps.first().is_some_and(|first| first == id)
        {
            return false;
        }
        self.apps.retain(|kept| kept != id);
        self.apps.insert(0, id.to_owned());
        self.apps.truncate(KEPT);
        true
    }
}

pub fn remember_opened<'a>(ids: impl Iterator<Item = &'a str>) {
    let mut recents = Recents::load();
    let mut changed = false;
    for id in ids {
        changed |= recents.opened(id);
    }
    if changed {
        recents.save();
    }
}

pub fn clear() {
    Recents {
        apps: Vec::new(),
        cleared: utc_stamp(SystemTime::now()),
    }
    .save();
    if let Err(error) = bk::app::set_default(FUSHI, RECENT_SERVERS, &Vec::<String>::new()) {
        eprintln!("Fushi's recent servers were not cleared: {error}");
    }
}

fn utc_stamp(at: SystemTime) -> String {
    let seconds = at
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let (days, time) = ((seconds / 86_400) as i64, seconds % 86_400);
    let era_days = days + 719_468;
    let era = era_days.div_euclid(146_097);
    let day_of_era = era_days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        time / 3600,
        time / 60 % 60,
        time % 60
    )
}

fn image(path: Option<PathBuf>) -> Option<MenuIcon> {
    path.and_then(|path| std::fs::read(path).ok())
        .map(|bytes| MenuIcon::Image(bytes.into()))
}

fn server_name(uri: &str) -> &str {
    let rest = uri.split_once("://").map_or(uri, |(_, rest)| rest);
    let host = rest.split('/').next().unwrap_or(rest);
    host.rsplit_once('@').map_or(host, |(_, host)| host)
}

pub fn items() -> Vec<MenuItem> {
    let recents = Recents::load();
    let shown = usize::from(MenuBar::load().recent_items);
    let apps = recents
        .apps
        .iter()
        .take(shown)
        .filter_map(|id| DesktopApp::find(id))
        .map(|app| {
            MenuItem::action(format!("{APP}{}", app.id), app.name.clone())
                .with_icon(image(app.icon()))
        })
        .collect();
    let documents = recent_files(None, &recents.cleared)
        .into_iter()
        .take(shown)
        .map(|path| {
            let name = file_name(&path);
            MenuItem::action(format!("{FILE}{}", path.display()), name)
                .with_icon(image(file_icon(&path, false)))
        })
        .collect();
    let servers = bk::app::load_defaults::<FushiServers>(FUSHI)
        .recent_servers
        .into_iter()
        .take(shown)
        .map(|uri| {
            MenuItem::action(format!("{SERVER}{uri}"), server_name(&uri).to_owned())
                .with_icon(MenuIcon::System(Symbol::Network))
        })
        .collect();
    sections(apps, documents, servers)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn sections(
    apps: Vec<MenuItem>,
    documents: Vec<MenuItem>,
    servers: Vec<MenuItem>,
) -> Vec<MenuItem> {
    let mut items = Vec::new();
    for (header, mut rows) in [
        (tr!("applications"), apps),
        (tr!("kind-documents"), documents),
        (tr!("servers"), servers),
    ] {
        if rows.is_empty() {
            continue;
        }
        rows.sort_by_cached_key(|row| row.label().unwrap_or_default().to_lowercase());
        items.push(MenuItem::header(header));
        items.extend(rows);
        items.push(MenuItem::Separator);
    }
    let any = !items.is_empty();
    items.push(MenuItem::action(CLEAR, tr!("clear-menu")).with_enabled(any));
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_opened_app_goes_first_once_and_the_list_keeps_the_most_a_menu_can_show() {
        let mut recents = Recents::default();
        for index in 0..KEPT + 2 {
            assert!(recents.opened(&format!("app{index}")));
        }
        assert_eq!(recents.apps.len(), KEPT);
        assert!(recents.opened("app5"));
        assert!(!recents.opened("app5"));
        assert!(!recents.opened(""));
        assert_eq!(
            recents.apps[..2],
            ["app5".to_owned(), format!("app{}", KEPT + 1)]
        );
        assert_eq!(Recents::parse(&recents.text()), recents);
    }

    #[test]
    fn the_clear_stamp_is_utc_and_sorts_with_recently_used_xbel_times() {
        let at = UNIX_EPOCH + std::time::Duration::from_secs(1_797_249_845);
        assert_eq!(utc_stamp(at), "2026-12-14T12:04:05Z");
        assert_eq!(utc_stamp(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        assert!("2026-12-14T12:04:06.000001Z" > utc_stamp(at).as_str());
        assert!("2026-12-14T12:04:04.999999Z" < utc_stamp(at).as_str());
    }

    #[test]
    fn a_server_shows_its_host() {
        assert_eq!(server_name("smb://ana@nas.local/Fotos"), "nas.local");
        assert_eq!(server_name("sftp://files.example.org"), "files.example.org");
    }

    #[test]
    fn each_kind_is_a_named_alphabetical_section_and_clear_menu_closes_the_list() {
        let row = |label: &'static str| MenuItem::action(label, label);
        let items = sections(
            vec![row("Notes"), row("calc")],
            Vec::new(),
            vec![row("nas")],
        );
        let labels: Vec<_> = items
            .iter()
            .map(|item| item.label().unwrap_or("-"))
            .collect();
        assert_eq!(
            labels,
            [
                tr!("applications"),
                "calc",
                "Notes",
                "-",
                tr!("servers"),
                "nas",
                "-",
                tr!("clear-menu")
            ]
        );
        assert_eq!(
            items
                .last()
                .map(|item| matches!(item, MenuItem::Action { enabled: true, .. })),
            Some(true)
        );
        let empty = sections(Vec::new(), Vec::new(), Vec::new());
        assert!(matches!(
            empty.as_slice(),
            [MenuItem::Action { enabled: false, .. }]
        ));
    }
}
