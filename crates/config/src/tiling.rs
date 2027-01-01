use std::io;
use std::path::Path;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Tiling {
    pub automatic: bool,
    #[serde(deserialize_with = "tiled_layout")]
    pub layout: SpaceLayout,
    #[serde(deserialize_with = "main_width")]
    pub main_width: f32,
    pub main_beside_tabs: bool,
    pub new_windows: NewWindows,
    pub chosen_by: ChosenBy,
    #[serde(deserialize_with = "crate::valid_items")]
    pub own_layouts: Vec<LayoutRule>,
    #[serde(deserialize_with = "crate::valid_items")]
    pub rules: Vec<LayoutRule>,
    #[serde(deserialize_with = "gap")]
    pub window_gap: u8,
    #[serde(deserialize_with = "gap")]
    pub edge_gap: u8,
    pub lone_window_without_gaps: bool,
    pub border: bool,
    #[serde(deserialize_with = "border_width")]
    pub border_width: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_color: Option<[f32; 3]>,
    pub dim_inactive: bool,
    pub focus_follows_pointer: bool,
    pub title_bars: bool,
    pub window_buttons: bool,
    pub tab_bar: TabBarPlace,
    pub tab_buttons: TabButtons,
    #[serde(deserialize_with = "crate::valid_items")]
    pub apps: Vec<AppRule>,
}

