use std::time::Duration;

use bk::buttons::MenuButton;
use bk::menu::MenuItem;
use bk::prelude::*;
use config::{
    ButtonAction, FoundMouse, FreeSpin, HoldAndMove, LightColor, LightEffect, Mouse, MouseKind,
    MouseMemory, MouseModel, Natural, SCROLL_SPEEDS, Saved, Sideways, WHEEL_CODES, put_back_mouse,
    saved_on_mouse,
};
use services::bus::run_in_background;
use services::pointers::Hearing;
use services::poll::use_polled;

use crate::apps::{installed_except, named};
use crate::controller_tabs::tile;
use crate::controls::{GREEN, secondary, use_synced};
use crate::localize::tr;
use crate::mouse_drawings::{THUMB_WHEEL, TILT, badge, label_of};
use crate::mouse_page::{
    Scope, button_name, code_name, handled_by_mouse, handled_name, icon_of, is_wheel, last_pressed,
    mine, shown_buttons, store, stored, tested_buttons,
};
use crate::mouse_sheets::{CommandSheet, GesturesSheet, ShortcutSheet};

const TICKS: usize = 10;
const SPEED_RANGE: (f32, f32) = (100.0, 26000.0);
const MOST_LEVELS: usize = 5;
const STEP: f64 = 120.0;
const MEMORY_LOOK: Duration = Duration::from_secs(1);

type Label = fn() -> &'static str;

