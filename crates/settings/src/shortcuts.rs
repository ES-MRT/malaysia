use bk::interaction::use_interaction;
use bk::menu::format_shortcut;
use bk::platform::WindowControls;
use bk::prelude::*;
use bk::views::feedback::{Alert, SheetButtons};
use config::{Held, Keyboard, SHORTCUTS, Shortcut, ShortcutGroup, pressed_keys};
use ctdesign::SETTINGS;
use design::{
    SETTINGS_SHORTCUT_GROUPS_WIDTH, SETTINGS_SHORTCUT_RADIUS, SETTINGS_SHORTCUTS_HEIGHT,
    SETTINGS_SHORTCUTS_WIDTH,
};
use services::apps::app_id;

use crate::apps::{installed_except, named};
use crate::controls::{StoredSwitch, embedded, saved, sheet_button, symbol, use_synced};
use crate::keyboard::{DOMAIN, use_keyboard};
use crate::localize::{LOADER, tr};
use crate::modifier_keys::ModifierKeys;
use torin::prelude::{Content, Gaps};

const PAGES: [(&str, Symbol); 14] = [
    ("dock", Symbol::MenubarDockRectangle),
    ("display", Symbol::SunMaxFill),
    ("mission-control", Symbol::SquaresBelowRectangle),
    ("windows", Symbol::MacWindowOnRectangle),
    ("keyboard", Symbol::Keyboard),
    ("input-sources", Symbol::Globe),
    ("screenshots", Symbol::Camera),
    ("presenter-overlay", Symbol::PersonCropCircle),
    ("services", Symbol::Gear),
    ("haibara", Symbol::MagnifyingGlass),
    ("accessibility", Symbol::Accessibility),
    ("apps", Symbol::AppStore),
    ("function-keys", Symbol::KeyboardFill),
    ("modifier-keys", Symbol::Keyboard),
];
const APPS: usize = 11;
const FUNCTION_KEYS: usize = 12;
const MODIFIER_KEYS: usize = 13;
const ALL_APPS: &str = "all";
const ZOOM: &str = "zoom";

#[derive(Clone, Copy, PartialEq)]
enum Checks {
    GroupAndMembers,
    GroupOnly,
    MembersOnly,
}