pub const MAIN_WIDTHS: std::ops::RangeInclusive<f32> = 0.3..=0.75;
pub const MAX_DESKTOPS: usize = 16;
pub const WINDOW_GAPS: std::ops::RangeInclusive<u8> = 0..=40;
pub const BORDER_WIDTHS: std::ops::RangeInclusive<u8> = 1..=8;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SpaceLayout {
    #[default]
    Floating,
    MainAndStack,
    Columns,
    Grid,
    Spiral,
    Ribbon,
    Tabs,
    FloatingTabs,
    OneAtATime,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum NewWindows {
    #[default]
    AtTheEnd,
    AsMain,
    AfterActive,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ChosenBy {
    General,
    #[default]
    Individual,
    Rules,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TabBarPlace {
    #[default]
    Above,
    Below,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TabButtons {
    #[default]
    Fixed,
    ActiveTab,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub struct LayoutRule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop: Option<u32>,
    pub layout: SpaceLayout,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub struct AppRule {
    pub app: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub loose: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_color: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_buttons: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_bar: Option<bool>,
}

impl SpaceLayout {
    pub const fn symbol(self) -> &'static str {
        match self {
            SpaceLayout::Floating => include_str!("symbols/layout-floating.svg"),
            SpaceLayout::MainAndStack => include_str!("symbols/layout-main-and-stack.svg"),
            SpaceLayout::Columns => include_str!("symbols/layout-columns.svg"),
            SpaceLayout::Grid => include_str!("symbols/layout-grid.svg"),
            SpaceLayout::Spiral => include_str!("symbols/layout-spiral.svg"),
            SpaceLayout::Ribbon => include_str!("symbols/layout-ribbon.svg"),
            SpaceLayout::Tabs => include_str!("symbols/layout-tabs.svg"),
            SpaceLayout::FloatingTabs => include_str!("symbols/layout-floating-tabs.svg"),
            SpaceLayout::OneAtATime => include_str!("symbols/layout-one-at-a-time.svg"),
        }
    }

    pub const ALL: [SpaceLayout; 9] = [
        SpaceLayout::Floating,
        SpaceLayout::MainAndStack,
        SpaceLayout::Columns,
        SpaceLayout::Grid,
        SpaceLayout::Spiral,
        SpaceLayout::Ribbon,
        SpaceLayout::Tabs,
        SpaceLayout::FloatingTabs,
        SpaceLayout::OneAtATime,
    ];

    pub fn key(self) -> &'static str {
        match self {
            SpaceLayout::Floating => "floating",
            SpaceLayout::MainAndStack => "main-and-stack",
            SpaceLayout::Columns => "columns",
            SpaceLayout::Grid => "grid",
            SpaceLayout::Spiral => "spiral",
            SpaceLayout::Ribbon => "ribbon",
            SpaceLayout::Tabs => "tabs",
            SpaceLayout::FloatingTabs => "floating-tabs",
            SpaceLayout::OneAtATime => "one-at-a-time",
        }
    }

    pub fn from_key(key: &str) -> Option<SpaceLayout> {
        SpaceLayout::ALL
            .into_iter()
            .find(|layout| layout.key() == key)
    }
}

impl LayoutRule {
    fn covers(&self, display: &str, desktop: u32) -> bool {
        self.display.as_deref().is_none_or(|own| own == display)
            && self.desktop.is_none_or(|own| own == desktop)
    }

    fn precision(&self) -> (bool, bool) {
        (self.display.is_some(), self.desktop.is_some())
    }
}

fn most_precise(rules: &[LayoutRule], display: &str, desktop: u32) -> Option<SpaceLayout> {
    let covering = rules.iter().filter(|rule| rule.covers(display, desktop));
    covering
        .max_by_key(|rule| rule.precision())
        .map(|rule| rule.layout)
}

fn with_own(rules: &[LayoutRule], own: LayoutRule, kept: bool) -> Vec<LayoutRule> {
    let same = |rule: &&LayoutRule| rule.display == own.display && rule.desktop == own.desktop;
    let mut rules: Vec<_> = rules.iter().filter(|rule| !same(rule)).cloned().collect();
    rules.extend(kept.then_some(own));
    rules
}

impl Tiling {
    pub const DOMAIN: &str = "tiling";

    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "automatic",
            ValueKind::Switch,
            "Domains arrange their windows by themselves, with layout; off, they start as Floating, where windows are moved by hand.",
        ),
        Setting::new(
            "layout",
            ValueKind::Choice(&[
                "main-and-stack",
                "columns",
                "grid",
                "spiral",
                "ribbon",
                "tabs",
                "floating-tabs",
                "one-at-a-time",
            ]),
            "How a domain that tiles arranges its windows, unless it has a layout of its own.",
        ),
        Setting::new(
            "main-width",
            ValueKind::Number(*MAIN_WIDTHS.start() as f64, *MAIN_WIDTHS.end() as f64),
            "Share of the display's width that the main window takes in main-and-stack and tabs.",
        ),
        Setting::new(
            "main-beside-tabs",
            ValueKind::Switch,
            "In tabs, one main window stays beside the tabs; off, every window is a tab.",
        ),
        Setting::new(
            "new-windows",
            ValueKind::Choice(&["at-the-end", "as-main", "after-active"]),
            "Where a new window goes among those of its domain.",
        ),
        Setting::new(
            "chosen-by",
            ValueKind::Choice(&["general", "individual", "rules"]),
            "Who chooses a domain's layout: general is one for all, individual lets each have its own in own-layouts, rules reads rules.",
        ),
        Setting::new(
            "own-layouts",
            ValueKind::List,
            "Domains with a layout of their own while chosen-by is individual, each {display, desktop: its number, layout}; the desktop keeps this list as domains move.",
        ),
        Setting::new(
            "rules",
            ValueKind::List,
            "Layouts by rule while chosen-by is rules, each {display, desktop: its number, layout}; without display or desktop it covers them all, and the most precise one wins.",
        ),
        Setting::new(
            "window-gap",
            ValueKind::Integer(*WINDOW_GAPS.start() as i64, *WINDOW_GAPS.end() as i64),
            "Points between two tiled windows.",
        ),
        Setting::new(
            "edge-gap",
            ValueKind::Integer(*WINDOW_GAPS.start() as i64, *WINDOW_GAPS.end() as i64),
            "Points between the tiled windows and the edges of the display, the frame included.",
        ),
        Setting::new(
            "lone-window-without-gaps",
            ValueKind::Switch,
            "A tiled window alone in its domain takes the whole work area.",
        ),
        Setting::new(
            "border",
            ValueKind::Switch,
            "A colored border goes around the active window of a domain that tiles, loose windows too.",
        ),
        Setting::new(
            "border-width",
            ValueKind::Integer(*BORDER_WIDTHS.start() as i64, *BORDER_WIDTHS.end() as i64),
            "Width of that border in points.",
        ),
        Setting::new(
            "border-color",
            ValueKind::Color,
            "Color of that border; unset, the accent color.",
        ),
        Setting::new(
            "dim-inactive",
            ValueKind::Switch,
            "The windows of a domain that tiles are darker while they are not active.",
        ),
        Setting::new(
            "focus-follows-pointer",
            ValueKind::Switch,
            "A tiled window becomes active when the pointer enters it.",
        ),
        Setting::new(
            "title-bars",
            ValueKind::Switch,
            "Tiled windows keep the title bar that Malaysia draws.",
        ),
        Setting::new(
            "window-buttons",
            ValueKind::Switch,
            "The windows of a domain that tiles, loose ones too, keep their close, minimize and zoom buttons.",
        ),
        Setting::new(
            "tab-bar",
            ValueKind::Choice(&["above", "below"]),
            "Side of the window where a group of tabs has its bar.",
        ),
        Setting::new(
            "tab-buttons",
            ValueKind::Choice(&["fixed", "active-tab"]),
            "Where a group of tabs has its window buttons: at the left end of the bar, for the whole group, or inside the active tab, for its window.",
        ),
        Setting::new(
            "apps",
            ValueKind::List,
            "Rules for one app in the domains that tile, each {app, loose, border, border-color, window-buttons, title-bar}; app is its id, or the program or the file that its command opens; loose, its windows never tile; the rest, when missing, are as in the other apps.",
        ),
    ];

    pub fn load() -> Tiling {
        crate::load(Tiling::DOMAIN)
    }

    pub fn general(&self) -> SpaceLayout {
        match self.automatic {
            true => self.layout,
            false => SpaceLayout::Floating,
        }
    }

    pub fn own_layout(&self, display: &str, desktop: u32) -> Option<SpaceLayout> {
        match self.chosen_by {
            ChosenBy::General => None,
            ChosenBy::Individual => most_precise(&self.own_layouts, display, desktop),
            ChosenBy::Rules => most_precise(&self.rules, display, desktop),
        }
    }

    pub fn layout_of(&self, display: &str, desktop: u32) -> SpaceLayout {
        self.own_layout(display, desktop)
            .unwrap_or_else(|| self.general())
    }

    pub fn with_layout(&self, display: &str, desktop: u32, layout: SpaceLayout) -> Tiling {
        let own = LayoutRule {
            display: Some(display.to_owned()),
            desktop: Some(desktop),
            layout,
        };
        let mut chosen = self.clone();
        match self.chosen_by {
            ChosenBy::General => {
                chosen.automatic = layout != SpaceLayout::Floating;
                if chosen.automatic {
                    chosen.layout = layout;
                }
            }
            ChosenBy::Individual => {
                let differs = layout != self.general();
                chosen.own_layouts = with_own(&self.own_layouts, own, differs);
            }
            ChosenBy::Rules => {
                let others = with_own(&self.rules, own.clone(), false);
                let without_it = most_precise(&others, display, desktop);
                let differs = without_it.unwrap_or_else(|| self.general()) != layout;
                chosen.rules = with_own(&others, own, differs);
            }
        }
        chosen
    }

    pub fn choose(&self, display: &str, desktop: u32, layout: SpaceLayout) -> io::Result<()> {
        let chosen = self.with_layout(display, desktop, layout);
        if chosen.layout != self.layout {
            crate::store(Tiling::DOMAIN, "layout", chosen.layout.key())?;
        }
        if chosen.automatic != self.automatic {
            crate::store(Tiling::DOMAIN, "automatic", chosen.automatic)?;
        }
        if chosen.own_layouts != self.own_layouts {
            Tiling::store_own_layouts(&chosen.own_layouts)?;
        }
        if chosen.rules != self.rules {
            Tiling::store_rules(&chosen.rules)?;
        }
        Ok(())
    }

    pub fn store_own_layouts(layouts: &[LayoutRule]) -> io::Result<()> {
        store_rules("own-layouts", layouts)
    }

    pub fn store_rules(rules: &[LayoutRule]) -> io::Result<()> {
        store_rules("rules", rules)
    }

    pub fn desktops_are_numbered_by_rule(&self) -> bool {
        self.chosen_by == ChosenBy::Rules && self.rules.iter().any(|rule| rule.desktop.is_some())
    }

    pub fn rule_of(&self, app_id: &str, command: &[String]) -> Option<usize> {
        let by_id = |rule: &AppRule| !app_id.is_empty() && rule.app == app_id;
        let named = self.apps.iter().position(by_id);
        named.or_else(|| self.apps.iter().position(|rule| rule.opens(command)))
    }

    pub fn store_apps(apps: &[AppRule]) -> io::Result<()> {
        store_rules("apps", apps)
    }
}

impl AppRule {
    fn opens(&self, command: &[String]) -> bool {
        let app = self.app.as_str();
        opened_by(command.iter().map(String::as_str))
            .any(|opened| [opened, file_name(opened)].contains(&app) || file_name(app) == opened)
    }
}

fn file_name(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
}

pub fn opened_by<'a>(command: impl Iterator<Item = &'a str>) -> impl Iterator<Item = &'a str> {
    let mut command = command.peekable();
    let program = command.next();
    let file = command.find(|argument| !argument.starts_with('-'));
    program.into_iter().chain(file)
}

