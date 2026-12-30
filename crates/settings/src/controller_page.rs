use bk::buttons::MenuButton;
use bk::menu::MenuItem;
use bk::patterns::settings::PageLink;
use bk::prelude::*;
use config::{DEFAULT_PROFILE, GameControllers, Profile, unset_controllers};
use gamepads::{Family, Kind, Part};
use services::gamepads::{Battery, Controller, identify, use_battery, use_live};

use crate::apps::named;
use crate::controller_look::{DRAWING_WIDTH, look_of, pad_drawing, use_light};
use crate::controller_scope::Scope;
use crate::controller_tabs::{buttons_tab, rumble_tab, sticks_tab, test_tab};
use crate::controls::{saved, secondary, use_synced};
use crate::game_controllers::{
    DOMAIN, Opened, connection, listed, player, profile_label, store, use_settings,
};
use crate::localize::tr;

const SUMMARY_HEIGHT: f32 = 220.0;
const INFO_WIDTH: f32 = 216.0;

pub fn display_name(controller: &Controller) -> String {
    match controller.kind {
        Kind::Generic => controller.main.name.clone(),
        kind => kind_name(kind).to_owned(),
    }
}

pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Xbox360 => tr!("pad-name-x360"),
        Kind::XboxOne => tr!("pad-name-xone"),
        Kind::Elite => tr!("pad-name-elite"),
        Kind::DualShock4 => tr!("pad-name-ps4"),
        Kind::DualSense => tr!("pad-name-ps5"),
        Kind::SwitchPro | Kind::Switch2Pro => tr!("pad-name-pro"),
        Kind::Steam2026 | Kind::Steam2015 => tr!("pad-name-steam"),
        Kind::Generic => tr!("pad-name-generic"),
        _ => tr!("pad-wheel-title"),
    }
}

pub fn kind_title(kind: Kind) -> &'static str {
    match kind {
        Kind::Xbox360 => "Xbox 360",
        Kind::XboxOne => tr!("pad-kind-xone"),
        Kind::Elite => "Xbox Elite",
        Kind::DualShock4 => "PlayStation 4 (DualShock 4)",
        Kind::DualSense => "PlayStation 5 (DualSense)",
        Kind::SwitchPro => "Nintendo Switch Pro",
        Kind::Switch2Pro => "Nintendo Switch 2 Pro",
        Kind::Steam2026 => "Steam Controller (2026)",
        Kind::Steam2015 => "Steam Controller (2015)",
        _ => tr!("pad-kind-generic"),
    }
}

pub fn kind_note(kind: Kind) -> &'static str {
    match kind {
        Kind::Xbox360 => tr!("pad-note-x360"),
        Kind::XboxOne => tr!("pad-note-xone"),
        Kind::Elite => tr!("pad-note-elite"),
        Kind::DualShock4 => tr!("pad-note-ps4"),
        Kind::DualSense => tr!("pad-note-ps5"),
        Kind::SwitchPro => tr!("pad-note-swpro"),
        Kind::Switch2Pro => tr!("pad-note-sw2pro"),
        Kind::Steam2026 => tr!("pad-note-steam"),
        Kind::Steam2015 => tr!("pad-note-steam15"),
        _ => tr!("pad-note-generic"),
    }
}

fn model_line(kind: Kind) -> &'static str {
    match kind {
        Kind::Xbox360 => "Xbox 360",
        Kind::XboxOne => tr!("pad-kind-xone"),
        Kind::Elite => "Xbox Elite Series 2",
        Kind::DualShock4 => "PlayStation 4",
        Kind::DualSense => "PlayStation 5",
        Kind::SwitchPro => "Nintendo Switch",
        Kind::Switch2Pro => "Nintendo Switch 2",
        Kind::Steam2026 => tr!("pad-steam-2026"),
        Kind::Steam2015 => tr!("pad-steam-2015"),
        Kind::Generic => tr!("pad-generic"),
        _ => tr!("pad-wheel-model"),
    }
}

pub fn line(controller: &Controller) -> String {
    format!(
        "{} · {}",
        model_line(controller.kind),
        connection(controller)
    )
}

pub fn battery_line(kind: Kind, battery: Option<Battery>) -> String {
    let cells = matches!(kind, Kind::Xbox360 | Kind::Steam2015);
    match battery {
        Some(Battery {
            charging: true,
            percentage,
        }) => tr!("pad-charging-at", value = percentage),
        Some(Battery { percentage, .. }) if cells => tr!("pad-cells-at", value = percentage),
        Some(Battery { percentage, .. }) => tr!("pad-battery-at", value = percentage),
        None if kind.is_rig() => tr!("pad-powered").to_owned(),
        None => tr!("pad-no-battery").to_owned(),
    }
}

