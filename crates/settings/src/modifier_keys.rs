use bk::prelude::*;
use config::{KeyLabels, Keyboard, MODIFIER_KEYS, ModifierKey, connected_keyboards, input_devices};

use crate::controls::{StoredChoice, choice_popup, embedded, saved, secondary};
use crate::keyboard::{DOMAIN, use_keyboard};
use crate::localize::tr;

#[derive(PartialEq)]
pub struct ModifierKeys;

impl Component for ModifierKeys {
    fn render(&self) -> impl IntoElement {
        let settings = use_keyboard();
        let keyboards = use_hook(|| connected_keyboards(&input_devices()));
        let picked = use_state(|| 0usize);
        let device = keyboards.get(*picked.read()).map(|(id, _)| id.clone());
        let (actions, titles) = match bk::theme::resolved().mac_key_labels {
            true => (
                [
                    tr!("action-caps-lock"),
                    tr!("action-control"),
                    tr!("action-option"),
                    tr!("action-command"),
                    tr!("action-globe"),
                    tr!("action-escape"),
                    tr!("action-none"),
                ],
                [
                    tr!("caps-lock-key"),
                    tr!("control-key"),
                    tr!("option-key"),
                    tr!("command-key"),
                    tr!("globe-key"),
                ],
            ),
            false => (
                [
                    tr!("action-caps-lock-generic"),
                    tr!("action-control-generic"),
                    tr!("action-alt"),
                    tr!("action-super"),
                    tr!("action-fn"),
                    tr!("action-escape-generic"),
                    tr!("action-none"),
                ],
                [
                    tr!("caps-lock-key-generic"),
                    tr!("control-key-generic"),
                    tr!("alt-key"),
                    tr!("super-key"),
                    tr!("fn-key"),
                ],
            ),
        };
        let current = settings.modifiers_of(device.as_deref());
        let rows = MODIFIER_KEYS.into_iter().zip(titles).zip(current).fold(
            Section::new().header(secondary(tr!("modifier-keys-footer"))),
            |section, ((key, title), action)| {
                let device = device.clone();
                section.row(
                    Row::new(title).control(choice_popup(
                        title,
                        ModifierKey::ALL
                            .into_iter()
                            .zip(actions)
                            .collect::<Vec<_>>(),
                        action,
                        move |action| {
                            saved(
                                key,
                                Keyboard::store_modifier_key(device.as_deref(), key, action),
                            )
                        },
                    )),
                )
            },
        );
        let chooser = keyboards.iter().fold(
            PopUpButton::new(tr!("select-keyboard"), picked),
            |popup, (_, name)| popup.item(name.clone()),
        );
        let form = match keyboards.is_empty() {
            true => Form::new(),
            false => Form::new()
                .section(Section::new().row(Row::new(tr!("select-keyboard")).control(chooser))),
        };
        let labels = [
            tr!("key-labels-automatic"),
            tr!("key-labels-mac"),
            tr!("key-labels-generic"),
        ];
        let restored = device.clone();
        let rest = Section::new()
            .row(
                Row::new(tr!("key-labels")).control(StoredChoice {
                    domain: DOMAIN,
                    key: "key-labels",
                    label: tr!("key-labels"),
                    choices: KeyLabels::KEYS.iter().copied().zip(labels).collect(),
                    chosen: KeyLabels::ALL
                        .iter()
                        .position(|each| *each == settings.key_labels)
                        .unwrap_or_default(),
                }),
            )
            .row(Row::button(tr!("restore-defaults"), move |_| {
                let _ = saved(
                    "modifier-keys",
                    Keyboard::restore_modifier_keys(restored.as_deref()),
                );
            }));
        embedded(form.section(rows).section(rest))
    }
}
