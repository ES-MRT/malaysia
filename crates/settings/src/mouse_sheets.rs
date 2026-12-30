use bk::app::Shortcut;
use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use config::{
    BTN_LEFT, ButtonAction, FoundMouse, HOLD_DISTANCES, HoldAndMove, MouseKind, MouseModel,
    OwnCommand, WhenDone, finished, pressed_keys,
};
use people::spinner;
use services::bus::run_while_shown;
use services::pointers::Hearing;

use crate::controls::{secondary, use_synced};
use crate::localize::tr;
use crate::mouse_drawings::{number_of, small};
use crate::mouse_page::{
    Scope, button_name, code_name, drawn, is_wheel, shown_buttons, store, stored,
};
use crate::mouse_tabs::plain_choices;

const SHEET_WIDTH: f32 = 420.0;
const FIELD_WIDTH: f32 = 260.0;
const PLAIN_GROUPS: usize = 5;

fn title(text: impl Into<std::borrow::Cow<'static, str>>) -> Text {
    Text::new(text).font(HEADLINE)
}

fn labeled(label: &'static str, control: impl IntoElement + 'static) -> HStack {
    HStack::new()
        .width(Size::fill())
        .spacing(SPACE_2)
        .cross_align(Alignment::Center)
        .child(Text::new(label))
        .child(Spacer::new())
        .child(control)
}

fn grouped_popup(
    label: &'static str,
    groups: Vec<Vec<(ButtonAction, &'static str)>>,
    chosen: State<usize>,
) -> PopUpButton {
    let mut popup = PopUpButton::new(label, chosen);
    for (index, group) in groups.into_iter().enumerate() {
        if index > 0 {
            popup = popup.separator();
        }
        for (_, name) in group {
            popup = popup.item(name);
        }
    }
    popup
}

#[derive(Clone, PartialEq)]
pub struct IdentifySheet {
    pub mouse: FoundMouse,
    pub kind: MouseKind,
    pub model: MouseModel,
    pub hearing: Hearing,
    pub scope: Scope,
    pub open: State<bool>,
}

impl IdentifySheet {
    fn found(&self, start: usize) -> Option<u16> {
        let fresh = self.hearing.total.saturating_sub(start);
        let heard = &self.hearing.heard;
        heard[heard.len().saturating_sub(fresh)..]
            .iter()
            .find(|heard| {
                (heard.vendor, heard.product) == (self.mouse.vendor, self.mouse.product)
                    && heard.value == 1
                    && !is_wheel(heard.code)
                    && heard.code != BTN_LEFT
            })
            .map(|heard| heard.code)
    }
}

impl Component for IdentifySheet {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let start = use_state(|| self.hearing.total);
        let found = self.found(*start.peek());
        let mut name = use_state(String::new);
        let mut named_for = use_state(|| None::<u16>);
        if *named_for.peek() != found {
            named_for.set(found);
            name.set(found.map_or_else(String::new, |code| button_name(code, &self.model)));
        }
        let groups = plain_choices((ButtonAction::Default, tr!("mouse-do-default")));
        let actions: Vec<ButtonAction> = groups
            .iter()
            .flatten()
            .map(|(action, _)| action.clone())
            .collect();
        let chosen = use_state(|| 0usize);
        let drawn = drawn(&self.mouse, &self.model, self.kind);
        let Some(code) = found else {
            return VStack::new()
                .width(Size::px(SHEET_WIDTH))
                .spacing(SPACE_3)
                .child(title(tr!("mouse-identify-title")))
                .child(secondary(tr!("mouse-identify-detail")))
                .child(small(self.kind, &drawn, &[]))
                .child(spinner(tr!("mouse-waiting")))
                .child(
                    HStack::new()
                        .width(Size::fill())
                        .child(Spacer::new())
                        .child(
                            Button::new(tr!("cancel"))
                                .keyboard_shortcut(Shortcut::CANCEL_ACTION)
                                .on_press(move |_| open.set(false)),
                        ),
                )
                .into_element();
        };
        let listed = shown_buttons(&self.mouse, &self.model).contains(&code);
        let arrives = tr!("mouse-arrives-as", name = code_name(code), code = code);
        let listed_text = if listed {
            tr!("mouse-was-listed")
        } else {
            tr!("mouse-was-not-listed")
        };
        let lit: Vec<u8> = number_of(code).into_iter().collect();
        let (model, scope, plain) = (
            self.model.clone(),
            self.scope.clone(),
            button_name(code, &MouseModel::default()),
        );
        VStack::new()
            .width(Size::px(SHEET_WIDTH))
            .spacing(SPACE_3)
            .child(title(tr!("mouse-found")))
            .child(secondary(format!("{arrives} {listed_text}")))
            .child(small(self.kind, &drawn, &lit))
            .child(labeled(
                tr!("mouse-button-name"),
                rect()
                    .width(Size::px(FIELD_WIDTH))
                    .child(TextField::new(name, tr!("mouse-button-name"))),
            ))
            .child(labeled(
                tr!("mouse-does"),
                grouped_popup(tr!("mouse-does"), groups, chosen),
            ))
            .child(SheetButtons::new(
                tr!("cancel"),
                move |_| open.set(false),
                tr!("mouse-add"),
                move |_| {
                    let key = scope.model.clone();
                    let code_key = code.to_string();
                    let mut stored_all = Ok(());
                    if !listed {
                        let mut seen: Vec<i64> =
                            model.seen.iter().map(|code| i64::from(*code)).collect();
                        seen.push(i64::from(code));
                        stored_all = stored_all.and(store(&["models", &key, "seen"], seen));
                    }
                    let given = name.peek().trim().to_owned();
                    if !given.is_empty() && given != plain {
                        stored_all =
                            stored_all.and(store(&["models", &key, "names", &code_key], given));
                    }
                    if let Some(action) = actions
                        .get(*chosen.peek())
                        .filter(|action| **action != ButtonAction::Default)
                    {
                        stored_all = stored_all.and(scope.store_action(code, action));
                    }
                    if stored_all.is_ok() {
                        open.set(false);
                    }
                },
            ))
            .into_element()
    }
}