pub fn part_label(kind: Kind, part: Part) -> String {
    let family = kind.family();
    let face = |xbox, playstation, nintendo| match family {
        Family::PlayStation => playstation,
        Family::Nintendo => nintendo,
        _ => xbox,
    };
    let text = match part {
        Part::South => face(tr!("pad-a"), tr!("pad-cross"), tr!("pad-b")),
        Part::East => face(tr!("pad-b"), tr!("pad-circle"), tr!("pad-a")),
        Part::West => face(tr!("pad-x"), tr!("pad-square"), tr!("pad-y")),
        Part::North => face(tr!("pad-y"), tr!("pad-triangle"), tr!("pad-x")),
        Part::LeftShoulder => face(tr!("pad-lb"), tr!("pad-l1"), tr!("pad-l")),
        Part::RightShoulder => face(tr!("pad-rb"), tr!("pad-r1"), tr!("pad-r")),
        Part::LeftTrigger => face(tr!("pad-lt"), tr!("pad-l2"), tr!("pad-zl")),
        Part::RightTrigger => face(tr!("pad-rt"), tr!("pad-r2"), tr!("pad-zr")),
        Part::LeftStick if kind == Kind::Steam2015 => tr!("pad-stick-click"),
        Part::LeftStick => face(tr!("pad-l-click"), tr!("pad-l3"), tr!("pad-l-click")),
        Part::RightStick => face(tr!("pad-r-click"), tr!("pad-r3"), tr!("pad-r-click")),
        Part::Dpad => tr!("pad-dpad"),
        Part::Select => match kind {
            Kind::Xbox360 => tr!("pad-back"),
            Kind::DualShock4 => tr!("pad-share-button"),
            Kind::DualSense => tr!("pad-create"),
            Kind::SwitchPro | Kind::Switch2Pro => tr!("pad-minus"),
            Kind::Steam2015 => tr!("pad-previous"),
            _ => tr!("pad-view"),
        },
        Part::Start => match kind {
            Kind::Xbox360 => tr!("pad-start"),
            Kind::DualShock4 | Kind::DualSense => tr!("pad-options"),
            Kind::SwitchPro | Kind::Switch2Pro => tr!("pad-plus"),
            Kind::Steam2015 => tr!("pad-next"),
            _ => tr!("pad-menu"),
        },
        Part::Home if kind == Kind::Xbox360 => tr!("pad-guide"),
        Part::Home => tr!("pad-home"),
        Part::Share => tr!("pad-share-button-xbox"),
        Part::Capture => tr!("pad-capture"),
        Part::Mute => tr!("pad-mute"),
        Part::C => tr!("pad-c"),
        Part::Touchpad => tr!("pad-touchpad-click"),
        Part::LeftPad => tr!("pad-left-pad-click"),
        Part::RightPad => tr!("pad-right-pad-click"),
        Part::QuickAccess => tr!("pad-quick-access"),
        Part::Paddle(1) if kind == Kind::Wheel => tr!("pad-paddle-left"),
        Part::Paddle(_) if kind == Kind::Wheel => tr!("pad-paddle-right"),
        Part::Paddle(number) => return tr!("pad-paddle", number = number),
        Part::Grip(number) => {
            return match kind {
                Kind::Steam2015 if number == 1 => tr!("pad-grip-left").to_owned(),
                Kind::Steam2015 => tr!("pad-grip-right").to_owned(),
                Kind::Switch2Pro if number == 1 => tr!("pad-back-gl").to_owned(),
                Kind::Switch2Pro => tr!("pad-back-gr").to_owned(),
                _ => tr!(
                    "pad-grip",
                    name = ["L4", "L5", "R4", "R5"][usize::from(number.clamp(1, 4) - 1)]
                ),
            };
        }
        Part::Number(number) => return tr!("pad-numbered", number = number),
    };
    text.to_owned()
}

