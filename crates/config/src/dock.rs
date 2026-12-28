use std::io;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Dock {
    pub persistent_apps: Vec<String>,
    #[serde(deserialize_with = "kept_folders")]
    pub persistent_others: Vec<KeptFolder>,
    #[serde(rename = "mineffect")]
    pub minimize_effect: MinimizeEffect,
    #[serde(deserialize_with = "icon_size")]
    pub tilesize: f32,
    pub magnification: bool,
    #[serde(deserialize_with = "icon_size")]
    pub largesize: f32,
    pub orientation: Orientation,
    pub minimize_to_application: bool,
    pub action_on_double_click: DoubleClickAction,
    pub autohide: bool,
    #[serde(deserialize_with = "seconds")]
    pub autohide_delay: f32,
    #[serde(deserialize_with = "seconds")]
    pub autohide_time_modifier: f32,
    pub launchanim: bool,
    pub show_process_indicators: bool,
    pub show_recents: bool,
    pub recent_apps: Vec<String>,
    pub switch_on_activate: bool,
    pub mru_spaces: bool,
    pub separate_spaces: bool,
    pub top_window_drag: bool,
    pub tile_by_edge_drag: bool,
    pub tile_by_menu_bar_drag: bool,
    pub tile_by_option_drag: bool,
}

impl Dock {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "persistent-apps",
            ValueKind::List,
            "Apps kept in the Dock, left to right, by app id (desktop entry name without .desktop).",
        ),
        Setting::new(
            "persistent-others",
            ValueKind::List,
            "Folders kept in the Dock after its separator, in order, each {path (~ allowed), sort: added, name, modified, created or kind, display-as: stack or folder, view: automatic, fan, grid or list}.",
        ),
        Setting::new(
            "mineffect",
            ValueKind::Choice(&["genie", "scale", "suck"]),
            "Animation of a window minimizing into the Dock.",
        ),
        Setting::new(
            "action-on-double-click",
            ValueKind::Choice(&["zoom", "minimize", "none"]),
            "What double-clicking a window's title bar does.",
        ),
        Setting::new(
            "tilesize",
            ValueKind::Number(
                *DOCK_ICON_SIZES.start() as f64,
                *DOCK_ICON_SIZES.end() as f64,
            ),
            "Size of the Dock's icons in points.",
        ),
        Setting::new(
            "magnification",
            ValueKind::Switch,
            "Dock icons grow under the pointer, up to largesize.",
        ),
        Setting::new(
            "largesize",
            ValueKind::Number(
                *DOCK_ICON_SIZES.start() as f64,
                *DOCK_ICON_SIZES.end() as f64,
            ),
            "Size in points of the icon under the pointer while magnification is on.",
        ),
        Setting::new(
            "orientation",
            ValueKind::Choice(&["left", "bottom", "right"]),
            "Edge of the screen the Dock sits on.",
        ),
        Setting::new(
            "minimize-to-application",
            ValueKind::Switch,
            "Minimized windows go into their app's icon instead of a place of their own at the Dock's end.",
        ),
        Setting::new(
            "autohide",
            ValueKind::Switch,
            "The Dock hides until the pointer reaches its edge of the screen.",
        ),
        Setting::new(
            "autohide-delay",
            ValueKind::Number(0.0, 10.0),
            "Seconds before a hidden Dock appears under the pointer.",
        ),
        Setting::new(
            "autohide-time-modifier",
            ValueKind::Number(0.0, 10.0),
            "Seconds the Dock takes to slide in or out while it hides.",
        ),
        Setting::new(
            "launchanim",
            ValueKind::Switch,
            "Apps bounce in the Dock while they open.",
        ),
        Setting::new(
            "show-process-indicators",
            ValueKind::Switch,
            "A dot under the Dock icon of each open app.",
        ),
        Setting::new(
            "show-recents",
            ValueKind::Switch,
            "The Dock shows recently used apps that are not kept in it.",
        ),
        Setting::new(
            "recent-apps",
            ValueKind::List,
            "Recently used apps the Dock shows; the Dock keeps this list itself.",
        )
        .read_only(),
        Setting::new(
            "switch-on-activate",
            ValueKind::Switch,
            "Switching to an app moves to a Space with its open windows.",
        ),
        Setting::new(
            "mru-spaces",
            ValueKind::Switch,
            "Spaces are rearranged by most recent use.",
        ),
        Setting::new(
            "separate-spaces",
            ValueKind::Switch,
            "Each display switches Spaces on its own.",
        ),
        Setting::new(
            "top-window-drag",
            ValueKind::Switch,
            "Dragging a window to the top of the screen opens Mission Control.",
        ),
        Setting::new(
            "tile-by-edge-drag",
            ValueKind::Switch,
            "Dragging a window to the left or right edge of the screen, or to a corner, tiles it.",
        ),
        Setting::new(
            "tile-by-menu-bar-drag",
            ValueKind::Switch,
            "Dragging a window to the menu bar fills the screen with it.",
        ),
        Setting::new(
            "tile-by-option-drag",
            ValueKind::Switch,
            "Holding Option (Alt) while dragging a window near an edge tiles it.",
        ),
    ];
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct KeptFolder {
    pub path: String,
    pub sort: StackSort,
    pub display_as: StackDisplay,
    pub view: StackView,
}

