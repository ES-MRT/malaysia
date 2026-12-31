use std::collections::{BTreeSet, HashMap};
use std::pin::pin;

use bk::menu::{CheckState, MenuItem, normalize_separators};
use futures_channel::mpsc::UnboundedReceiver;
use futures_util::stream::select;
use futures_util::{FutureExt, StreamExt};
use serde::de::DeserializeOwned;
use zbus::message::Type;
use zbus::zvariant::{DynamicType, OwnedValue, Signature};
use zbus::{MatchRule, Message, MessageStream};

use super::app_menu::relabelled;
use super::bus::{DEBOUNCE, Token, Wake};
use super::items::{AppMenu, marked, without_mnemonic};
use crate::localize::tr;
use crate::shared::base::bus::within;
use crate::shared::base::toplevels::GtkAddress;

const MENUS: &str = "org.gtk.Menus";
const ACTIONS: &str = "org.gtk.Actions";
const START_ROUNDS: usize = 16;
const MAX_MENU_DEPTH: usize = 32;
const MAX_MENUS: usize = 4096;
pub const GTK_ACTION: &str = "gtk:";
const ADW_APP_MENU: &str = "x-adw-app-menu";
const FILE_WORDS: [&str; 5] = ["new-window", "new-tab", "new", "open", "save"];

type Attributes = HashMap<String, OwnedValue>;
type Description = (bool, Signature, Vec<OwnedValue>);
type MenuChange = (u32, u32, u32, u32, Vec<Attributes>);
type ActionChange = (
    Vec<String>,
    HashMap<String, bool>,
    HashMap<String, OwnedValue>,
    HashMap<String, Description>,
);

#[derive(Default)]
struct Export {
    path: String,
    menus: HashMap<(u32, u32), Vec<Attributes>>,
    subscribed: BTreeSet<u32>,
}

impl Export {
    fn unread_groups(&self) -> Vec<u32> {
        if self.subscribed.is_empty() {
            return vec![0];
        }
        let links = self.menus.values().flatten().flat_map(|attributes| {
            [":submenu", ":section"]
                .into_iter()
                .filter_map(|key| link(attributes.get(key)?))
        });
        let unread: BTreeSet<u32> = links
            .map(|(group, _)| group)
            .filter(|group| !self.subscribed.contains(group))
            .collect();
        unread.into_iter().collect()
    }

    fn apply(&mut self, changes: Vec<MenuChange>) {
        for (group, menu, position, removed, added) in changes {
            if self.subscribed.contains(&group) {
                let items = self.menus.entry((group, menu)).or_default();
                let start = (position as usize).min(items.len());
                let end = (start + removed as usize).min(items.len());
                items.splice(start..end, added);
            }
        }
    }

    fn items(&self, (group, menu): (u32, u32)) -> &[Attributes] {
        self.menus.get(&(group, menu)).map_or(&[], Vec::as_slice)
    }
}

struct Action {
    enabled: bool,
    state: Option<OwnedValue>,
}

struct Session {
    connection: zbus::Connection,
    address: GtkAddress,
    exports: [Export; 2],
    actions: HashMap<String, Action>,
    targets: Vec<(String, Option<OwnedValue>)>,
}

struct Builder<'a> {
    actions: &'a HashMap<String, Action>,
    targets: Vec<(String, Option<OwnedValue>)>,
    app: Vec<MenuItem>,
    submenus: usize,
    open: Vec<(u32, u32)>,
    built: usize,
}

enum Slot {
    About,
    Preferences,
    Quit,
    Help,
    Hidden,
    Other,
}

enum Event {
    Signal(Message),
    Wake(Wake),
}

fn link(value: &OwnedValue) -> Option<(u32, u32)> {
    <(u32, u32)>::try_from(value.try_clone().ok()?).ok()
}

fn text(attributes: &Attributes, key: &str) -> Option<String> {
    String::try_from(attributes.get(key)?.try_clone().ok()?).ok()
}

