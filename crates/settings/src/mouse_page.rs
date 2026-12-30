use bk::buttons::MenuButton;
use bk::menu::MenuItem;
use bk::patterns::settings::PageLink;
use bk::prelude::*;
use bk::views::feedback::Alert;
use config::{
    BTN_BACK, BTN_EXTRA, BTN_FORWARD, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, BTN_SIDE, BTN_TASK,
    ButtonAction, FoundMouse, Mouse, MouseKind, MouseModel, SIDE_KEYS, StoredValue, WHEEL_CODES,
    store_mouse, unset_mouse,
};
use services::pointers::{Heard, Hearing, mouse_battery, use_hearing};

use crate::apps::{app_row, installed_except, named};
use crate::controller_page::{BackToList, tabs};
use crate::controls::{GRAY, saved, secondary, use_synced};
use crate::localize::tr;
use crate::mouse_drawings::{
    GESTURE, MouseDrawing, PRECISION, SPEED_DOWN, SPEED_UP, THUMB_WHEEL, TILT, TOP_BUTTON,
    WHEEL_MODE, badge, has_spot, label_of, mini, number_of,
};
use crate::mouse_sheets::IdentifySheet;
use crate::mouse_tabs::{buttons_tab, speed_tab, test_tab, wheel_tab};
use crate::pointers::MOUSE_PAGE;

pub const DOMAIN: &str = "mouse";
const BLUETOOTH: &str = "bluetooth";
const SUMMARY_HEIGHT: f32 = 230.0;
const BUTTON_NAMES: [(u16, &str); 10] = [
    (WHEEL_CODES[0], "REL_WHEEL"),
    (WHEEL_CODES[1], "REL_HWHEEL"),
    (BTN_LEFT, "BTN_LEFT"),
    (BTN_RIGHT, "BTN_RIGHT"),
    (BTN_MIDDLE, "BTN_MIDDLE"),
    (BTN_SIDE, "BTN_SIDE"),
    (BTN_EXTRA, "BTN_EXTRA"),
    (BTN_FORWARD, "BTN_FORWARD"),
    (BTN_BACK, "BTN_BACK"),
    (BTN_TASK, "BTN_TASK"),
];
const SIDE_KEY_NAMES: [&str; 12] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "MINUS", "EQUAL",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opened {
    pub event: String,
    pub app: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    pub model: String,
    pub app: String,
}

impl Scope {
    fn base(&self) -> [&str; 2] {
        match self.app.is_empty() {
            true => ["models", &self.model],
            false => ["apps", &self.app],
        }
    }

    pub fn store_action(&self, code: u16, action: &ButtonAction) -> std::io::Result<()> {
        let code = code.to_string();
        let [table, key] = self.base();
        let path = [table, key, "buttons", &code];
        match action {
            ButtonAction::Default => saved("buttons", unset_mouse(&path)),
            action => store(&path, stored(action)?),
        }
    }

    pub fn store_in_action(
        &self,
        code: u16,
        at: &[&str],
        value: StoredValue,
    ) -> std::io::Result<()> {
        let code = code.to_string();
        let [table, key] = self.base();
        let mut path = vec![table, key, "buttons", &code, "with"];
        path.extend_from_slice(at);
        store(&path, value)
    }

    pub fn store_here(&self, key: &str, value: impl Into<StoredValue>) -> std::io::Result<()> {
        let [table, own] = self.base();
        store(&[table, own, key], value)
    }

    pub fn store_model(&self, key: &str, value: impl Into<StoredValue>) -> std::io::Result<()> {
        store(&["models", &self.model, key], value)
    }

    pub fn restore_buttons(&self) -> std::io::Result<()> {
        let [table, key] = self.base();
        saved("buttons", unset_mouse(&[table, key, "buttons"]))
    }
}

pub fn store(path: &[&str], value: impl Into<StoredValue>) -> std::io::Result<()> {
    saved(
        path.last().copied().unwrap_or(DOMAIN),
        store_mouse(path, value),
    )
}

pub fn stored<T: serde::Serialize>(value: &T) -> std::io::Result<StoredValue> {
    StoredValue::try_from(value).map_err(std::io::Error::other)
}