#[derive(Clone, PartialEq)]
pub struct ShortcutSheet {
    pub scope: Scope,
    pub code: u16,
    pub label: String,
    pub keys: String,
    pub open: State<bool>,
}

impl Component for ShortcutSheet {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let mut pressed = use_state(|| self.keys.clone());
        let shown = match pressed.read().is_empty() {
            true => tr!("mouse-shortcut-waiting").to_owned(),
            false => pressed.read().clone(),
        };
        let field = rect()
            .width(Size::fill())
            .padding(SPACE_3)
            .corner_radius(8.0)
            .center()
            .background_style(ShapeStyle::Role(Role::SystemFill))
            .on_key_down(move |event: Event<KeyboardEventData>| {
                event.prevent_default();
                let held = config::Held {
                    control: event.modifiers.contains(Modifiers::CONTROL),
                    option: event.modifiers.contains(Modifiers::ALT),
                    shift: event.modifiers.contains(Modifiers::SHIFT),
                    command: event.modifiers.contains(Modifiers::META),
                };
                if let Some(keys) =
                    pressed_keys(held, &event.key.to_string(), &event.code.to_string())
                {
                    pressed.set(keys);
                }
            })
            .child(Text::new(shown).font(TITLE_3));
        let (scope, code) = (self.scope.clone(), self.code);
        VStack::new()
            .width(Size::px(SHEET_WIDTH))
            .spacing(SPACE_3)
            .child(title(tr!(
                "mouse-shortcut-title",
                button = self.label.clone()
            )))
            .child(secondary(tr!("mouse-shortcut-detail")))
            .child(field)
            .child(secondary(tr!("mouse-shortcut-note")))
            .child(SheetButtons::new(
                tr!("cancel"),
                move |_| open.set(false),
                tr!("mouse-done"),
                move |_| {
                    let keys = pressed.peek().clone();
                    if keys.is_empty()
                        || scope.store_action(code, &ButtonAction::Keys(keys)).is_ok()
                    {
                        open.set(false);
                    }
                },
            ))
    }
}

#[derive(Clone, PartialEq)]
pub struct CommandSheet {
    pub scope: Scope,
    pub code: u16,
    pub label: String,
    pub command: OwnCommand,
    pub open: State<bool>,
}

fn command_of(name: &State<String>, line: &State<String>, when: usize) -> OwnCommand {
    OwnCommand {
        name: name.peek().trim().to_owned(),
        line: line.peek().clone(),
        when_done: match when {
            0 => WhenDone::Nothing,
            _ => WhenDone::Notice,
        },
    }
}