pub fn parts(kind: Kind, controller: &Controller) -> Vec<Part> {
    match kind == Kind::Generic || kind.is_rig() {
        true => kind
            .parts()
            .iter()
            .filter(|(_, codes)| {
                kind.is_rig() || codes.iter().any(|code| controller.main.keys.contains(code))
            })
            .map(|(part, _)| *part)
            .chain((1..=gamepads::live::numbered(&controller.main).len() as u8).map(Part::Number))
            .chain([Part::Dpad])
            .collect(),
        false => {
            let mut parts: Vec<Part> = kind.parts().iter().map(|(part, _)| *part).collect();
            if kind.family() == Family::Nintendo {
                parts[..4].copy_from_slice(&[Part::East, Part::South, Part::North, Part::West]);
            }
            parts
        }
    }
}

pub fn codes(kind: Kind, controller: &Controller) -> Vec<(Part, u16)> {
    let numbered = gamepads::live::numbered(&controller.main);
    parts(kind, controller)
        .into_iter()
        .filter_map(|part| {
            match part {
                Part::Number(number) => numbered.get(usize::from(number) - 1).copied(),
                _ => kind.code_of(part),
            }
            .map(|code| (part, code))
        })
        .collect()
}

pub fn changes_summary(changes: &toml::Table) -> String {
    let mut said = Vec::new();
    if changes.contains_key("buttons") {
        said.push(tr!("pad-changed-buttons"));
    }
    if let Some(rotation) = changes
        .get("wheel")
        .and_then(|wheel| wheel.get("rotation"))
        .and_then(toml::Value::as_integer)
    {
        return tr!("pad-changed-rotation", degrees = rotation);
    }
    if changes.contains_key("left-stick")
        || changes.contains_key("right-stick")
        || changes.contains_key("triggers")
    {
        said.push(tr!("pad-changed-sticks"));
    }
    if changes.contains_key("rumble") || changes.contains_key("force") {
        said.push(tr!("pad-changed-forces"));
    }
    said.join(", ")
}

pub fn new_profile(copy_of: Option<&Profile>) -> std::io::Result<String> {
    let settings = GameControllers::load();
    let number = (2..)
        .find(|number| !settings.profiles.contains_key(&format!("profile-{number}")))
        .unwrap_or(2);
    let key = format!("profile-{number}");
    let mut profile = copy_of.cloned().unwrap_or_default();
    profile.name = tr!("pad-profile-numbered", number = number);
    let value = config::StoredValue::try_from(profile).map_err(std::io::Error::other)?;
    saved(
        "profiles",
        config::store_controllers(&["profiles", &key], value),
    )?;
    Ok(key)
}

#[derive(PartialEq)]
pub struct AddApp {
    pub known: Vec<String>,
}

impl Component for AddApp {
    fn render(&self) -> impl IntoElement {
        let games = config::GameMode::load();
        let items: Vec<MenuItem> = games
            .games
            .iter()
            .filter(|(id, _)| !self.known.contains(id))
            .map(|(id, game)| {
                let name = if game.name.is_empty() {
                    named(id).name
                } else {
                    game.name.clone()
                };
                MenuItem::action(id.clone(), name)
            })
            .collect();
        let empty = items.is_empty();
        MenuButton::system_image(tr!("pad-add-app"), Symbol::Plus, items)
            .disabled(empty)
            .on_activate(move |id: String| {
                let name = named(&id).name;
                let _ = store(&["apps", &id, "name"], name);
            })
    }
}

#[derive(PartialEq)]
pub struct ControllerPage {
    pub controllers: Vec<Controller>,
    pub opened: State<Opened>,
}

impl Component for ControllerPage {
    fn render(&self) -> impl IntoElement {
        let settings = use_settings();
        let opened = self.opened.read().clone();
        let pads = listed(&self.controllers);
        let chosen = pads
            .iter()
            .filter(|controller| !controller.kind.is_rig())
            .find(|controller| opened.controller.is_empty() || controller.key == opened.controller);
        let Some(controller) = chosen else {
            return BackToList(DOMAIN).into_element();
        };
        let scope = Scope::of(&settings, &controller.key, &opened.app);
        Page {
            controller: (*controller).clone(),
            player: player(&self.controllers, controller),
            profile: settings.effective(&controller.key, &opened.app),
            scope,
            settings,
            opened: self.opened,
        }
        .into_element()
    }
}