pub fn use_mouse_settings() -> Mouse {
    let settings = bk::app::use_watched(|| vec![config::domain_path(DOMAIN)], Mouse::load);
    settings.read().clone()
}

pub fn model_of(mouse: &FoundMouse, settings: &Mouse) -> MouseModel {
    settings
        .model(mouse.vendor, mouse.product)
        .cloned()
        .unwrap_or_default()
}

pub fn code_name(code: u16) -> String {
    let named = BUTTON_NAMES.iter().find(|(own, _)| *own == code);
    match code {
        _ if named.is_some() => named.map_or_else(String::new, |(_, name)| (*name).to_owned()),
        code if SIDE_KEYS.contains(&code) => {
            format!(
                "KEY_{}",
                SIDE_KEY_NAMES[usize::from(code - SIDE_KEYS.start())]
            )
        }
        0x100..=0x109 => format!("BTN_{}", code - 0x100),
        code => format!("0x{code:x}"),
    }
}

pub fn button_name(code: u16, model: &MouseModel) -> String {
    if let Some(own) = model
        .names
        .get(&code.to_string())
        .filter(|own| !own.is_empty())
    {
        return own.clone();
    }
    let text = match code {
        BTN_LEFT => tr!("mouse-primary-click"),
        BTN_RIGHT => tr!("mouse-secondary-click"),
        BTN_MIDDLE => tr!("mouse-wheel-click"),
        BTN_SIDE => tr!("mouse-side-back"),
        BTN_EXTRA => tr!("mouse-side-forward"),
        BTN_FORWARD => tr!("mouse-forward-button"),
        BTN_BACK => tr!("mouse-back-button"),
        BTN_TASK => tr!("mouse-task-button"),
        code if SIDE_KEYS.contains(&code) => {
            let number: u16 = code - SIDE_KEYS.start() + 1;
            return tr!("mouse-side-key", number = number);
        }
        code => return tr!("mouse-button-code", name = code_name(code)),
    };
    text.to_owned()
}

pub fn shown_buttons(mouse: &FoundMouse, model: &MouseModel) -> Vec<u16> {
    let mut shown = vec![BTN_LEFT, BTN_RIGHT, BTN_MIDDLE];
    shown.extend(
        [BTN_SIDE, BTN_EXTRA]
            .into_iter()
            .filter(|code| mouse.buttons.contains(code)),
    );
    shown.extend(model.seen.iter().filter(|code| !SIDE_KEYS.contains(code)));
    if mouse.kind(Some(model)) == MouseKind::Mmo {
        shown.extend(SIDE_KEYS);
    }
    let mut kept = Vec::with_capacity(shown.len());
    for code in shown {
        if !kept.contains(&code) {
            kept.push(code);
        }
    }
    kept
}

pub fn tested_buttons(mouse: &FoundMouse, model: &MouseModel) -> Vec<u16> {
    let mut tested = shown_buttons(mouse, model);
    for code in &mouse.buttons {
        if !tested.contains(code) {
            tested.push(*code);
        }
    }
    tested
}

pub fn handled_by_mouse(mouse: &FoundMouse, kind: MouseKind) -> &'static [u8] {
    let speed_switch = mouse.told.is_some_and(|told| told.speed_switch);
    match kind {
        MouseKind::Ergonomic => &[GESTURE, WHEEL_MODE],
        MouseKind::Gaming => &[WHEEL_MODE, SPEED_UP, SPEED_DOWN],
        MouseKind::Mmo => &[SPEED_UP],
        MouseKind::Vertical if speed_switch => &[TOP_BUTTON],
        MouseKind::Trackball if speed_switch => &[PRECISION],
        _ => &[],
    }
}

pub fn drawn(mouse: &FoundMouse, model: &MouseModel, kind: MouseKind) -> Vec<u8> {
    let mut drawn: Vec<u8> = shown_buttons(mouse, model)
        .into_iter()
        .filter_map(number_of)
        .collect();
    if mouse.sideways {
        drawn.extend([TILT, THUMB_WHEEL]);
    }
    drawn.extend(handled_by_mouse(mouse, kind));
    drawn
}

