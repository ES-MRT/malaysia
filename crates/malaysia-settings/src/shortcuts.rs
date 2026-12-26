use bk::app::use_watched;
use bk::interaction::use_interaction;
use bk::menu::format_shortcut;
use bk::platform::WindowControls;
use bk::prelude::*;
use malaysia_config::{
    Held, Keyboard, SHORTCUTS, Shortcut, ShortcutGroup, domain_path, pressed_keys,
};
use malaysia_design::{
    SETTINGS_SHORTCUT_GROUPS_WIDTH, SETTINGS_SHORTCUT_RADIUS, SETTINGS_SHORTCUTS_HEIGHT,
    SETTINGS_SHORTCUTS_WIDTH,
};

use crate::controls::{embedded, saved, symbol, use_synced};
use crate::localize::{LOADER, tr};
use torin::prelude::{Content, Gaps};

const DOMAIN: &str = "keyboard";
const GROUPS: [(&str, Symbol); 8] = [
    ("dock", Symbol::MenubarDockRectangle),
    ("mission-control", Symbol::SquaresBelowRectangle),
    ("windows", Symbol::MacWindowOnRectangle),
    ("keyboard", Symbol::Keyboard),
    ("screenshots", Symbol::Camera),
    ("haibara", Symbol::MagnifyingGlass),
    ("accessibility", Symbol::Accessibility),
    ("apps", Symbol::AppStore),
];

fn group_title(index: usize) -> String {
    LOADER.get(&format!("shortcuts-{}", GROUPS[index].0))
}

fn title(shortcut: &Shortcut) -> String {
    LOADER.get(&format!("shortcut-{}", shortcut.id))
}

fn warning() -> Image {
    symbol(Symbol::ExclamationMarkTriangleFill).style(|style| ImageStyle {
        foreground: StateValue::new(ShapeStyle::System(SystemColor::Yellow)),
        ..style
    })
}

#[derive(PartialEq)]
pub struct Shortcuts;

impl Component for Shortcuts {
    fn render(&self) -> impl IntoElement {
        let mut open = use_state(|| false);
        rect()
            .child(Button::new(tr!("edit-keyboard-shortcuts")).on_press(move |_| open.set(true)))
            .sheet(open, move || Sheet { open }.into_element())
    }
}

#[derive(PartialEq)]
struct Sheet {
    open: State<bool>,
}

impl Component for Sheet {
    fn render(&self) -> impl IntoElement {
        let keyboard = use_watched(|| vec![domain_path(DOMAIN)], Keyboard::load);
        let keyboard = keyboard.read().clone();
        let checks = SHORTCUTS.each_ref().map(|shortcut| {
            let id = shortcut.id;
            use_synced(shortcut.on(&keyboard), move |on| {
                let stored = Shortcut::named(id).map_or(Ok(()), |shortcut| shortcut.store_on(on));
                saved(id, stored)
            })
        });
        let chosen = use_state(|| vec![0]);
        let group = chosen.read().first().copied().unwrap_or_default();
        let conflicts = keyboard.conflicting_shortcuts();
        let conflicting = ShortcutGroup::ALL.map(|group| {
            SHORTCUTS
                .iter()
                .any(|shortcut| shortcut.group == group && conflicts.contains(&shortcut.id))
        });
        let rows = SHORTCUTS
            .iter()
            .zip(checks)
            .filter(|(shortcut, _)| shortcut.group == ShortcutGroup::ALL[group])
            .fold(Section::new(), |section, (shortcut, check)| {
                section.row(
                    Row::new(title(shortcut))
                        .check(Some(check))
                        .control(Recorder {
                            id: shortcut.id,
                            keys: shortcut.keys(&keyboard).to_owned(),
                            conflict: conflicts.contains(&shortcut.id),
                        }),
                )
            });
        let rows = rows.footer(match conflicting[group] {
            true => tr!("shortcuts-conflict"),
            false => tr!("shortcuts-footer"),
        });
        let groups = List::new(
            tr!("keyboard-shortcuts"),
            (0..GROUPS.len()).map(group_title).collect(),
        )
        .row(move |index| {
            HStack::new()
                .width(Size::fill())
                .cross_align(Alignment::Center)
                .child(Label::new(group_title(index), GROUPS[index].1))
                .child(Spacer::new())
                .maybe_child(conflicting[index].then(warning))
        })
        .style(|_| TableStyle::bordered_list())
        .selection(chosen)
        .width(Size::px(SETTINGS_SHORTCUT_GROUPS_WIDTH))
        .height(Size::px(SETTINGS_SHORTCUTS_HEIGHT));
        let mut open = self.open;
        VStack::new()
            .width(Size::px(SETTINGS_SHORTCUTS_WIDTH))
            .spacing(SPACE_3)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .content(Content::flex())
                    .spacing(SPACE_3)
                    .cross_align(Alignment::Start)
                    .child(groups)
                    .child(
                        ScrollView::new()
                            .width(Size::flex(1.0))
                            .height(Size::px(SETTINGS_SHORTCUTS_HEIGHT))
                            .child(embedded(Form::new().section(rows))),
                    ),
            )
            .child(
                HStack::new()
                    .child(Button::new(tr!("restore-defaults")).on_press(move |_| {
                        let restored = ShortcutGroup::ALL[group].restore_defaults();
                        let _ = saved(GROUPS[group].0, restored);
                    }))
                    .child(Spacer::new())
                    .child(
                        Button::new(tr!("done"))
                            .keyboard_shortcut(bk::app::Shortcut::CANCEL_ACTION)
                            .on_press(move |_| open.set(false)),
                    ),
            )
    }
}