const CLICKS: [(ButtonAction, Label); 5] = [
    (ButtonAction::Click, || tr!("mouse-do-click")),
    (ButtonAction::SecondaryClick, || {
        tr!("mouse-do-secondary-click")
    }),
    (ButtonAction::MiddleClick, || tr!("mouse-do-middle-click")),
    (ButtonAction::Back, || tr!("mouse-do-back")),
    (ButtonAction::Forward, || tr!("mouse-do-forward")),
];
const DESKTOP: [(ButtonAction, Label); 5] = [
    (ButtonAction::MissionControl, || {
        tr!("mouse-do-mission-control")
    }),
    (ButtonAction::AppWindows, || tr!("mouse-do-app-windows")),
    (ButtonAction::ShowDesktop, || tr!("mouse-do-show-desktop")),
    (ButtonAction::PreviousSpace, || {
        tr!("mouse-do-previous-space")
    }),
    (ButtonAction::NextSpace, || tr!("mouse-do-next-space")),
];
const MEDIA: [(ButtonAction, Label); 8] = [
    (ButtonAction::BrightnessUp, || tr!("mouse-do-brightness-up")),
    (ButtonAction::BrightnessDown, || {
        tr!("mouse-do-brightness-down")
    }),
    (ButtonAction::VolumeUp, || tr!("mouse-do-volume-up")),
    (ButtonAction::VolumeDown, || tr!("mouse-do-volume-down")),
    (ButtonAction::Mute, || tr!("mouse-do-mute")),
    (ButtonAction::PlayPause, || tr!("mouse-do-play-pause")),
    (ButtonAction::NextTrack, || tr!("mouse-do-next-track")),
    (ButtonAction::PreviousTrack, || {
        tr!("mouse-do-previous-track")
    }),
];
const OPENS: [(ButtonAction, Label); 3] = [
    (ButtonAction::Haibara, || tr!("mouse-do-haibara")),
    (ButtonAction::Fushi, || tr!("mouse-do-fushi")),
    (ButtonAction::Screenshot, || tr!("mouse-do-screenshot")),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pick {
    App,
    Keys,
    Command,
    Gestures,
}

#[derive(Clone, Debug, PartialEq)]
enum Entry {
    Set(ButtonAction),
    Shown,
    Pick(Pick),
}

pub fn plain_choices(
    first: (ButtonAction, &'static str),
) -> Vec<Vec<(ButtonAction, &'static str)>> {
    let group = |group: &[(ButtonAction, Label)]| {
        group
            .iter()
            .map(|(action, label)| (action.clone(), label()))
            .collect::<Vec<_>>()
    };
    vec![
        vec![first],
        group(&CLICKS),
        group(&DESKTOP),
        group(&MEDIA),
        group(&OPENS),
        vec![(ButtonAction::Nothing, tr!("mouse-do-nothing"))],
    ]
}

pub fn plain_name(action: &ButtonAction) -> Option<&'static str> {
    [CLICKS.as_slice(), &DESKTOP, &MEDIA, &OPENS]
        .into_iter()
        .flatten()
        .find(|(own, _)| own == action)
        .map(|(_, label)| label())
}

fn specific_name(action: &ButtonAction) -> Option<String> {
    match action {
        ButtonAction::App(id) => Some(tr!("mouse-do-open-named", app = named(id).name)),
        ButtonAction::Keys(keys) => Some(tr!("mouse-do-keys-named", keys = keys.clone())),
        ButtonAction::Command(command) if !command.name.is_empty() => Some(command.name.clone()),
        ButtonAction::Command(_) => Some(tr!("mouse-do-command").to_owned()),
        ButtonAction::HoldAndMove(_) => Some(tr!("mouse-do-hold-and-move").to_owned()),
        _ => None,
    }
}

pub fn current_action(
    settings: &Mouse,
    scope: &Scope,
    model: &MouseModel,
    code: u16,
) -> ButtonAction {
    let buttons = match scope.app.is_empty() {
        true => Some(&model.buttons),
        false => settings.apps.get(&scope.app).map(|own| &own.buttons),
    };
    buttons
        .and_then(|buttons| buttons.get(&code.to_string()))
        .cloned()
        .unwrap_or_default()
}

#[derive(Clone, PartialEq)]
pub struct ActionChoice {
    pub scope: Scope,
    pub code: u16,
    pub label: String,
    pub current: ButtonAction,
}

impl Component for ActionChoice {
    fn render(&self) -> impl IntoElement {
        let picking = use_state(|| None::<Pick>);
        let keys_open = use_state(|| false);
        let command_open = use_state(|| false);
        let gestures_open = use_state(|| false);
        let natural = ButtonAction::natural_of(self.code);
        let default_name = plain_name(&natural).unwrap_or(tr!("mouse-do-default"));
        let mut entries: Vec<(Entry, String)> = Vec::new();
        let mut separators = Vec::new();
        for group in plain_choices((ButtonAction::Default, default_name)) {
            if !entries.is_empty() {
                separators.push(entries.len());
            }
            let opens = group
                .first()
                .is_some_and(|(action, _)| *action == ButtonAction::Haibara);
            entries.extend(
                group
                    .into_iter()
                    .filter(|(action, _)| *action == ButtonAction::Default || *action != natural)
                    .map(|(action, name)| (Entry::Set(action), name.to_owned())),
            );
            if opens {
                entries.push((Entry::Pick(Pick::App), tr!("mouse-do-app").to_owned()));
                separators.push(entries.len());
                entries.extend([
                    (Entry::Pick(Pick::Keys), tr!("mouse-do-keys").to_owned()),
                    (
                        Entry::Pick(Pick::Command),
                        tr!("mouse-do-command-ellipsis").to_owned(),
                    ),
                    (
                        Entry::Pick(Pick::Gestures),
                        tr!("mouse-do-hold-and-move-ellipsis").to_owned(),
                    ),
                ]);
            }
        }
        if let Some(specific) = specific_name(&self.current) {
            entries.insert(1, (Entry::Shown, specific));
            for separator in &mut separators {
                *separator += 1;
            }
        }
        let picking_app = *picking.read() == Some(Pick::App);
        let index = entries
            .iter()
            .position(|(entry, _)| match entry {
                Entry::Pick(Pick::App) => picking_app,
                _ if picking_app => false,
                Entry::Set(action) => *action == self.current,
                Entry::Shown => true,
                Entry::Pick(_) => false,
            })
            .unwrap_or(0);
        let chosen_entries: Vec<Entry> = entries.iter().map(|(entry, _)| entry.clone()).collect();
        let (scope, code, current) = (self.scope.clone(), self.code, self.current.clone());
        let chosen = use_synced(index, move |index: usize| {
            let (mut picking, mut keys_open, mut command_open, mut gestures_open) =
                (picking, keys_open, command_open, gestures_open);
            picking.set(None);
            match chosen_entries.get(index) {
                Some(Entry::Set(action)) => scope.store_action(code, action),
                Some(Entry::Pick(pick)) => {
                    match pick {
                        Pick::App => picking.set(Some(Pick::App)),
                        Pick::Keys => keys_open.set(true),
                        Pick::Command => command_open.set(true),
                        Pick::Gestures => {
                            if !matches!(current, ButtonAction::HoldAndMove(_)) {
                                let gestures = ButtonAction::HoldAndMove(Box::default());
                                scope.store_action(code, &gestures)?;
                            }
                            gestures_open.set(true);
                        }
                    }
                    Ok(())
                }
                _ => Ok(()),
            }
        });
        let mut popup = PopUpButton::new(self.label.clone(), chosen);
        for (index, (_, name)) in entries.into_iter().enumerate() {
            if separators.contains(&index) {
                popup = popup.separator();
            }
            popup = popup.item(name);
        }
        let scope = self.scope.clone();
        let apps = (*picking.read() == Some(Pick::App)).then(|| {
            let items: Vec<MenuItem> = installed_except(&[])
                .into_iter()
                .map(|entry| {
                    MenuItem::action(
                        services::apps::app_id(&entry.id).to_owned(),
                        entry.name.clone(),
                    )
                })
                .collect();
            MenuButton::new(tr!("mouse-do-app"), items).on_activate(move |id: String| {
                let _ = scope.store_action(code, &ButtonAction::App(id));
                let mut picking = picking;
                picking.set(None);
            })
        });
        let keys = match &self.current {
            ButtonAction::Keys(keys) => keys.clone(),
            _ => String::new(),
        };
        let command = match &self.current {
            ButtonAction::Command(command) => command.clone(),
            _ => config::OwnCommand::default(),
        };
        let gestures = match &self.current {
            ButtonAction::HoldAndMove(gestures) => (**gestures).clone(),
            _ => HoldAndMove::default(),
        };
        let (label, scope) = (self.label.clone(), self.scope.clone());
        let (keys_sheet, command_sheet, gestures_sheet) = (
            ShortcutSheet {
                scope: scope.clone(),
                code,
                label: label.clone(),
                keys,
                open: keys_open,
            },
            CommandSheet {
                scope: scope.clone(),
                code,
                label: label.clone(),
                command,
                open: command_open,
            },
            GesturesSheet {
                scope,
                code,
                label,
                gestures,
                open: gestures_open,
            },
        );
        HStack::new()
            .spacing(SPACE_2)
            .cross_align(Alignment::Center)
            .maybe_child(apps)
            .child(
                rect()
                    .child(popup)
                    .sheet(keys_open, move || keys_sheet.clone().into_element())
                    .sheet(command_open, move || command_sheet.clone().into_element())
                    .sheet(gestures_open, move || gestures_sheet.clone().into_element()),
            )
    }
}

#[derive(PartialEq)]
struct ModelSwitch {
    scope: Scope,
    key: &'static str,
    label: &'static str,
    on: bool,
}

impl Component for ModelSwitch {
    fn render(&self) -> impl IntoElement {
        let (scope, key) = (self.scope.clone(), self.key);
        let shown = use_synced(self.on, move |on| scope.store_model(key, on));
        Switch::new(self.label, shown).size(ControlSize::Mini)
    }
}

#[derive(PartialEq)]
struct ModelSlider {
    scope: Scope,
    key: &'static str,
    label: &'static str,
    value: f32,
    range: (f32, f32),
    ends: [&'static str; 2],
}

impl Component for ModelSlider {
    fn render(&self) -> impl IntoElement {
        let (scope, key) = (self.scope.clone(), self.key);
        let shown = use_synced(self.value, move |value: f32| scope.store_model(key, value));
        let slider = Slider::new(self.label, shown)
            .range(self.range.0..=self.range.1)
            .number_of_tick_marks(TICKS);
        match self.ends[0].is_empty() {
            true => slider,
            false => slider.labels(&self.ends),
        }
    }
}

#[derive(PartialEq)]
struct Choice<T: Copy + PartialEq + serde::Serialize + 'static> {
    scope: Scope,
    key: &'static str,
    here: bool,
    label: &'static str,
    choices: Vec<(T, String)>,
    current: T,
}

impl<T: Copy + PartialEq + serde::Serialize + 'static> Component for Choice<T> {
    fn render(&self) -> impl IntoElement {
        let index = self
            .choices
            .iter()
            .position(|(choice, _)| *choice == self.current)
            .unwrap_or_default();
        let (scope, key, here) = (self.scope.clone(), self.key, self.here);
        let values: Vec<T> = self.choices.iter().map(|(choice, _)| *choice).collect();
        let chosen = use_synced(index, move |index: usize| {
            let value = stored(&values[index])?;
            match here {
                true => scope.store_here(key, value),
                false => scope.store_model(key, value),
            }
        });
        self.choices
            .iter()
            .fold(PopUpButton::new(self.label, chosen), |popup, (_, name)| {
                popup.item(name.clone())
            })
    }
}