pub fn handled_name(number: u8) -> &'static str {
    match number {
        GESTURE => tr!("mouse-gesture-button"),
        WHEEL_MODE => tr!("mouse-wheel-mode-button"),
        SPEED_UP => tr!("mouse-speed-up-button"),
        TOP_BUTTON => tr!("mouse-top-button"),
        PRECISION => tr!("mouse-precision-button"),
        _ => tr!("mouse-speed-down-button"),
    }
}

pub fn icon_of(code: u16, lit: bool) -> Element {
    match number_of(code) {
        Some(number) => badge(label_of(number), lit),
        None => badge("·".to_owned(), lit),
    }
}

pub fn connection(mouse: &FoundMouse) -> &'static str {
    match mouse.bus {
        5 => tr!("mouse-bluetooth"),
        _ => tr!("mouse-usb"),
    }
}

fn kind_line(kind: MouseKind) -> &'static str {
    match kind {
        MouseKind::Basic => tr!("mouse-kind-basic"),
        MouseKind::Sides => tr!("mouse-kind-sides"),
        MouseKind::Ergonomic => tr!("mouse-kind-ergonomic"),
        MouseKind::Gaming => tr!("mouse-kind-gaming"),
        MouseKind::Mmo => tr!("mouse-kind-mmo"),
        MouseKind::Vertical => tr!("mouse-kind-vertical"),
        MouseKind::Trackball => tr!("mouse-kind-trackball"),
    }
}

pub fn mine(hearing: &Hearing, mouse: &FoundMouse) -> Vec<Heard> {
    hearing
        .heard
        .iter()
        .filter(|heard| (heard.vendor, heard.product) == (mouse.vendor, mouse.product))
        .copied()
        .collect()
}

pub fn last_pressed(heard: &[Heard]) -> Option<u16> {
    heard
        .iter()
        .rev()
        .find(|heard| heard.value == 1 && !is_wheel(heard.code))
        .map(|heard| heard.code)
}

pub fn is_wheel(code: u16) -> bool {
    WHEEL_CODES.contains(&code)
}

pub fn open(mut opened: State<Opened>, mouse: &FoundMouse, app: &str) {
    opened.set(Opened {
        event: mouse.event.clone(),
        app: app.to_owned(),
    });
    if let Some(link) = PageLink::current() {
        link.open(MOUSE_PAGE);
    }
}

pub fn opened_title(mice: &[FoundMouse], opened: &Opened) -> String {
    mice.iter()
        .find(|mouse| mouse.event == opened.event)
        .map_or_else(|| tr!("mouse").to_owned(), |mouse| mouse.name.clone())
}

fn changed(settings: &Mouse, mouse: &FoundMouse) -> usize {
    settings
        .model(mouse.vendor, mouse.product)
        .map_or(0, |model| model.buttons.len())
}

pub fn mice_section(mice: &[FoundMouse], settings: &Mouse, opened: State<Opened>) -> Section {
    let section = Section::titled(tr!("mouse-mice")).footer(tr!("mouse-mice-note"));
    mice.iter().fold(section, |section, mouse| {
        let model = model_of(mouse, settings);
        let kind = mouse.kind(Some(&model));
        let detail = match mouse_battery(mouse) {
            Some(percent) => tr!(
                "mouse-row-battery",
                connection = connection(mouse),
                percent = percent
            ),
            None => tr!(
                "mouse-row-buttons",
                connection = connection(mouse),
                count = shown_buttons(mouse, &model).len()
            ),
        };
        let value = match changed(settings, mouse) {
            0 => tr!("mouse-as-it-comes").to_owned(),
            count => tr!("mouse-changed", count = count),
        };
        let chosen = mouse.clone();
        section.row(
            Row::navigation(mouse.name.clone(), move |_| open(opened, &chosen, ""))
                .icon(mini(kind, &drawn(mouse, &model, kind)))
                .detail(detail)
                .with_value(value),
        )
    })
}

fn section_header(title: &'static str, action: impl IntoElement + 'static) -> HStack {
    HStack::new()
        .width(Size::fill())
        .cross_align(Alignment::Center)
        .child(Text::new(title).font(FormStyle::tengen().header_font))
        .child(Spacer::new())
        .child(action)
}

#[derive(PartialEq)]
struct AddApp {
    known: Vec<String>,
}