fn owned_text(text: &str) -> OwnedValue {
    OwnedValue::from(zbus::zvariant::Str::from(text.to_owned()))
}

fn label(attributes: &Attributes) -> String {
    without_mnemonic(&text(attributes, "label").unwrap_or_default())
}

fn item_label(attributes: &Attributes) -> String {
    marked(&text(attributes, "label").unwrap_or_default())
}

fn shortcut(accel: &str) -> String {
    accel.replace('<', "").replace('>', "+")
}

fn slot(action: &str) -> Slot {
    match action {
        "app.about" => Slot::About,
        "app.preferences" | "app.settings" | "win.show-preferences" => Slot::Preferences,
        "app.quit" => Slot::Quit,
        "app.help" | "app.shortcuts" | "win.show-help-overlay" | "win.shortcuts" => Slot::Help,
        "win.fullscreen" | "win.unfullscreen" | "win.toggle-fullscreen" | "app.fullscreen" => {
            Slot::Hidden
        }
        _ => Slot::Other,
    }
}

fn opens_files(action: &str) -> bool {
    let name = action.split_once('.').map_or(action, |(_, name)| name);
    FILE_WORDS.iter().any(|word| {
        name.strip_prefix(word)
            .is_some_and(|tail| tail.is_empty() || tail.starts_with('-'))
    })
}

fn mirrored(name: &str) -> String {
    format!("unity.{name}")
}