fn store_rules(key: &str, rules: &[impl Serialize]) -> io::Result<()> {
    let rules = toml::Value::try_from(rules).map_err(io::Error::other)?;
    crate::store(Tiling::DOMAIN, key, rules)
}

fn tiled_layout<'de, D: Deserializer<'de>>(deserializer: D) -> Result<SpaceLayout, D::Error> {
    match SpaceLayout::deserialize(deserializer)? {
        SpaceLayout::Floating => Err(serde::de::Error::custom("not a tiled layout")),
        layout => Ok(layout),
    }
}

fn main_width<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, MAIN_WIDTHS)
}

fn gap<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    Ok(u8::deserialize(deserializer)?.min(*WINDOW_GAPS.end()))
}

fn border_width<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    let width = u8::deserialize(deserializer)?;
    Ok(width.clamp(*BORDER_WIDTHS.start(), *BORDER_WIDTHS.end()))
}

impl Default for Tiling {
    fn default() -> Tiling {
        Tiling {
            automatic: false,
            layout: SpaceLayout::MainAndStack,
            main_width: 0.55,
            main_beside_tabs: true,
            new_windows: NewWindows::AtTheEnd,
            chosen_by: ChosenBy::Individual,
            own_layouts: Vec::new(),
            rules: Vec::new(),
            window_gap: 10,
            edge_gap: 18,
            lone_window_without_gaps: true,
            border: true,
            border_width: 3,
            border_color: None,
            dim_inactive: false,
            focus_follows_pointer: false,
            title_bars: true,
            window_buttons: true,
            tab_bar: TabBarPlace::Above,
            tab_buttons: TabButtons::Fixed,
            apps: [
                "org.malaysia.Settings",
                "org.gnome.Calculator",
                "org.kde.kcalc",
            ]
            .map(|app| AppRule {
                app: app.to_owned(),
                loose: true,
                ..AppRule::default()
            })
            .into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(display: Option<&str>, desktop: Option<u32>, layout: SpaceLayout) -> LayoutRule {
        LayoutRule {
            display: display.map(str::to_owned),
            desktop,
            layout,
        }
    }

    #[test]
    fn every_layout_has_the_key_that_its_file_uses() {
        for layout in SpaceLayout::ALL {
            let written = toml::Value::try_from(layout).unwrap();
            assert_eq!(written.as_str(), Some(layout.key()));
            assert_eq!(SpaceLayout::from_key(layout.key()), Some(layout));
        }
    }

    #[test]
    fn a_domain_starts_floating_until_tiling_is_automatic_and_its_own_layout_comes_first() {
        let mut tiling = Tiling::default();
        assert_eq!(tiling.layout_of("DP-1", 1), SpaceLayout::Floating);
        tiling.automatic = true;
        assert_eq!(tiling.layout_of("DP-1", 1), SpaceLayout::MainAndStack);
        tiling.own_layouts = vec![rule(Some("DP-1"), Some(2), SpaceLayout::Floating)];
        assert_eq!(tiling.layout_of("DP-1", 2), SpaceLayout::Floating);
        assert_eq!(tiling.layout_of("eDP-1", 2), SpaceLayout::MainAndStack);
        tiling.chosen_by = ChosenBy::General;
        assert_eq!(tiling.layout_of("DP-1", 2), SpaceLayout::MainAndStack);
    }

    #[test]
    fn the_rule_that_names_display_and_desktop_wins_then_the_display_then_the_desktop() {
        let tiling = Tiling {
            chosen_by: ChosenBy::Rules,
            rules: vec![
                rule(None, Some(2), SpaceLayout::Spiral),
                rule(Some("DP-1"), Some(2), SpaceLayout::Grid),
                rule(Some("DP-1"), None, SpaceLayout::Columns),
            ],
            ..Tiling::default()
        };
        assert_eq!(tiling.layout_of("DP-1", 2), SpaceLayout::Grid);
        assert_eq!(tiling.layout_of("DP-1", 3), SpaceLayout::Columns);
        assert_eq!(tiling.layout_of("eDP-1", 2), SpaceLayout::Spiral);
        assert_eq!(tiling.layout_of("eDP-1", 1), SpaceLayout::Floating);
        assert!(tiling.desktops_are_numbered_by_rule());
    }

    #[test]
    fn choosing_the_general_layout_in_a_domain_takes_its_own_away() {
        let tiling = Tiling::default();
        let chosen = tiling.with_layout("DP-1", 2, SpaceLayout::Grid);
        assert_eq!(
            chosen.own_layouts,
            [rule(Some("DP-1"), Some(2), SpaceLayout::Grid)]
        );
        assert_eq!(chosen.layout_of("DP-1", 1), SpaceLayout::Floating);
        let back = chosen.with_layout("DP-1", 2, SpaceLayout::Floating);
        assert!(back.own_layouts.is_empty());
    }

    #[test]
    fn a_choice_under_general_changes_every_domain_and_floating_turns_tiling_off() {
        let general = Tiling {
            chosen_by: ChosenBy::General,
            ..Tiling::default()
        };
        let grid = general.with_layout("DP-1", 2, SpaceLayout::Grid);
        assert_eq!(grid.layout_of("eDP-1", 1), SpaceLayout::Grid);
        let floating = grid.with_layout("DP-1", 2, SpaceLayout::Floating);
        assert_eq!(
            (floating.automatic, floating.layout),
            (false, SpaceLayout::Grid)
        );
    }

    #[test]
    fn a_choice_under_rules_writes_the_most_precise_rule_only_when_another_does_not_say_the_same() {
        let tiling = Tiling {
            chosen_by: ChosenBy::Rules,
            rules: vec![rule(Some("DP-1"), None, SpaceLayout::Columns)],
            ..Tiling::default()
        };
        let chosen = tiling.with_layout("DP-1", 2, SpaceLayout::Grid);
        assert_eq!(chosen.layout_of("DP-1", 2), SpaceLayout::Grid);
        assert_eq!(chosen.layout_of("DP-1", 1), SpaceLayout::Columns);
        assert_eq!(
            chosen.with_layout("DP-1", 2, SpaceLayout::Columns).rules,
            tiling.rules
        );
        let floating = chosen.with_layout("DP-1", 2, SpaceLayout::Floating);
        assert_eq!(floating.layout_of("DP-1", 2), SpaceLayout::Floating);
    }

    #[test]
    fn an_app_is_known_by_its_id_by_its_program_or_by_the_file_it_opens() {
        let known = |name: &str, app_id: &str, command: &[&str]| {
            let tiling = Tiling {
                apps: vec![AppRule {
                    app: name.to_owned(),
                    ..AppRule::default()
                }],
                ..Tiling::default()
            };
            let command: Vec<String> = command.iter().map(|part| (*part).to_owned()).collect();
            tiling.rule_of(app_id, &command).is_some()
        };
        let camera = ["/usr/bin/python3", "-u", "/home/ana/visor.py", "patio"];
        assert!(known("org.kde.kcalc", "org.kde.kcalc", &["kcalc"]));
        assert!(known("visor.py", "", &camera));
        assert!(known("/home/ana/visor.py", "", &camera));
        assert!(known("python3", "", &camera));
        assert!(!known("patio", "", &camera));
        assert!(!known("visor.py", "", &["python3", "otro.py"]));
        assert!(known("/usr/bin/visor", "", &["visor"]));
        assert!(!known("/usr/bin/visor", "", &["/opt/visor"]));
        assert!(!known("", "", &[]));
    }
}