impl Component for AddApp {
    fn render(&self) -> impl IntoElement {
        let items: Vec<MenuItem> = installed_except(&self.known)
            .into_iter()
            .map(|entry| {
                MenuItem::action(
                    services::apps::app_id(&entry.id).to_owned(),
                    entry.name.clone(),
                )
            })
            .collect();
        let empty = items.is_empty();
        MenuButton::system_image(tr!("mouse-add-app"), Symbol::Plus, items)
            .disabled(empty)
            .on_activate(move |id: String| {
                let _ = store(&["apps", &id, "buttons"], toml::Table::new());
            })
    }
}

pub fn per_app(settings: &Mouse, mice: &[FoundMouse], opened: State<Opened>) -> Section {
    let first = mice.first().cloned();
    let header = section_header(
        tr!("mouse-per-app"),
        AddApp {
            known: settings.apps.keys().cloned().collect(),
        },
    );
    let all = Row::new(tr!("mouse-all-apps"))
        .symbol(Symbol::SquareGrid, GRAY)
        .detail(tr!("mouse-all-apps-detail"))
        .with_value(tr!("mouse-general-value"));
    let section = Section::new()
        .header(header)
        .footer(tr!("mouse-per-app-note"))
        .row(all);
    settings.apps.iter().fold(section, |section, (id, own)| {
        let (first, shown, removed) = (first.clone(), id.clone(), id.clone());
        let row = app_row(&named(id))
            .detail(tr!("mouse-own-buttons", count = own.buttons.len()))
            .with_value(tr!("mouse-own-value"))
            .control(
                IconButton::new(Symbol::Minus, tr!("mouse-remove-app")).on_press(move |_| {
                    let _ = saved("apps", unset_mouse(&["apps", &removed]));
                }),
            )
            .hover_control(Button::new(tr!("mouse-open")).on_press(move |_| {
                if let Some(mouse) = &first {
                    open(opened, mouse, &shown);
                }
            }));
        section.row(row)
    })
}

pub fn bottom() -> Section {
    let link = PageLink::current();
    Section::new().child(
        HStack::new()
            .width(Size::fill())
            .child(Spacer::new())
            .child(Button::new(tr!("mouse-pair")).on_press(move |_| {
                if let Some(link) = link {
                    link.open(BLUETOOTH);
                }
            })),
    )
}

#[derive(PartialEq)]
pub struct MousePage {
    pub mice: Vec<FoundMouse>,
    pub opened: State<Opened>,
}

impl Component for MousePage {
    fn render(&self) -> impl IntoElement {
        let settings = use_mouse_settings();
        let opened = self.opened.read().clone();
        let Some(mouse) = self
            .mice
            .iter()
            .find(|mouse| opened.event.is_empty() || mouse.event == opened.event)
        else {
            return BackToList(DOMAIN).into_element();
        };
        Page {
            mouse: mouse.clone(),
            scope: Scope {
                model: mouse.model_key(),
                app: opened.app,
            },
            settings,
            opened: self.opened,
        }
        .into_element()
    }
}

#[derive(PartialEq)]
struct Page {
    mouse: FoundMouse,
    scope: Scope,
    settings: Mouse,
    opened: State<Opened>,
}

impl Component for Page {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.mouse.event)
    }

    fn render(&self) -> impl IntoElement {
        let mouse = &self.mouse;
        let (mut opened, event) = (self.opened, mouse.event.clone());
        use_side_effect(move || {
            if opened.peek().event.is_empty() {
                opened.write().event = event.clone();
            }
        });
        let hearing = use_hearing();
        let tab = use_state(|| 0usize);
        let identifying = use_state(|| false);
        let model = model_of(mouse, &self.settings);
        let kind = mouse.kind(Some(&model));
        let hearing = hearing.read().clone();
        let heard = mine(&hearing, mouse);
        let pressed = last_pressed(&heard);
        let shown_tab = *tab.read();
        let mut names = vec![
            tr!("mouse-tab-buttons"),
            tr!("mouse-tab-wheel"),
            tr!("mouse-tab-test"),
        ];
        let abilities = mouse.abilities;
        if abilities.speed || abilities.lights || abilities.report_rate {
            names.push(tr!("mouse-tab-speed"));
        }
        let lit: Vec<u8> = pressed.and_then(number_of).into_iter().collect();
        let summary = Summary {
            mouse: mouse.clone(),
            kind,
            model: model.clone(),
            lit,
            identifying,
            hearing: hearing.clone(),
            scope: self.scope.clone(),
        };
        let form = Form::new()
            .section(Section::new().child(summary).row(scope_row(
                &self.settings,
                &self.scope,
                self.opened,
            )))
            .section(Section::new().child(tabs(tab, &names)));
        let form = match shown_tab {
            0 => buttons_tab(form, mouse, kind, &model, &self.settings, &self.scope),
            1 => wheel_tab(form, mouse, kind, &model, &self.settings, &self.scope),
            2 => test_tab(form, mouse, &model, &hearing),
            _ => speed_tab(form, mouse, &model, &self.scope),
        };
        let form = match (shown_tab, pressed) {
            (0, Some(code)) => form.highlighted(Some(button_name(code, &model).into())),
            _ => form,
        };
        form.section(forget(mouse))
    }
}