type Subgroup = (&'static str, &'static [&'static str], Checks);

const SUBGROUPS: [Subgroup; 17] = {
    use Checks::*;
    [
        (
            "spaces",
            &[
                "previous-space",
                "next-space",
                "desktop-1",
                "desktop-2",
                "desktop-3",
            ],
            GroupAndMembers,
        ),
        (
            "windows-general",
            &[
                "minimize",
                "zoom",
                "fill",
                "center",
                "restore-size",
                "full-screen",
            ],
            GroupAndMembers,
        ),
        (
            "windows-halves",
            &["tile-left", "tile-right", "tile-top", "tile-bottom"],
            GroupAndMembers,
        ),
        (
            "windows-quarters",
            &[
                "tile-top-left",
                "tile-top-right",
                "tile-bottom-left",
                "tile-bottom-right",
            ],
            GroupAndMembers,
        ),
        (
            "windows-arrange",
            &[
                "tile-left-right",
                "tile-right-left",
                "tile-top-bottom",
                "tile-bottom-top",
                "tile-quarters",
            ],
            GroupAndMembers,
        ),
        (
            "windows-full-screen-tile",
            &["split-left", "split-right"],
            GroupAndMembers,
        ),
        (
            "services-files",
            &[
                "new-terminal-tab-at-folder",
                "new-terminal-at-folder",
                "open-in-text-editor",
                "encode-audio",
                "encode-video",
                "folder-actions",
                "send-to-bluetooth",
            ],
            GroupAndMembers,
        ),
        (
            "services-searching",
            &[
                "search-the-web",
                "look-up-in-dictionary",
                "search-with-haibara",
            ],
            GroupAndMembers,
        ),
        (
            "services-pictures",
            &["set-desktop-picture"],
            GroupAndMembers,
        ),
        (
            "services-internet",
            &["add-to-reading-list", "open-url"],
            GroupAndMembers,
        ),
        (
            "services-messaging",
            &["message-to-address", "message-from-selection"],
            GroupAndMembers,
        ),
        (
            "services-text",
            &[
                "open-text",
                "show-in-fushi",
                "show-info-in-fushi",
                "open-man-page",
                "search-man-pages",
            ],
            GroupAndMembers,
        ),
        (
            "contrast",
            &["increase-contrast", "decrease-contrast"],
            GroupOnly,
        ),
        (
            "live-captions",
            &[
                "live-captions",
                "type-to-speak",
                "keep-captions-on-screen",
                "captions-source",
                "pause-captions",
            ],
            GroupAndMembers,
        ),
        (
            "live-speech",
            &[
                "live-speech",
                "live-speech-visibility",
                "pause-speech",
                "cancel-speech",
                "speech-phrases",
            ],
            GroupAndMembers,
        ),
        (
            ZOOM,
            &[
                "toggle-zoom",
                "smooth-images",
                "zoom-out",
                "zoom-in",
                "zoom-focus-following",
            ],
            GroupOnly,
        ),
        (
            ALL_APPS,
            &[
                "help",
                "hide-app",
                "hide-others",
                "quit-app",
                "force-quit",
                "lock-screen",
                "log-out",
                "log-out-now",
            ],
            MembersOnly,
        ),
    ]
};

fn page_title(index: usize) -> String {
    LOADER.get(&format!("shortcuts-{}", PAGES[index].0))
}

fn subgroup_title(id: &str) -> String {
    LOADER.get(&format!("shortcuts-group-{id}"))
}

fn title(shortcut: &Shortcut) -> String {
    LOADER.get(&format!("shortcut-{}", shortcut.id))
}

fn subgroup_of(id: &str) -> Option<(usize, &'static Subgroup)> {
    SUBGROUPS
        .iter()
        .enumerate()
        .find(|(_, (_, members, _))| members.contains(&id))
}

fn indent() -> Rect {
    rect().width(Size::px(SETTINGS.form_row_icon))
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
        sheet_button(tr!("edit-keyboard-shortcuts"), |open| {
            Sheet { open }.into_element()
        })
    }
}

#[derive(PartialEq)]
struct Sheet {
    open: State<bool>,
}

impl Component for Sheet {
    fn render(&self) -> impl IntoElement {
        let keyboard = use_keyboard();
        let checks = SHORTCUTS.each_ref().map(|shortcut| {
            let id = shortcut.id;
            use_synced(shortcut.on(&keyboard), move |on| {
                let stored = Shortcut::named(id).map_or(Ok(()), |shortcut| shortcut.store_on(on));
                saved(id, stored)
            })
        });
        let group_checks = SUBGROUPS.map(|(id, members, _)| {
            let all_on = members
                .iter()
                .filter_map(|member| Shortcut::named(member))
                .all(|shortcut| shortcut.on(&keyboard));
            use_synced(all_on, move |on| {
                if id == ZOOM {
                    return saved(id, Keyboard::store_zoom_shortcuts(on));
                }
                for shortcut in members.iter().filter_map(|member| Shortcut::named(member)) {
                    let _ = saved(shortcut.id, shortcut.store_on(on));
                }
                Ok(())
            })
        });
        let collapsed = use_state(Vec::<&'static str>::new);
        let chosen = use_state(|| vec![0]);
        let adding = use_state(|| false);
        let mut restoring = use_state(|| false);
        if *adding.read() {
            return AddAppShortcut { open: adding }.into_element();
        }
        let page = chosen.read().first().copied().unwrap_or_default();
        let conflicts = keyboard.conflicting_shortcuts();
        let conflicting = ShortcutGroup::ALL.map(|group| {
            SHORTCUTS
                .iter()
                .any(|shortcut| shortcut.group == group && conflicts.contains(&shortcut.id))
        });
        let content = match page {
            FUNCTION_KEYS => embedded(Form::new().section(function_keys(&keyboard))).into_element(),
            MODIFIER_KEYS => ModifierKeys.into_element(),
            _ => {
                let group = ShortcutGroup::ALL[page];
                let hint = Text::new(tr!("shortcuts-footer"))
                    .foreground_style(ShapeStyle::Role(Role::SecondaryLabel));
                let rows = SHORTCUTS.iter().zip(checks).fold(
                    Section::new().header(hint),
                    |section, (shortcut, check)| {
                        if shortcut.group != group {
                            return section;
                        }
                        let subgroup = subgroup_of(shortcut.id);
                        let section = match subgroup {
                            Some((index, (id, members, checks))) if members[0] == shortcut.id => {
                                let check =
                                    (*checks != Checks::MembersOnly).then_some(group_checks[index]);
                                section.row(subgroup_row(id, check, collapsed))
                            }
                            _ => section,
                        };
                        let check = match subgroup {
                            Some((_, (id, ..))) if collapsed.read().contains(id) => {
                                return section;
                            }
                            Some((_, (_, _, Checks::GroupOnly))) => None,
                            _ => Some(check),
                        };
                        let row = Row::new(title(shortcut)).check(check).control(Recorder {
                            keys: shortcut.keys(&keyboard).to_owned(),
                            conflict: conflicts.contains(&shortcut.id),
                            chosen: Callback::new(move |keys: String| {
                                let _ = saved(shortcut.id, shortcut.store_keys(&keys));
                            }),
                        });
                        section.row(match subgroup {
                            Some(_) => row.icon(indent()),
                            None => row,
                        })
                    },
                );
                let rows = match conflicting[page] {
                    true => rows.footer(tr!("shortcuts-conflict")),
                    false => rows,
                };
                let form = Form::new().section(rows);
                let form = match page {
                    APPS => form.section(app_shortcuts(&keyboard, adding)),
                    _ => form,
                };
                embedded(form).into_element()
            }
        };
        let groups = List::new(
            tr!("keyboard-shortcuts"),
            (0..PAGES.len()).map(page_title).collect(),
        )
        .row(move |index| {
            HStack::new()
                .width(Size::fill())
                .cross_align(Alignment::Center)
                .child(Label::new(page_title(index), PAGES[index].1))
                .child(Spacer::new())
                .maybe_child(conflicting.get(index).is_some_and(|on| *on).then(warning))
        })
        .style(|_| TableStyle::bordered_list())
        .selection(chosen)
        .width(Size::px(SETTINGS_SHORTCUT_GROUPS_WIDTH))
        .height(Size::px(SETTINGS_SHORTCUTS_HEIGHT));
        let restores = !matches!(page, APPS | FUNCTION_KEYS | MODIFIER_KEYS);
        let mut open = self.open;
        rect()
            .child(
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
                                    .key(page)
                                    .width(Size::flex(1.0))
                                    .height(Size::px(SETTINGS_SHORTCUTS_HEIGHT))
                                    .child(content),
                            ),
                    )
                    .child(
                        HStack::new()
                            .maybe_child(restores.then(|| {
                                Button::new(tr!("restore-defaults"))
                                    .on_press(move |_| restoring.set(true))
                            }))
                            .child(Spacer::new())
                            .child(
                                Button::new(tr!("done"))
                                    .keyboard_shortcut(bk::app::Shortcut::CANCEL_ACTION)
                                    .on_press(move |_| open.set(false)),
                            ),
                    ),
            )
            .alert(restoring, || {
                Alert::new(
                    tr!("restore-shortcuts-question"),
                    tr!("restore-shortcuts-message"),
                )
                .confirm(tr!("restore"), |_| {
                    let _ = saved("shortcuts", Keyboard::restore_shortcuts());
                })
            })
            .into_element()
    }
}