fn action_groups(address: &GtkAddress) -> [(&'static str, &str); 3] {
    [
        ("app", &address.application),
        ("win", &address.window),
        ("unity", &address.menubar),
    ]
}

impl Session {
    async fn call<R: DeserializeOwned + zbus::zvariant::Type>(
        &self,
        path: &str,
        interface: &str,
        method: &str,
        body: &(impl serde::Serialize + DynamicType),
    ) -> zbus::Result<R> {
        let reply = within(self.connection.call_method(
            Some(self.address.bus_name.as_str()),
            path,
            Some(interface),
            method,
            body,
        ))
        .await?;
        reply.body().deserialize()
    }

    async fn describe(&mut self) {
        let groups = action_groups(&self.address).map(|(prefix, path)| (prefix, path.to_owned()));
        for (prefix, path) in groups {
            if path.is_empty() {
                continue;
            }
            let all: zbus::Result<HashMap<String, Description>> =
                self.call(&path, ACTIONS, "DescribeAll", &()).await;
            self.add_actions(prefix, all.unwrap_or_default());
        }
    }

    fn add_actions(&mut self, prefix: &str, additions: HashMap<String, Description>) {
        for (name, (enabled, _, state)) in additions {
            let state = state.into_iter().next();
            self.actions
                .insert(format!("{prefix}.{name}"), Action { enabled, state });
        }
    }

    async fn start(&mut self, index: usize) {
        if self.exports[index].path.is_empty() {
            return;
        }
        for _ in 0..START_ROUNDS {
            let groups = self.exports[index].unread_groups();
            if groups.is_empty() {
                return;
            }
            let path = self.exports[index].path.clone();
            let started: zbus::Result<Vec<(u32, u32, Vec<Attributes>)>> =
                self.call(&path, MENUS, "Start", &(groups.clone(),)).await;
            let export = &mut self.exports[index];
            export.subscribed.extend(groups);
            let Ok(started) = started else {
                return;
            };
            for (group, menu, items) in started {
                export.menus.insert((group, menu), items);
            }
        }
    }

    async fn changed(&mut self, message: &Message) -> bool {
        let header = message.header();
        let (Some(path), Some(interface)) = (header.path(), header.interface()) else {
            return false;
        };
        let path = path.as_str();
        if interface.as_str() == MENUS {
            let Some(index) = self.exports.iter().position(|export| export.path == path) else {
                return false;
            };
            let Ok(changes) = message.body().deserialize::<Vec<MenuChange>>() else {
                return false;
            };
            self.exports[index].apply(changes);
            self.start(index).await;
            return true;
        }
        let group = action_groups(&self.address)
            .into_iter()
            .find(|(_, group_path)| !group_path.is_empty() && *group_path == path);
        let (Some((prefix, _)), ACTIONS) = (group, interface.as_str()) else {
            return false;
        };
        let Ok((removals, enabled, states, additions)) =
            message.body().deserialize::<ActionChange>()
        else {
            return false;
        };
        for name in removals {
            self.actions.remove(&format!("{prefix}.{name}"));
        }
        for (name, enabled) in enabled {
            if let Some(action) = self.actions.get_mut(&format!("{prefix}.{name}")) {
                action.enabled = enabled;
            }
        }
        for (name, state) in states {
            if let Some(action) = self.actions.get_mut(&format!("{prefix}.{name}")) {
                action.state = Some(state);
            }
        }
        self.add_actions(prefix, additions);
        true
    }

    async fn activate(&self, index: usize, token: Token) {
        let Some((name, target)) = self.targets.get(index) else {
            return;
        };
        let split = match self.actions.contains_key(&mirrored(name)) {
            true => Some(("unity", name.as_str())),
            false => name.split_once('.'),
        };
        let Some((prefix, action)) = split else {
            return;
        };
        let Some((_, path)) = action_groups(&self.address)
            .into_iter()
            .find(|(group, path)| *group == prefix && !path.is_empty())
        else {
            return;
        };
        let parameter: Vec<OwnedValue> = target
            .iter()
            .filter_map(|target| target.try_clone().ok())
            .collect();
        let platform_data: HashMap<&str, OwnedValue> = token
            .await
            .into_iter()
            .flat_map(|token| {
                ["activation-token", "desktop-startup-id"].map(|key| (key, owned_text(&token)))
            })
            .collect();
        let activated: zbus::Result<()> = self
            .call(
                path,
                ACTIONS,
                "Activate",
                &(action, parameter, platform_data),
            )
            .await;
        if let Err(error) = activated {
            eprintln!("the GTK action {name} was not activated: {error}");
        }
    }

    fn build(&mut self) -> Vec<AppMenu> {
        let mut builder = Builder {
            actions: &self.actions,
            targets: Vec::new(),
            app: Vec::new(),
            submenus: 0,
            open: Vec::new(),
            built: 0,
        };
        let mut app_items = builder.items(&self.exports[0], (0, 0));
        let mut titles = builder.titles(&self.exports[1], (0, 0));
        let mut seen = BTreeSet::new();
        titles.retain(|menu| seen.insert(menu.title.clone()));
        app_items.append(&mut builder.app);
        self.targets = builder.targets;
        let app = (!app_items.is_empty()).then(|| AppMenu {
            id: None,
            title: String::new(),
            items: app_items,
        });
        app.into_iter().chain(titles).collect()
    }

    async fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::Signal(message) => self.changed(&message).await,
            Event::Wake(Wake::Activate(index, token)) => {
                self.activate(index, token).await;
                false
            }
            Event::Wake(_) => false,
        }
    }
}