impl Component for CommandSheet {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let name = use_state(|| self.command.name.clone());
        let line = use_state(|| self.command.line.clone());
        let when = use_state(|| usize::from(self.command.when_done == WhenDone::Notice));
        let mut tried = use_state(|| None::<Result<(), String>>);
        let told = tried.read().clone().map(|outcome| match outcome {
            Ok(()) => tr!("mouse-command-worked").to_owned(),
            Err(reason) => tr!("mouse-command-failed", reason = reason),
        });
        let (scope, code) = (self.scope.clone(), self.code);
        VStack::new()
            .width(Size::px(SHEET_WIDTH))
            .spacing(SPACE_3)
            .child(title(tr!(
                "mouse-command-title",
                button = self.label.clone()
            )))
            .child(labeled(
                tr!("mouse-command-name"),
                rect()
                    .width(Size::px(FIELD_WIDTH))
                    .child(TextField::new(name, tr!("mouse-command-name"))),
            ))
            .child(Text::new(tr!("mouse-command-line")).width(Size::fill()))
            .child(TextField::new(line, tr!("mouse-command-line")))
            .child(labeled(
                tr!("mouse-while-running"),
                PopUpButton::new(tr!("mouse-while-running"), when)
                    .item(tr!("mouse-when-done-nothing"))
                    .item(tr!("mouse-when-done-notice")),
            ))
            .child(secondary(tr!("mouse-command-note")).width(Size::fill()))
            .maybe_child(told.map(|told| secondary(told).width(Size::fill())))
            .child(
                HStack::new()
                    .width(Size::fill())
                    .spacing(SPACE_2)
                    .child(Button::new(tr!("mouse-try-now")).on_press(move |_| {
                        let command = command_of(&name, &line, *when.peek());
                        run_while_shown(
                            move || {
                                command
                                    .process()
                                    .spawn()
                                    .map_err(|error| error.to_string())
                                    .and_then(finished)
                            },
                            move |outcome| tried.set(Some(outcome)),
                        );
                    }))
                    .child(Spacer::new())
                    .child(SheetButtons::new(
                        tr!("cancel"),
                        move |_| open.set(false),
                        tr!("mouse-done"),
                        move |_| {
                            let command = command_of(&name, &line, *when.peek());
                            if command.line.trim().is_empty()
                                || scope
                                    .store_action(code, &ButtonAction::Command(command))
                                    .is_ok()
                            {
                                open.set(false);
                            }
                        },
                    )),
            )
    }
}

#[derive(Clone, PartialEq)]
pub struct GesturesSheet {
    pub scope: Scope,
    pub code: u16,
    pub label: String,
    pub gestures: HoldAndMove,
    pub open: State<bool>,
}

impl Component for GesturesSheet {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let gestures = &self.gestures;
        let directions = [
            ("press", tr!("mouse-gesture-press"), &gestures.press),
            ("up", tr!("mouse-gesture-up"), &gestures.up),
            ("down", tr!("mouse-gesture-down"), &gestures.down),
            ("left", tr!("mouse-gesture-left"), &gestures.left),
            ("right", tr!("mouse-gesture-right"), &gestures.right),
        ];
        let rows = directions.into_iter().map(|(key, label, current)| {
            labeled(
                label,
                GestureChoice {
                    scope: self.scope.clone(),
                    code: self.code,
                    key,
                    label,
                    current: current.clone(),
                },
            )
        });
        VStack::new()
            .width(Size::px(SHEET_WIDTH))
            .spacing(SPACE_3)
            .child(title(tr!(
                "mouse-gestures-title",
                button = self.label.clone()
            )))
            .child(secondary(tr!("mouse-gestures-detail")))
            .children(rows)
            .child(labeled(
                tr!("mouse-gesture-distance"),
                Distance {
                    scope: self.scope.clone(),
                    code: self.code,
                    value: gestures.distance,
                },
            ))
            .child(
                HStack::new()
                    .width(Size::fill())
                    .child(Spacer::new())
                    .child(
                        Button::new(tr!("mouse-done"))
                            .keyboard_shortcut(Shortcut::CANCEL_ACTION)
                            .on_press(move |_| open.set(false)),
                    ),
            )
    }
}

#[derive(PartialEq)]
struct GestureChoice {
    scope: Scope,
    code: u16,
    key: &'static str,
    label: &'static str,
    current: ButtonAction,
}

impl Component for GestureChoice {
    fn render(&self) -> impl IntoElement {
        let groups: Vec<Vec<(ButtonAction, &'static str)>> =
            plain_choices((ButtonAction::Nothing, tr!("mouse-do-nothing")))
                .into_iter()
                .take(PLAIN_GROUPS)
                .collect();
        let actions: Vec<ButtonAction> = groups
            .iter()
            .flatten()
            .map(|(action, _)| action.clone())
            .collect();
        let index = actions
            .iter()
            .position(|action| *action == self.current)
            .unwrap_or_default();
        let (scope, code, key) = (self.scope.clone(), self.code, self.key);
        let chosen = use_synced(index, move |index: usize| {
            scope.store_in_action(code, &[key], stored(&actions[index])?)
        });
        grouped_popup(self.label, groups, chosen)
    }
}

#[derive(PartialEq)]
struct Distance {
    scope: Scope,
    code: u16,
    value: f32,
}

impl Component for Distance {
    fn render(&self) -> impl IntoElement {
        let (scope, code) = (self.scope.clone(), self.code);
        let shown = use_synced(self.value, move |value: f32| {
            scope.store_in_action(code, &["distance"], value.into())
        });
        rect().width(Size::px(FIELD_WIDTH)).child(
            Slider::new(tr!("mouse-gesture-distance"), shown)
                .range(*HOLD_DISTANCES.start()..=*HOLD_DISTANCES.end())
                .labels(&[tr!("mouse-short"), tr!("mouse-long")]),
        )
    }
}