fn subgroup_row(
    id: &'static str,
    check: Option<State<bool>>,
    mut collapsed: State<Vec<&'static str>>,
) -> Row {
    let chevron = match collapsed.read().contains(&id) {
        true => Symbol::ChevronRight,
        false => Symbol::ChevronDown,
    };
    let disclosure = IconButton::new(chevron, subgroup_title(id)).on_press(move |_| {
        let mut shut = collapsed.write();
        match shut.iter().position(|each| *each == id) {
            Some(index) => _ = shut.remove(index),
            None => shut.push(id),
        }
    });
    Row::new(subgroup_title(id)).check(check).icon(disclosure)
}

fn function_keys(keyboard: &Keyboard) -> Section {
    Section::new().row(
        Row::new(tr!("standard-function-keys"))
            .detail(tr!("standard-function-keys-footer"))
            .control(StoredSwitch {
                domain: DOMAIN,
                key: "standard-function-keys",
                label: tr!("standard-function-keys"),
                on: keyboard.standard_function_keys,
            }),
    )
}

fn store_app_shortcut(app: &str, menu: &str, keys: Option<&str>) {
    let _ = saved(
        "app-shortcuts",
        Keyboard::store_app_shortcut(app, menu, keys),
    );
}

fn app_shortcuts(keyboard: &Keyboard, mut adding: State<bool>) -> Section {
    let section = keyboard
        .app_shortcuts
        .iter()
        .fold(Section::new(), |section, (app, menus)| {
            let name = match app.as_str() {
                ALL_APPS => subgroup_title(ALL_APPS),
                id => named(id).name,
            };
            menus
                .iter()
                .fold(section.row(Row::new(name)), |section, (menu, keys)| {
                    let (changed_app, changed_menu) = (app.clone(), menu.clone());
                    let (removed_app, removed_menu) = (app.clone(), menu.clone());
                    let remove = IconButton::new(Symbol::Minus, tr!("remove"))
                        .on_press(move |_| store_app_shortcut(&removed_app, &removed_menu, None));
                    section.row(
                        Row::new(menu.clone())
                            .icon(indent())
                            .control(Recorder {
                                keys: keys.clone(),
                                conflict: false,
                                chosen: Callback::new(move |keys: String| {
                                    store_app_shortcut(&changed_app, &changed_menu, Some(&keys))
                                }),
                            })
                            .hover_control(remove),
                    )
                })
        });
    section.row(Row::new("").control(
        IconButton::new(Symbol::Plus, tr!("add-app-shortcut")).on_press(move |_| adding.set(true)),
    ))
}