fn kept_folders<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<KeptFolder>, D::Error> {
    let entries = Vec::<toml::Value>::deserialize(deserializer)?;
    Ok(entries
        .into_iter()
        .map(|entry| match entry {
            toml::Value::Table(options) => crate::tolerant(options),
            entry => KeptFolder {
                path: entry.as_str().unwrap_or_default().to_owned(),
                ..KeptFolder::default()
            },
        })
        .filter(|folder| !folder.path.is_empty())
        .collect())
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum MinimizeEffect {
    #[default]
    Genie,
    Scale,
    Suck,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum DoubleClickAction {
    #[default]
    Zoom,
    Minimize,
    None,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum StackView {
    #[default]
    Automatic,
    Fan,
    Grid,
    List,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum StackDisplay {
    #[default]
    Stack,
    Folder,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum StackSort {
    #[default]
    Added,
    Name,
    Modified,
    Created,
    Kind,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Orientation {
    Left,
    #[default]
    Bottom,
    Right,
}

pub const DOCK_ICON_SIZES: std::ops::RangeInclusive<f32> = 16.0..=128.0;
const EXPANSION_ID: &str = "org.malaysia.Expansion";
const OLD_EXPANSION_ID: &str = "malaysia-expansion";

fn rename_expansion(table: &mut toml::Table) {
    if let Some(toml::Value::Array(apps)) = table.get_mut("persistent-apps") {
        apps.iter_mut()
            .filter(|app| app.as_str() == Some(OLD_EXPANSION_ID))
            .for_each(|app| *app = EXPANSION_ID.into());
    }
}

const DOWNLOADS: &str = "~/Downloads";
const SHARED_STACK_KEYS: [(&str, &str); 3] = [
    ("stack-sort", "sort"),
    ("stack-display-as", "display-as"),
    ("stack-view", "view"),
];

fn give_each_folder_its_options(table: &mut toml::Table) {
    let options: toml::Table = SHARED_STACK_KEYS
        .into_iter()
        .filter_map(|(shared, own)| Some((own.to_owned(), table.remove(shared)?)))
        .collect();
    if !options.is_empty() {
        table
            .entry("persistent-others")
            .or_insert_with(|| toml::Value::Array(vec![DOWNLOADS.into()]));
    }
    if let Some(toml::Value::Array(folders)) = table.get_mut("persistent-others") {
        for folder in folders.iter_mut().filter(|folder| folder.is_str()) {
            let mut kept = options.clone();
            kept.insert("path".to_owned(), folder.clone());
            *folder = toml::Value::Table(kept);
        }
    }
}

impl Default for Dock {
    fn default() -> Dock {
        Dock {
            persistent_apps: [
                "org.malaysia.Fushi",
                "org.malaysia.Apps",
                "foot",
                "org.malaysia.Settings",
            ]
            .map(str::to_owned)
            .into(),
            persistent_others: vec![KeptFolder {
                path: DOWNLOADS.to_owned(),
                ..KeptFolder::default()
            }],
            minimize_effect: MinimizeEffect::Genie,
            tilesize: 64.0,
            magnification: false,
            largesize: 128.0,
            orientation: Orientation::Bottom,
            minimize_to_application: false,
            action_on_double_click: DoubleClickAction::Zoom,
            autohide: false,
            autohide_delay: 0.2,
            autohide_time_modifier: 0.5,
            launchanim: true,
            show_process_indicators: true,
            show_recents: true,
            recent_apps: Vec::new(),
            switch_on_activate: true,
            mru_spaces: true,
            separate_spaces: true,
            top_window_drag: true,
            tile_by_edge_drag: true,
            tile_by_menu_bar_drag: true,
            tile_by_option_drag: true,
        }
    }
}

fn icon_size<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, DOCK_ICON_SIZES)
}

fn seconds<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, 0.0..=10.0)
}

impl Dock {
    pub fn load() -> Dock {
        crate::load("dock")
    }

    pub fn magnified_size(&self) -> f32 {
        match self.magnification {
            true => self.largesize.max(self.tilesize),
            false => self.tilesize,
        }
    }

    pub fn store(key: &str, value: impl Into<toml::Value>) -> io::Result<()> {
        crate::store("dock", key, value)
    }

    pub fn migrate() -> io::Result<()> {
        crate::edit("dock", |table| {
            rename_expansion(table);
            give_each_folder_its_options(table);
        })
    }

    pub fn store_folders(folders: Vec<KeptFolder>) -> io::Result<()> {
        let folders = toml::Value::try_from(folders).map_err(io::Error::other)?;
        Dock::store("persistent-others", folders)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_stay_between_16_and_128_and_a_bad_value_falls_back_alone() {
        let dock: Dock = crate::tolerant(
            "tilesize = 4\nlargesize = 900\nautohide = \"yes\"\nshow-recents = false"
                .parse()
                .unwrap(),
        );
        assert_eq!((dock.tilesize, dock.largesize), (16.0, 128.0));
        assert!(!dock.autohide);
        assert!(!dock.show_recents);
        let not_a_number: Dock = crate::tolerant("tilesize = nan".parse().unwrap());
        assert_eq!(not_a_number.tilesize, Dock::default().tilesize);
    }

    #[test]
    fn a_bad_value_falls_back_to_the_default_of_its_key() {
        let dock: Dock = crate::tolerant(
            "persistent-apps = \"foot\"\nlargesize = \"big\"\nlaunchanim = 3\nmineffect = \"scale\""
                .parse()
                .unwrap(),
        );
        assert_eq!(
            dock,
            Dock {
                minimize_effect: MinimizeEffect::Scale,
                ..Dock::default()
            }
        );
    }

    #[test]
    fn the_old_expansion_id_becomes_its_desktop_id_and_nothing_else_changes() {
        let mut table: toml::Table = "autohide = true\npersistent-apps = [\"foot\", \"malaysia-expansion\", \"org.malaysia.Fushi\"]\n[extra]\nkept = 1"
            .parse()
            .unwrap();
        let mut expected = table.clone();
        expected["persistent-apps"] =
            toml::Value::try_from(["foot", "org.malaysia.Expansion", "org.malaysia.Fushi"])
                .unwrap();
        rename_expansion(&mut table);
        assert_eq!(table, expected);
        rename_expansion(&mut table);
        assert_eq!(table, expected);
    }

    #[test]
    fn the_options_shared_by_every_folder_become_each_folders_own_once() {
        let migrated = |text: &str| {
            let mut table: toml::Table = text.parse().unwrap();
            give_each_folder_its_options(&mut table);
            let once = table.clone();
            give_each_folder_its_options(&mut table);
            assert_eq!(table, once);
            assert!(!table.contains_key("stack-sort"));
            crate::tolerant::<Dock>(table).persistent_others
        };
        let by_name = |path: &str| KeptFolder {
            path: path.to_owned(),
            sort: StackSort::Name,
            ..KeptFolder::default()
        };
        assert_eq!(
            migrated("stack-sort = \"name\"\npersistent-others = [\"~/a\", \"/b\"]"),
            [by_name("~/a"), by_name("/b")]
        );
        assert_eq!(migrated("stack-sort = \"name\""), [by_name(DOWNLOADS)]);
        assert_eq!(
            migrated("autohide = true"),
            Dock::default().persistent_others
        );
        assert_eq!(migrated("persistent-others = []"), []);
    }

    #[test]
    fn a_folder_with_a_bad_option_keeps_its_path_its_other_options_and_the_other_folders() {
        let dock: Dock = "persistent-others = [\"~/a\", { path = \"/b\", sort = \"size\", view = \"list\" }, { sort = \"name\" }, 3]"
            .parse()
            .map(crate::tolerant)
            .unwrap();
        let [a, b] = ["~/a", "/b"].map(|path| KeptFolder {
            path: path.to_owned(),
            ..KeptFolder::default()
        });
        let b = KeptFolder {
            view: StackView::List,
            ..b
        };
        assert_eq!(dock.persistent_others, [a, b]);
    }

    #[test]
    fn magnification_never_shrinks_an_icon() {
        let dock = Dock {
            magnification: true,
            tilesize: 100.0,
            largesize: 64.0,
            ..Dock::default()
        };
        assert_eq!(dock.magnified_size(), 100.0);
    }
}