#[derive(PartialEq)]
struct Summary {
    mouse: FoundMouse,
    kind: MouseKind,
    model: MouseModel,
    lit: Vec<u8>,
    identifying: State<bool>,
    hearing: Hearing,
    scope: Scope,
}

impl Component for Summary {
    fn render(&self) -> impl IntoElement {
        let mut identifying = self.identifying;
        let mouse = &self.mouse;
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
            .child(secondary(tr!("mouse-connected")));
        let battery = mouse_battery(mouse).map(|percent| tr!("mouse-battery", percent = percent));
        let shown = shown_buttons(mouse, &self.model);
        let found = tr!("mouse-buttons-found", count = shown.len());
        let unplaced = shown
            .iter()
            .filter(|code| !number_of(**code).is_some_and(|number| has_spot(self.kind, number)))
            .count();
        let sheet = IdentifySheet {
            mouse: mouse.clone(),
            kind: self.kind,
            model: self.model.clone(),
            hearing: self.hearing.clone(),
            scope: self.scope.clone(),
            open: identifying,
        };
        let info = VStack::new()
            .width(Size::fill())
            .spacing(SPACE_1)
            .cross_align(Alignment::Start)
            .child(Text::new(mouse.name.clone()).font(HEADLINE))
            .child(secondary(format!(
                "{} · {}",
                connection(mouse),
                kind_line(self.kind)
            )))
            .child(rect().height(Size::px(SPACE_2)))
            .child(state)
            .maybe_child(battery.map(secondary))
            .child(secondary(found))
            .maybe_child((unplaced > 0).then(|| secondary(tr!("mouse-unplaced", count = unplaced))))
            .child(Spacer::new())
            .child(
                rect()
                    .child(
                        Button::new(tr!("mouse-identify")).on_press(move |_| identifying.set(true)),
                    )
                    .sheet(identifying, move || sheet.clone().into_element()),
            );
        HStack::new()
            .width(Size::fill())
            .height(Size::px(SUMMARY_HEIGHT))
            .padding(SPACE_2)
            .spacing(SPACE_2)
            .cross_align(Alignment::Center)
            .child(MouseDrawing {
                kind: self.kind,
                drawn: drawn(mouse, &self.model, self.kind),
                lit: self.lit.clone(),
            })
            .child(info)
    }
}

fn scope_row(settings: &Mouse, scope: &Scope, opened: State<Opened>) -> Row {
    let detail = match scope.app.is_empty() {
        true => tr!("mouse-for-all-detail").to_owned(),
        false => tr!("mouse-for-app-detail", app = named(&scope.app).name),
    };
    Row::new(tr!("mouse-settings-for"))
        .detail(detail)
        .control(ForApp {
            apps: settings
                .apps
                .keys()
                .map(|id| (id.clone(), named(id).name))
                .collect(),
            chosen: scope.app.clone(),
            opened,
        })
}

#[derive(PartialEq)]
struct ForApp {
    apps: Vec<(String, String)>,
    chosen: String,
    opened: State<Opened>,
}