#[derive(PartialEq)]
struct Recorder {
    id: &'static str,
    keys: String,
    conflict: bool,
}

impl Component for Recorder {
    fn render(&self) -> impl IntoElement {
        let interaction = use_interaction();
        let recording = use_state(|| false);
        let controls = WindowControls::get();
        let id = self.id;
        let record = {
            let controls = controls.clone();
            move |on: bool| {
                let mut recording = recording;
                recording.set_if_modified(on);
                controls.inhibit_system_shortcuts(on);
            }
        };
        use_drop(move || controls.inhibit_system_shortcuts(false));
        use_side_effect({
            let record = record.clone();
            move || {
                if !interaction.focused() && *recording.peek() {
                    record(false);
                }
            }
        });
        let label = match (*recording.read(), self.keys.is_empty()) {
            (true, _) => tr!("type-shortcut").to_owned(),
            (false, true) => tr!("none").to_owned(),
            (false, false) => format_shortcut(&self.keys),
        };
        let background = match *recording.read() {
            true => ShapeStyle::Role(Role::SystemFill),
            false => ShapeStyle::Clear,
        };
        let on_press = record.clone();
        let field = interaction
            .attach(rect(), true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(label.clone())
            .padding(Gaps::new_symmetric(SPACE_1, SPACE_2))
            .corner_radius(SETTINGS_SHORTCUT_RADIUS)
            .background_style(background)
            .on_pointer_press(move |_| {
                let on = !*recording.peek();
                on_press(on);
            })
            .on_key_down(move |event: Event<KeyboardEventData>| {
                let alone = event.modifiers.is_empty();
                if !*recording.peek() {
                    let activates = event.key == Key::Named(NamedKey::Enter)
                        || event.key == Key::Character(" ".into());
                    if alone && activates {
                        event.prevent_default();
                        record(true);
                    }
                    return;
                }
                event.prevent_default();
                event.stop_propagation();
                if alone && event.key == Key::Named(NamedKey::Escape) {
                    return record(false);
                }
                let held = Held {
                    control: event.modifiers.contains(Modifiers::CONTROL),
                    option: event.modifiers.contains(Modifiers::ALT),
                    shift: event.modifiers.contains(Modifiers::SHIFT),
                    command: event.modifiers.contains(Modifiers::META),
                };
                let pressed = pressed_keys(held, &event.key.to_string(), &event.code.to_string());
                if let (Some(keys), Some(shortcut)) = (pressed, Shortcut::named(id)) {
                    let _ = saved(id, shortcut.store_keys(&keys));
                    record(false);
                }
            })
            .child(Text::new(label).foreground_style(ShapeStyle::Role(Role::SecondaryLabel)));
        HStack::new()
            .spacing(SPACE_1)
            .cross_align(Alignment::Center)
            .maybe_child(self.conflict.then(warning))
            .child(interaction.focus_ring(field, SETTINGS_SHORTCUT_RADIUS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shortcut_and_every_group_has_a_title_in_english() {
        let titles = SHORTCUTS
            .iter()
            .map(|shortcut| format!("shortcut-{}", shortcut.id))
            .chain(GROUPS.iter().map(|(group, _)| format!("shortcuts-{group}")));
        for id in titles {
            assert!(LOADER.has(&id), "{id}");
        }
        assert_eq!(GROUPS.len(), ShortcutGroup::ALL.len());
    }
}