fn labeled<T>(choices: Vec<(T, &'static str)>) -> Vec<(T, String)> {
    choices
        .into_iter()
        .map(|(choice, label)| (choice, label.to_owned()))
        .collect()
}

pub fn buttons_tab(
    form: Form,
    mouse: &FoundMouse,
    kind: MouseKind,
    model: &MouseModel,
    settings: &Mouse,
    scope: &Scope,
) -> Form {
    let rows = shown_buttons(mouse, model).into_iter().map(|code| {
        let label = button_name(code, model);
        Row::new(label.clone())
            .icon(icon_of(code, false))
            .control(ActionChoice {
                scope: scope.clone(),
                code,
                label,
                current: current_action(settings, scope, model, code),
            })
    });
    let handled = handled_by_mouse(mouse, kind).iter().map(|number| {
        Row::new(handled_name(*number))
            .icon(badge(label_of(*number), false))
            .detail(tr!("mouse-handled-detail"))
            .with_value(tr!("mouse-handled"))
    });
    let buttons = rows.chain(handled).fold(
        Section::new().footer(tr!("mouse-buttons-note")),
        Section::row,
    );
    let restore_scope = scope.clone();
    let repeat = Section::new()
        .row(
            Row::new(tr!("mouse-repeat"))
                .detail(tr!("mouse-repeat-detail"))
                .control(ModelSwitch {
                    scope: scope.clone(),
                    key: "repeat",
                    label: tr!("mouse-repeat"),
                    on: model.repeat,
                }),
        )
        .child(HStack::new().padding(SPACE_2).child(
            Button::new(tr!("mouse-restore-buttons")).on_press(move |_| {
                let _ = restore_scope.restore_buttons();
            }),
        ));
    form.section(buttons).section(repeat)
}

pub fn wheel_tab(
    form: Form,
    mouse: &FoundMouse,
    kind: MouseKind,
    model: &MouseModel,
    settings: &Mouse,
    scope: &Scope,
) -> Form {
    let ergonomic = kind == MouseKind::Ergonomic;
    let mut section = Section::new()
        .row(Row::new(tr!("scrolling-speed")).control(ModelSlider {
            scope: scope.clone(),
            key: "scroll-speed",
            label: tr!("scrolling-speed"),
            value: model.scroll_speed.unwrap_or(settings.scroll_speed),
            range: SCROLL_SPEEDS.into_inner(),
            ends: [tr!("speed-slow"), tr!("speed-fast")],
        }))
        .row(
            Row::new(tr!("natural-scrolling"))
                .detail(tr!("mouse-natural-detail"))
                .control(Choice {
                    scope: scope.clone(),
                    key: "natural",
                    here: false,
                    label: tr!("natural-scrolling"),
                    choices: labeled(vec![
                        (Natural::AsMouse, tr!("mouse-natural-as-mouse")),
                        (Natural::Natural, tr!("mouse-natural-on")),
                        (Natural::Reversed, tr!("mouse-natural-reversed")),
                    ]),
                    current: model.natural,
                }),
        )
        .row(
            Row::new(tr!("mouse-smooth"))
                .detail(tr!("mouse-smooth-detail"))
                .control(ModelSwitch {
                    scope: scope.clone(),
                    key: "smooth-scrolling",
                    label: tr!("mouse-smooth"),
                    on: model.smooth_scrolling,
                }),
        );
    if mouse.sideways {
        let label = if ergonomic {
            tr!("mouse-thumb-wheel")
        } else {
            tr!("mouse-tilt")
        };
        let number = if ergonomic { THUMB_WHEEL } else { TILT };
        let row = Row::new(label).icon(badge(label_of(number), false));
        let current = settings
            .apps
            .get(&scope.app)
            .and_then(|own| own.sideways)
            .unwrap_or(model.sideways);
        section = section.row(row.control(Choice {
            scope: scope.clone(),
            key: "sideways",
            here: true,
            label,
            choices: labeled(vec![
                (Sideways::Scroll, tr!("mouse-sideways-scroll")),
                (Sideways::Volume, tr!("mouse-sideways-volume")),
                (Sideways::Brightness, tr!("mouse-sideways-brightness")),
                (Sideways::Tabs, tr!("mouse-sideways-tabs")),
                (Sideways::Spaces, tr!("mouse-sideways-spaces")),
                (Sideways::Zoom, tr!("mouse-sideways-zoom")),
                (Sideways::Nothing, tr!("mouse-do-nothing")),
            ]),
            current,
        }));
    }
    if ergonomic && mouse.sideways {
        section = section.row(
            Row::new(tr!("mouse-invert-thumb-wheel")).control(ModelSwitch {
                scope: scope.clone(),
                key: "invert-sideways",
                label: tr!("mouse-invert-thumb-wheel"),
                on: model.invert_sideways,
            }),
        );
    }
    let form = form.section(section);
    match mouse.abilities.free_spin {
        true => form.section(
            Section::new().row(
                Row::new(tr!("mouse-free-spin"))
                    .detail(tr!("mouse-free-spin-detail"))
                    .control(Choice {
                        scope: scope.clone(),
                        key: "free-spin",
                        here: false,
                        label: tr!("mouse-free-spin"),
                        choices: labeled(vec![
                            (FreeSpin::Fast, tr!("mouse-free-spin-fast")),
                            (FreeSpin::Always, tr!("mouse-free-spin-always")),
                            (FreeSpin::Never, tr!("mouse-free-spin-never")),
                        ]),
                        current: model.free_spin,
                    }),
            ),
        ),
        false => form,
    }
}

pub fn test_tab(form: Form, mouse: &FoundMouse, model: &MouseModel, hearing: &Hearing) -> Form {
    let heard = mine(hearing, mouse);
    let last = last_pressed(&heard);
    let tested = tested_buttons(mouse, model);
    let responded: Vec<u16> = heard
        .iter()
        .filter(|heard| heard.value == 1 && !is_wheel(heard.code))
        .map(|heard| heard.code)
        .collect();
    let rows = tested.iter().map(|code| {
        let answered = responded.contains(code);
        let dot = rect()
            .width(Size::px(8.0))
            .height(Size::px(8.0))
            .corner_radius(4.0)
            .background_style(match answered {
                true => ShapeStyle::Color(GREEN),
                false => ShapeStyle::Role(Role::SystemFill),
            });
        Row::new(button_name(*code, model))
            .detail(code_name(*code))
            .icon(icon_of(*code, Some(*code) == last))
            .control(
                HStack::new()
                    .spacing(SPACE_1)
                    .cross_align(Alignment::Center)
                    .child(dot)
                    .child(secondary(if answered {
                        tr!("mouse-responded")
                    } else {
                        tr!("mouse-not-pressed")
                    })),
            )
    });
    let fresh: Vec<u16> = responded
        .iter()
        .copied()
        .filter(|code| !tested.contains(code))
        .collect();
    let vertical: f64 = heard
        .iter()
        .filter(|heard| heard.code == WHEEL_CODES[0])
        .map(|heard| f64::from(heard.value))
        .sum();
    let steps = vertical / STEP;
    let arrow = if steps < 0.0 { "↑" } else { "↓" };
    let tiles = HStack::new()
        .width(Size::fill())
        .spacing(SPACE_2)
        .padding(SPACE_2)
        .child(tile(
            tr!("mouse-last-button").to_owned(),
            last.map_or_else(|| "—".to_owned(), |code| button_name(code, model)),
            last.map_or_else(String::new, code_name),
            false,
        ))
        .child(tile(
            tr!("mouse-wheel").to_owned(),
            tr!(
                "mouse-wheel-steps",
                arrow = arrow,
                steps = format!("{:.0}", steps.abs())
            ),
            tr!("mouse-fine-steps", steps = format!("{:.0}", vertical.abs())),
            false,
        ))
        .child(tile(
            tr!("mouse-movement").to_owned(),
            tr!("mouse-moved", distance = format!("{:.0}", hearing.moved)),
            tr!("mouse-unaccelerated").to_owned(),
            false,
        ));
    form.section(
        Section::new().footer(tr!("mouse-test-note")).child(
            VStack::new()
                .width(Size::fill())
                .child(tiles)
                .child(Remember {
                    model: mouse.model_key(),
                    seen: model.seen.clone(),
                    fresh,
                }),
        ),
    )
    .section(rows.fold(Section::new(), Section::row))
}

#[derive(PartialEq)]
pub struct Remember {
    pub model: String,
    pub seen: Vec<u16>,
    pub fresh: Vec<u16>,
}

impl Component for Remember {
    fn render(&self) -> impl IntoElement {
        let mut written = use_state(Vec::<u16>::new);
        let new: Vec<u16> = self
            .fresh
            .iter()
            .copied()
            .filter(|code| !self.seen.contains(code) && !written.peek().contains(code))
            .collect();
        if !new.is_empty() {
            let mut seen = self.seen.clone();
            seen.extend(&new);
            let seen: Vec<i64> = seen.into_iter().map(i64::from).collect();
            if store(&["models", &self.model, "seen"], seen).is_ok() {
                written.write().extend(new);
            }
        }
        rect()
    }
}

fn level_name(index: usize) -> String {
    let number = index + 1;
    tr!("mouse-level", number = number)
}

pub fn speed_tab(
    form: Form,
    mouse: &FoundMouse,
    model: &MouseModel,
    scope: &Scope,
    memory: Memory,
) -> Form {
    let abilities = &mouse.abilities;
    if abilities.memory == MouseMemory::NeedsRatbag {
        return form
            .section(Section::new().row(
                Row::new(tr!("mouse-needs-ratbag")).detail(tr!("mouse-needs-ratbag-detail")),
            ));
    }
    let levels = &model.speed_levels;
    let level = (model.speed_level as usize).min(levels.len().saturating_sub(1));
    let tiles = levels.iter().enumerate().fold(
        HStack::new()
            .width(Size::fill())
            .spacing(SPACE_2)
            .padding(SPACE_2),
        |row, (index, value): (usize, &u32)| {
            row.child(tile(
                level_name(index),
                tr!("mouse-dots-per-inch", value = value.to_string()),
                String::new(),
                index == level,
            ))
        },
    );
    let speed = Section::titled(tr!("mouse-speed-levels"))
        .child(tiles)
        .row(
            Row::new(tr!("mouse-level-in-use")).control(Choice {
                scope: scope.clone(),
                key: "speed-level",
                here: false,
                label: tr!("mouse-level-in-use"),
                choices: (0..levels.len() as u32)
                    .map(|index| (index, level_name(index as usize)))
                    .collect(),
                current: level as u32,
            }),
        )
        .row(Row::new(level_name(level)).control(Level {
            scope: scope.clone(),
            levels: levels.clone(),
            level,
        }))
        .child(AddLevel {
            scope: scope.clone(),
            levels: levels.clone(),
            most: abilities.levels.min(MOST_LEVELS),
        });
    let lights = Section::titled(tr!("mouse-lights"))
        .row(Row::new(tr!("mouse-light-color")).control(Choice {
            scope: scope.clone(),
            key: "light-color",
            here: false,
            label: tr!("mouse-light-color"),
            choices: labeled(vec![
                (LightColor::Accent, tr!("mouse-light-accent")),
                (LightColor::Multicolor, tr!("mouse-light-multicolor")),
                (LightColor::Off, tr!("mouse-light-off")),
            ]),
            current: model.light_color,
        }))
        .row(Row::new(tr!("mouse-light-effect")).control(Choice {
            scope: scope.clone(),
            key: "light-effect",
            here: false,
            label: tr!("mouse-light-effect"),
            choices: labeled(vec![
                (LightEffect::Steady, tr!("mouse-light-steady")),
                (LightEffect::Breathe, tr!("mouse-light-breathe")),
                (LightEffect::Wave, tr!("mouse-light-wave")),
                (LightEffect::OnPress, tr!("mouse-light-on-press")),
            ]),
            current: model.light_effect,
        }))
        .row(
            Row::new(tr!("mouse-light-brightness")).control(ModelSlider {
                scope: scope.clone(),
                key: "light-brightness",
                label: tr!("mouse-light-brightness"),
                value: model.light_brightness,
                range: (0.0, 1.0),
                ends: ["", ""],
            }),
        );
    let lights = match abilities.memory {
        MouseMemory::Always => lights,
        _ => lights.row(
            Row::new(tr!("mouse-lights-off-with-display")).control(ModelSwitch {
                scope: scope.clone(),
                key: "lights-off-with-display",
                label: tr!("mouse-lights-off-with-display"),
                on: model.lights_off_with_display,
            }),
        ),
    };
    let rate = abilities
        .report_rates
        .iter()
        .copied()
        .min_by_key(|rate| rate.abs_diff(model.report_rate))
        .unwrap_or_default();
    let sending = Section::titled(tr!("mouse-sending")).row(
        Row::new(tr!("mouse-report-rate"))
            .detail(tr!("mouse-report-rate-detail"))
            .control(Choice {
                scope: scope.clone(),
                key: "report-rate",
                here: false,
                label: tr!("mouse-report-rate"),
                choices: abilities
                    .report_rates
                    .iter()
                    .copied()
                    .map(|rate: u32| (rate, tr!("mouse-hertz", value = rate)))
                    .collect(),
                current: rate,
            }),
    );
    let acts = abilities.memory != MouseMemory::Always || model.save_on_mouse;
    let form = [
        (abilities.levels > 0, speed),
        (abilities.lights, lights),
        (!abilities.report_rates.is_empty(), sending),
    ]
    .into_iter()
    .filter(|(able, _)| *able && acts)
    .fold(form, |form, (_, section)| form.section(section));
    match abilities.memory {
        MouseMemory::Closed => form,
        _ => form.section(memory_section(mouse, model, scope, memory)),
    }
}

#[derive(Clone, Copy)]
pub struct Memory {
    saved: State<Saved>,
    refused: State<bool>,
}

pub fn use_memory(mouse: &FoundMouse) -> Memory {
    let polled = mouse.clone();
    Memory {
        saved: use_polled(
            MEMORY_LOOK,
            || saved_on_mouse(mouse),
            move || saved_on_mouse(&polled),
        ),
        refused: use_state(|| false),
    }
}

fn memory_section(
    mouse: &FoundMouse,
    model: &MouseModel,
    scope: &Scope,
    Memory { saved, mut refused }: Memory,
) -> Section {
    let saved = *saved.read();
    let section = Section::new().row(
        Row::new(tr!("mouse-save"))
            .detail(match mouse.abilities.memory {
                MouseMemory::Always => tr!("mouse-save-always-detail"),
                _ => tr!("mouse-save-detail"),
            })
            .control(ModelSwitch {
                scope: scope.clone(),
                key: "save-on-mouse",
                label: tr!("mouse-save"),
                on: model.save_on_mouse,
            }),
    );
    let section = match model.save_on_mouse && saved.failed {
        true => {
            section.row(Row::new(tr!("mouse-save-failed")).detail(tr!("mouse-save-failed-detail")))
        }
        false => section,
    };
    if !saved.can_put_back {
        return section;
    }
    let mouse = mouse.clone();
    section.row(
        Row::new(tr!("mouse-put-back"))
            .detail(match *refused.read() {
                true => tr!("mouse-put-back-failed"),
                false => tr!("mouse-put-back-detail"),
            })
            .control(
                Button::new(tr!("mouse-put-back-button")).on_press(move |_| {
                    let mouse = mouse.clone();
                    run_in_background(
                        move || put_back_mouse(&mouse),
                        move |result| refused.set(result.is_err()),
                    );
                }),
            ),
    )
}

#[derive(PartialEq)]
struct Level {
    scope: Scope,
    levels: Vec<u32>,
    level: usize,
}

impl Component for Level {
    fn render(&self) -> impl IntoElement {
        let (scope, levels, level) = (self.scope.clone(), self.levels.clone(), self.level);
        let value = levels.get(level).copied().unwrap_or_default() as f32;
        let shown = use_synced(value, move |value: f32| {
            let mut changed: Vec<i64> = levels.iter().map(|level| i64::from(*level)).collect();
            if let Some(slot) = changed.get_mut(level) {
                *slot = value.round() as i64;
            }
            scope.store_model("speed-levels", changed)
        });
        Slider::new(tr!("mouse-speed-levels"), shown)
            .range(SPEED_RANGE.0..=SPEED_RANGE.1)
            .number_of_tick_marks(TICKS)
    }
}

#[derive(PartialEq)]
struct AddLevel {
    scope: Scope,
    levels: Vec<u32>,
    most: usize,
}

impl Component for AddLevel {
    fn render(&self) -> impl IntoElement {
        let (scope, levels) = (self.scope.clone(), self.levels.clone());
        let full = levels.len() >= self.most;
        HStack::new().padding(SPACE_2).child(
            Button::new(tr!("mouse-add-level"))
                .disabled(full)
                .on_press(move |_| {
                    let next = levels
                        .last()
                        .map_or(800, |last| last * 2)
                        .min(SPEED_RANGE.1 as u32);
                    let mut added: Vec<i64> =
                        levels.iter().map(|level| i64::from(*level)).collect();
                    added.push(i64::from(next));
                    let _ = scope.store_model("speed-levels", added);
                }),
        )
    }
}