impl Component for ForApp {
    fn render(&self) -> impl IntoElement {
        let mut adding = use_state(|| false);
        let opened = self.opened;
        let index = self
            .apps
            .iter()
            .position(|(id, _)| *id == self.chosen)
            .map_or(0, |index| index + 1);
        let ids: Vec<String> = self.apps.iter().map(|(id, _)| id.clone()).collect();
        let count = ids.len();
        let selection = use_synced(index, move |index: usize| {
            if index > count {
                let mut adding = adding;
                adding.set(true);
                return Ok(());
            }
            let app = index
                .checked_sub(1)
                .and_then(|index| ids.get(index))
                .cloned()
                .unwrap_or_default();
            let mut opened = opened;
            let event = opened.peek().event.clone();
            opened.set(Opened { event, app });
            Ok(())
        });
        let popup = PopUpButton::new(tr!("mouse-settings-for"), selection)
            .item(tr!("mouse-all-apps"))
            .separator();
        let popup = self
            .apps
            .iter()
            .fold(popup, |popup, (_, name)| popup.item(name.clone()))
            .separator()
            .item(tr!("mouse-add-app-ellipsis"));
        let known: Vec<String> = self.apps.iter().map(|(id, _)| id.clone()).collect();
        let pick = adding.read().then(|| {
            let items: Vec<MenuItem> = installed_except(&known)
                .into_iter()
                .map(|entry| {
                    MenuItem::action(
                        services::apps::app_id(&entry.id).to_owned(),
                        entry.name.clone(),
                    )
                })
                .collect();
            MenuButton::new(tr!("mouse-add-app"), items).on_activate(move |id: String| {
                if store(&["apps", &id, "buttons"], toml::Table::new()).is_ok() {
                    let mut opened = opened;
                    let event = opened.peek().event.clone();
                    opened.set(Opened { event, app: id });
                }
                adding.set(false);
            })
        });
        HStack::new()
            .spacing(SPACE_2)
            .cross_align(Alignment::Center)
            .maybe_child(pick)
            .child(popup)
    }
}

fn forget(mouse: &FoundMouse) -> Section {
    Section::new().child(Forget {
        key: mouse.model_key(),
        name: mouse.name.clone(),
    })
}

#[derive(PartialEq)]
struct Forget {
    key: String,
    name: String,
}

impl Component for Forget {
    fn render(&self) -> impl IntoElement {
        let mut asking = use_state(|| false);
        let (key, name) = (self.key.clone(), self.name.clone());
        let link = PageLink::current();
        rect()
            .width(Size::fill())
            .child(
                HStack::new()
                    .width(Size::fill())
                    .child(Button::new(tr!("mouse-forget")).on_press(move |_| asking.set(true)))
                    .child(Spacer::new()),
            )
            .alert(asking, move || {
                let key = key.clone();
                Alert::new(
                    tr!("mouse-forget-question", name = name.clone()),
                    tr!("mouse-forget-detail"),
                )
                .confirm(tr!("mouse-forget-confirm"), move |_| {
                    if saved("models", unset_mouse(&["models", &key])).is_ok()
                        && let Some(link) = link
                    {
                        link.replace(DOMAIN);
                    }
                })
                .destructive()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mouse_shows_its_common_buttons_then_the_pressed_ones_and_side_keys_once_one_was_pressed() {
        let mouse = FoundMouse {
            buttons: vec![
                BTN_LEFT,
                BTN_RIGHT,
                BTN_MIDDLE,
                BTN_SIDE,
                BTN_EXTRA,
                BTN_FORWARD,
                BTN_TASK,
            ],
            side_keys: Some("event8".to_owned()),
            ..FoundMouse::default()
        };
        let mut model = MouseModel::default();
        assert_eq!(
            shown_buttons(&mouse, &model),
            [BTN_LEFT, BTN_RIGHT, BTN_MIDDLE, BTN_SIDE, BTN_EXTRA]
        );
        assert_eq!(tested_buttons(&mouse, &model).len(), 7);
        model.seen = vec![BTN_TASK, 3];
        let shown = shown_buttons(&mouse, &model);
        assert_eq!(shown.len(), 6 + SIDE_KEYS.count());
        assert_eq!(shown[5], BTN_TASK);
        assert_eq!(code_name(13), "KEY_EQUAL");
        assert_eq!(code_name(0x101), "BTN_1");
    }
}