#[derive(PartialEq)]
struct AddAppShortcut {
    open: State<bool>,
}

impl Component for AddAppShortcut {
    fn render(&self) -> impl IntoElement {
        let apps = use_hook(|| installed_except(&[]));
        let app = use_state(|| 0usize);
        let menu = use_state(String::new);
        let keys = use_state(String::new);
        let mut open = self.open;
        let choice = apps.iter().fold(
            PopUpButton::new(tr!("app-shortcut-app"), app)
                .item(subgroup_title(ALL_APPS))
                .separator(),
            |popup, entry| popup.item(entry.name.clone()),
        );
        let chosen_app = match *app.read() {
            0 => ALL_APPS.to_owned(),
            index => apps
                .get(index - 1)
                .map_or_else(String::new, |entry| app_id(&entry.id).to_owned()),
        };
        let filled = !menu.read().trim().is_empty() && !keys.read().is_empty();
        let form = Form::new()
            .section(Section::new().row(Row::new(tr!("app-shortcut-app")).control(choice)))
            .section(
                Section::new()
                    .row(
                        Row::new(tr!("app-shortcut-menu"))
                            .control(TextField::new(menu, tr!("app-shortcut-menu"))),
                    )
                    .footer(tr!("app-shortcut-menu-footer")),
            )
            .section(
                Section::new().row(Row::new(tr!("app-shortcut-keys")).control(Recorder {
                    keys: keys.read().clone(),
                    conflict: false,
                    chosen: Callback::new(move |chosen: String| {
                        let mut keys = keys;
                        keys.set(chosen);
                    }),
                })),
            );
        VStack::new()
            .width(Size::px(SETTINGS_SHORTCUTS_WIDTH))
            .spacing(SPACE_3)
            .child(embedded(form))
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| open.set(false),
                    tr!("done"),
                    move |_| {
                        store_app_shortcut(&chosen_app, menu.read().trim(), Some(&keys.read()));
                        open.set(false);
                    },
                )
                .confirm_disabled(!filled),
            )
    }
}

#[derive(PartialEq)]
struct Recorder {
    keys: String,
    conflict: bool,
    chosen: Callback<String, ()>,
}

impl Component for Recorder {
    fn render(&self) -> impl IntoElement {
        let interaction = use_interaction();
        let recording = use_state(|| false);
        let controls = WindowControls::get();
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
        let chosen = self.chosen.clone();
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
                if let Some(keys) =
                    pressed_keys(held, &event.key.to_string(), &event.code.to_string())
                {
                    chosen.call(keys);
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
    fn every_page_group_and_shortcut_has_a_title_and_each_group_lists_its_shortcuts_in_order() {
        let titles = SHORTCUTS
            .iter()
            .map(|shortcut| format!("shortcut-{}", shortcut.id))
            .chain(PAGES.iter().map(|(page, _)| format!("shortcuts-{page}")))
            .chain(
                SUBGROUPS
                    .iter()
                    .map(|(id, ..)| format!("shortcuts-group-{id}")),
            );
        for id in titles {
            assert!(LOADER.has(&id), "{id}");
        }
        assert_eq!(PAGES.len(), ShortcutGroup::ALL.len() + 2);
        for (id, members, _) in SUBGROUPS {
            let first = SHORTCUTS
                .iter()
                .position(|shortcut| shortcut.id == members[0])
                .unwrap();
            for (offset, member) in members.iter().enumerate() {
                assert_eq!(SHORTCUTS[first + offset].id, *member, "{id}");
            }
        }
    }
}