impl Builder<'_> {
    fn enter(&mut self, menu: (u32, u32)) -> bool {
        let free = !self.open.contains(&menu)
            && self.open.len() < MAX_MENU_DEPTH
            && self.built < MAX_MENUS;
        if free {
            self.open.push(menu);
            self.built += 1;
        }
        free
    }

    fn titles(&mut self, export: &Export, menu: (u32, u32)) -> Vec<AppMenu> {
        if !self.enter(menu) {
            return Vec::new();
        }
        let mut titles = Vec::new();
        for attributes in export.items(menu) {
            if let Some(section) = attributes.get(":section").and_then(link) {
                titles.extend(self.titles(export, section));
            } else if let Some(submenu) = attributes.get(":submenu").and_then(link) {
                let items = self.items(export, submenu);
                if attributes.contains_key(ADW_APP_MENU) {
                    titles.extend(self.split_primary_menu(items));
                } else {
                    titles.push(AppMenu {
                        id: None,
                        title: label(attributes),
                        items,
                    });
                }
            }
        }
        self.open.pop();
        titles
    }

    fn items(&mut self, export: &Export, menu: (u32, u32)) -> Vec<MenuItem> {
        if !self.enter(menu) {
            return Vec::new();
        }
        let mut items = Vec::new();
        for attributes in export.items(menu) {
            if attributes.contains_key("custom") {
                continue;
            }
            if let Some(section) = attributes.get(":section").and_then(link) {
                items.push(MenuItem::Separator);
                if attributes.contains_key("label") {
                    items.push(MenuItem::header(label(attributes)));
                }
                items.extend(self.items(export, section));
                items.push(MenuItem::Separator);
            } else if let Some(submenu) = attributes.get(":submenu").and_then(link) {
                self.submenus += 1;
                let id = format!("gtk-submenu-{}", self.submenus);
                let submenu = self.items(export, submenu);
                items.push(MenuItem::submenu(item_label(attributes), submenu).with_id(id));
            } else if let Some(item) = self.action(attributes) {
                items.push(item);
            }
        }
        self.open.pop();
        normalize_separators(&mut items);
        items
    }

    fn split_primary_menu(&mut self, items: Vec<MenuItem>) -> Vec<AppMenu> {
        let (mut rest, mut help) = (Vec::new(), Vec::new());
        for item in items {
            let action = match &item {
                MenuItem::Action { id, .. } => self.action_name(id),
                _ => "",
            };
            match slot(action) {
                Slot::About => self.app.push(relabelled(item, tr!("about-word"))),
                Slot::Preferences => self.app.push(relabelled(item, tr!("preferences-word"))),
                Slot::Quit => self.app.push(relabelled(item, tr!("quit"))),
                Slot::Help => help.push(item),
                Slot::Hidden => {}
                Slot::Other => rest.push(item),
            }
        }
        let opens_files = rest.iter().any(|item| match item {
            MenuItem::Action { id, .. } => opens_files(self.action_name(id)),
            _ => false,
        });
        let rest_title = if opens_files {
            tr!("file-menu")
        } else {
            tr!("options")
        };
        [(rest_title, rest), (tr!("help"), help)]
            .into_iter()
            .filter_map(|(title, mut items)| {
                normalize_separators(&mut items);
                (!items.is_empty()).then(|| AppMenu {
                    id: None,
                    title: title.into(),
                    items,
                })
            })
            .collect()
    }

    fn action_name(&self, id: &str) -> &str {
        id.strip_prefix(GTK_ACTION)
            .and_then(|index| index.parse::<usize>().ok())
            .and_then(|index| self.targets.get(index))
            .map_or("", |(name, _)| name)
    }

    fn action(&mut self, attributes: &Attributes) -> Option<MenuItem> {
        let name = text(attributes, "action");
        let action = name.as_deref().and_then(|name| {
            self.actions
                .get(&mirrored(name))
                .or_else(|| self.actions.get(name))
        });
        let enabled = action.is_some_and(|action| action.enabled);
        let hidden = match text(attributes, "hidden-when").as_deref() {
            Some("action-missing") => action.is_none(),
            Some("action-disabled") => !enabled,
            Some("macos-menubar") => true,
            _ => false,
        };
        if hidden {
            return None;
        }
        let target = attributes
            .get("target")
            .and_then(|target| target.try_clone().ok());
        let check = match (action.and_then(|action| action.state.as_ref()), &target) {
            (Some(state), Some(target)) => CheckState::Radio(state == target),
            (Some(state), None) => {
                bool::try_from(state).map_or(CheckState::None, CheckState::Checkbox)
            }
            (None, _) => CheckState::None,
        };
        let id = format!("{GTK_ACTION}{}", self.targets.len());
        self.targets.push((name.unwrap_or_default(), target));
        let item = MenuItem::action(id, item_label(attributes))
            .with_enabled(enabled)
            .with_check(check);
        Some(match text(attributes, "accel") {
            Some(accel) => item.with_shortcut(shortcut(&accel)),
            None => item,
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        for export in &self.exports {
            if export.path.is_empty() || export.subscribed.is_empty() {
                continue;
            }
            let groups: Vec<u32> = export.subscribed.iter().copied().collect();
            let connection = self.connection.clone();
            let (bus, path) = (self.address.bus_name.clone(), export.path.clone());
            self.connection
                .executor()
                .spawn(
                    async move {
                        let ended = connection
                            .call_method(
                                Some(bus.as_str()),
                                path.as_str(),
                                Some(MENUS),
                                "End",
                                &(groups,),
                            )
                            .await;
                        if let Err(error) = ended {
                            eprintln!("org.gtk.Menus End failed: {error}");
                        }
                    },
                    "menubar-gtk-end",
                )
                .detach();
        }
    }
}

pub(super) async fn follow(
    connection: zbus::Connection,
    address: GtkAddress,
    show: impl Fn(Vec<AppMenu>),
    wakes: UnboundedReceiver<Wake>,
) -> zbus::Result<()> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(address.bus_name.as_str())?
        .member("Changed")?
        .build();
    let signals = MessageStream::for_match_rule(rule, &connection, None).await?;
    let exports = [&address.app_menu, &address.menubar].map(|path| Export {
        path: path.clone(),
        ..Export::default()
    });
    let mut session = Session {
        connection,
        address,
        exports,
        actions: HashMap::new(),
        targets: Vec::new(),
    };
    session.describe().await;
    session.start(0).await;
    session.start(1).await;
    show(session.build());
    let signals = signals.filter_map(|message| async move { message.ok().map(Event::Signal) });
    let mut events = pin!(select(signals, wakes.map(Event::Wake)));
    while let Some(event) = events.next().await {
        if !session.handle(event).await {
            continue;
        }
        async_io::Timer::after(DEBOUNCE).await;
        while let Some(Some(event)) = events.next().now_or_never() {
            session.handle(event).await;
        }
        show(session.build());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Value;

    fn owned<'a>(value: impl Into<Value<'a>>) -> OwnedValue {
        OwnedValue::try_from(value.into()).unwrap()
    }

    fn row(pairs: Vec<(&str, OwnedValue)>) -> Attributes {
        pairs
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect()
    }

    #[test]
    fn sections_become_separators_under_their_label_and_actions_take_their_state_accel_and_visibility()
     {
        let mut menubar = Export::default();
        menubar.subscribed.insert(0);
        menubar.menus.insert(
            (0, 0),
            vec![row(vec![
                ("label", owned("_Preferences")),
                (":submenu", owned((0u32, 1u32))),
            ])],
        );
        menubar.menus.insert(
            (0, 1),
            vec![
                row(vec![
                    ("label", owned("_Dark")),
                    ("action", owned("app.dark")),
                    ("accel", owned("<Primary><Shift>d")),
                ]),
                row(vec![
                    ("label", owned("Color")),
                    (":section", owned((0u32, 2u32))),
                ]),
                row(vec![
                    ("label", owned("Gone")),
                    ("action", owned("app.gone")),
                    ("hidden-when", owned("action-missing")),
                ]),
                row(vec![(":section", owned((0u32, 1u32)))]),
            ],
        );
        menubar.menus.insert(
            (0, 2),
            vec![row(vec![
                ("label", owned("Red")),
                ("action", owned("win.color")),
                ("target", owned("red")),
            ])],
        );
        assert_eq!(menubar.unread_groups(), Vec::<u32>::new());
        let actions = HashMap::from([
            (
                "app.dark".to_owned(),
                Action {
                    enabled: true,
                    state: Some(owned(true)),
                },
            ),
            (
                "win.color".to_owned(),
                Action {
                    enabled: true,
                    state: Some(owned("red")),
                },
            ),
        ]);
        let mut builder = Builder {
            actions: &actions,
            targets: Vec::new(),
            app: Vec::new(),
            submenus: 0,
            open: Vec::new(),
            built: 0,
        };
        let titles = builder.titles(&menubar, (0, 0));
        assert_eq!(titles[0].title, "Preferences");
        assert_eq!(
            titles[0].items,
            [
                MenuItem::action("gtk:0", "\u{2063}Dark")
                    .with_check(CheckState::Checkbox(true))
                    .with_shortcut("Primary+Shift+d"),
                MenuItem::Separator,
                MenuItem::header("Color"),
                MenuItem::action("gtk:1", "Red").with_check(CheckState::Radio(true)),
            ]
        );
        assert_eq!(builder.targets[1].0, "win.color");
    }

    #[test]
    fn an_adw_app_menu_gives_about_to_the_app_menu_drops_widgets_and_full_screen_and_splits_off_file_and_help()
     {
        let item = |action: &str| {
            row(vec![
                ("label", owned(action.to_owned())),
                ("action", owned(action.to_owned())),
            ])
        };
        let mut menubar = Export::default();
        menubar.menus.insert(
            (0, 0),
            vec![row(vec![
                ("label", owned("app")),
                (ADW_APP_MENU, owned(true)),
                (":submenu", owned((0u32, 1u32))),
            ])],
        );
        menubar.menus.insert(
            (0, 1),
            vec![
                row(vec![("custom", owned("theme"))]),
                item("app.new-window"),
                item("win.fullscreen"),
                item("app.shortcuts"),
                item("app.about"),
            ],
        );
        let actions = HashMap::new();
        let mut builder = Builder {
            actions: &actions,
            targets: Vec::new(),
            app: Vec::new(),
            submenus: 0,
            open: Vec::new(),
            built: 0,
        };
        let titles = builder.titles(&menubar, (0, 0));
        let titled: Vec<(&str, Option<&str>)> = titles
            .iter()
            .map(|menu| (menu.title.as_str(), menu.items[0].label()))
            .collect();
        assert_eq!(
            titled,
            [
                (tr!("file-menu"), Some("app.new-window")),
                (tr!("help"), Some("app.shortcuts")),
            ]
        );
        assert_eq!(builder.app[0].label(), Some(tr!("about-word")));
    }

    #[test]
    fn a_menu_that_links_to_itself_ends_and_shared_or_deep_menus_are_cut() {
        let actions = HashMap::new();
        let builder = || Builder {
            actions: &actions,
            targets: Vec::new(),
            app: Vec::new(),
            submenus: 0,
            open: Vec::new(),
            built: 0,
        };
        let mut looped = Export::default();
        looped
            .menus
            .insert((0, 0), vec![row(vec![(":section", owned((0u32, 0u32)))])]);
        assert!(builder().titles(&looped, (0, 0)).is_empty());

        let (mut shared, mut chain) = (Export::default(), Export::default());
        for menu in 0..40u32 {
            let next = || row(vec![(":submenu", owned((0u32, menu + 1)))]);
            shared.menus.insert((0, menu), vec![next(), next()]);
            chain.menus.insert((0, menu), vec![next()]);
        }
        let mut wide = builder();
        wide.items(&shared, (0, 0));
        assert_eq!(wide.built, MAX_MENUS);
        let mut deep = builder();
        deep.items(&chain, (0, 0));
        assert_eq!(deep.built, MAX_MENU_DEPTH);
    }

    #[test]
    fn a_change_splices_only_the_groups_that_were_started() {
        let mut export = Export::default();
        assert_eq!(export.unread_groups(), [0]);
        export.subscribed.insert(0);
        export.menus.insert(
            (0, 0),
            vec![
                row(vec![("label", owned("a"))]),
                row(vec![(":submenu", owned((3u32, 0u32)))]),
            ],
        );
        assert_eq!(export.unread_groups(), [3]);
        export.apply(vec![
            (
                0,
                0,
                0,
                1,
                vec![row(vec![("label", owned("b"))]), row(vec![])],
            ),
            (5, 0, 0, 0, vec![row(vec![])]),
        ]);
        assert_eq!(export.items((0, 0)).len(), 3);
        assert!(export.items((5, 0)).is_empty());
    }
}