#[derive(PartialEq)]
pub struct BackToList(pub &'static str);

impl Component for BackToList {
    fn render(&self) -> impl IntoElement {
        let (link, list) = (PageLink::current(), self.0);
        use_side_effect(move || {
            if let Some(link) = link {
                link.replace(list);
            }
        });
        rect()
    }
}

#[derive(PartialEq)]
struct Page {
    controller: Controller,
    player: usize,
    profile: Profile,
    scope: Scope,
    settings: GameControllers,
    opened: State<Opened>,
}

impl Component for Page {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.controller.key)
    }

    fn render(&self) -> impl IntoElement {
        let controller = &self.controller;
        let (mut opened, key) = (self.opened, controller.key.clone());
        use_side_effect(move || {
            if opened.peek().controller.is_empty() {
                opened.write().controller = key.clone();
            }
        });
        let kind = controller.kind;
        let live = use_live(controller);
        let battery = use_battery(controller);
        let light = use_light();
        let tab = use_state(|| 0usize);
        let live = live.read().unwrap_or_default();
        let shown_tab = *tab.read();
        let look = look_of(kind, &live);
        let summary = Summary {
            drawing: pad_drawing(kind, DRAWING_WIDTH, look, light).into_element(),
            name: display_name(controller),
            line: line(controller),
            battery: battery_line(kind, *battery.read()),
            player: Some(tr!("pad-player", number = self.player)),
            controller: controller.clone(),
        };
        let form = Form::new()
            .section(Section::new().child(summary.view()).rows(scope_rows(
                &self.settings,
                &self.scope,
                self.opened,
            )))
            .section(Section::new().child(tabs(
                tab,
                &[
                    tr!("pad-tab-buttons"),
                    tr!("pad-tab-sticks"),
                    tr!("pad-tab-rumble"),
                    tr!("pad-tab-test"),
                ],
            )));
        let held = parts(kind, controller)
            .into_iter()
            .find(|part| live.held.has(*part));
        let form = match shown_tab {
            0 => buttons_tab(form, controller, &self.profile, &self.scope),
            1 => sticks_tab(form, controller, &self.profile, &self.scope, &live),
            2 => rumble_tab(form, controller, &self.profile, &self.scope),
            _ => test_tab(form, controller, &live),
        };
        let form = match (shown_tab, held) {
            (0, Some(part)) => form.highlighted(Some(part_label(kind, part).into())),
            _ => form,
        };
        form.section(forget(controller, tr!("pad-forget")))
    }
}

pub trait Rows {
    fn rows(self, rows: Vec<Row>) -> Self;
}

impl Rows for Section {
    fn rows(self, rows: Vec<Row>) -> Section {
        rows.into_iter().fold(self, Section::row)
    }
}

pub fn tabs(tab: State<usize>, names: &[&'static str]) -> impl IntoElement {
    let control = names.iter().fold(
        SegmentedControl::new(tr!("pad-tabs"), tab),
        |control, name| control.segment(*name),
    );
    rect().width(Size::fill()).center().child(control)
}

pub struct Summary {
    pub drawing: Element,
    pub name: String,
    pub line: String,
    pub battery: String,
    pub player: Option<String>,
    pub controller: Controller,
}

impl Summary {
    pub fn view(self) -> impl IntoElement {
        let controller = self.controller.clone();
        let state = HStack::new()
            .spacing(SPACE_1)
            .cross_align(Alignment::Center)
            .child(
                rect()
                    .width(Size::px(8.0))
                    .height(Size::px(8.0))
                    .corner_radius(4.0)
                    .background_style(ShapeStyle::System(SystemColor::Green)),
            )
            .child(secondary(tr!("pad-connected")));
        let info = VStack::new()
            .width(Size::px(INFO_WIDTH))
            .spacing(SPACE_1)
            .cross_align(Alignment::Start)
            .child(Text::new(self.name).font(HEADLINE))
            .child(secondary(self.line))
            .child(rect().height(Size::px(SPACE_2)))
            .child(state)
            .child(secondary(self.battery))
            .maybe_child(self.player.map(secondary))
            .child(Spacer::new())
            .child(Button::new(tr!("pad-identify")).on_press(move |_| identify(&controller)));
        HStack::new()
            .width(Size::fill())
            .height(Size::px(SUMMARY_HEIGHT))
            .padding(SPACE_2)
            .spacing(SPACE_4)
            .cross_align(Alignment::Center)
            .child(
                rect()
                    .width(Size::px(DRAWING_WIDTH))
                    .center()
                    .child(self.drawing),
            )
            .child(info)
    }
}

pub fn scope_rows(settings: &GameControllers, scope: &Scope, opened: State<Opened>) -> Vec<Row> {
    let app_name = (!scope.app.is_empty()).then(|| named(&scope.app).name);
    let detail = match &app_name {
        None => tr!("pad-for-all-detail").to_owned(),
        Some(name) => tr!("pad-for-app-detail", app = name.clone()),
    };
    vec![
        Row::new(tr!("pad-settings-for"))
            .detail(detail)
            .control(ForApp {
                apps: settings
                    .apps
                    .iter()
                    .map(|(id, own)| {
                        (
                            id.clone(),
                            if own.name.is_empty() {
                                named(id).name
                            } else {
                                own.name.clone()
                            },
                        )
                    })
                    .collect(),
                chosen: scope.app.clone(),
                opened,
            }),
        Row::new(tr!("pad-profile")).control(ProfileChoice {
            profiles: profile_keys(settings)
                .into_iter()
                .map(|key| (profile_label(settings, &key), key))
                .collect(),
            scope: scope.clone(),
            current: settings.profiles.get(&scope.profile).cloned(),
        }),
    ]
}

fn profile_keys(settings: &GameControllers) -> Vec<String> {
    let mut keys: Vec<String> = settings.profiles.keys().cloned().collect();
    if !keys.iter().any(|key| key == DEFAULT_PROFILE) {
        keys.insert(0, DEFAULT_PROFILE.to_owned());
    }
    keys
}

#[derive(PartialEq)]
struct ForApp {
    apps: Vec<(String, String)>,
    chosen: String,
    opened: State<Opened>,
}

impl Component for ForApp {
    fn render(&self) -> impl IntoElement {
        let opened = self.opened;
        let index = self
            .apps
            .iter()
            .position(|(id, _)| *id == self.chosen)
            .map_or(0, |index| index + 1);
        let ids: Vec<String> = self.apps.iter().map(|(id, _)| id.clone()).collect();
        let selection = use_synced(index, move |index: usize| {
            let app = index
                .checked_sub(1)
                .and_then(|index| ids.get(index))
                .cloned()
                .unwrap_or_default();
            let mut opened = opened;
            let controller = opened.peek().controller.clone();
            opened.set(Opened { controller, app });
            Ok(())
        });
        let popup = PopUpButton::new(tr!("pad-settings-for"), selection).item(tr!("pad-all-apps"));
        let popup = match self.apps.is_empty() {
            true => popup,
            false => popup.separator(),
        };
        self.apps
            .iter()
            .fold(popup, |popup, (_, name)| popup.item(name.clone()))
    }
}

#[derive(PartialEq)]
struct ProfileChoice {
    profiles: Vec<(String, String)>,
    scope: Scope,
    current: Option<Profile>,
}

impl Component for ProfileChoice {
    fn render(&self) -> impl IntoElement {
        let index = self
            .profiles
            .iter()
            .position(|(_, key)| *key == self.scope.profile)
            .unwrap_or(0);
        let (keys, scope, current) = (
            self.profiles
                .iter()
                .map(|(_, key)| key.clone())
                .collect::<Vec<_>>(),
            self.scope.clone(),
            self.current.clone(),
        );
        let count = keys.len();
        let selection = use_synced(index, move |index: usize| match index {
            index if index < count => scope.choose_profile(&keys[index]),
            index if index == count => new_profile(None).and_then(|key| scope.choose_profile(&key)),
            _ => new_profile(current.as_ref()).and_then(|key| scope.choose_profile(&key)),
        });
        let popup = self.profiles.iter().fold(
            PopUpButton::new(tr!("pad-profile"), selection),
            |popup, (name, _)| popup.item(name.clone()),
        );
        popup
            .separator()
            .item(tr!("pad-new-profile"))
            .item(tr!("pad-duplicate-profile"))
    }
}

pub fn forget(controller: &Controller, label: &'static str) -> Section {
    let key = controller.key.clone();
    let link = PageLink::current();
    Section::new().child(
        HStack::new()
            .width(Size::fill())
            .child(Button::new(label).on_press(move |_| {
                let _ = saved("controllers", unset_controllers(&["controllers", &key]));
                if let Some(link) = link {
                    link.replace(DOMAIN);
                }
            }))
            .child(Spacer::new()),
    )
}

pub fn save_test(summary: &str) {
    let Some(folder) = config::user_folder("DOCUMENTS", "Documents") else {
        return;
    };
    let moment = config::Moment::now();
    let name = tr!("pad-test-file", date = moment.date, time = moment.time);
    let written = config::create_named(&folder, &name, "txt").and_then(|(mut file, _)| {
        use std::io::Write;
        writeln!(file, "{summary}")
    });
    let _ = saved("test", written);
}
