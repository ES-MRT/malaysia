use bk::choices::RadioGroup;
use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use config::KeyboardType;
use design::{SETTINGS_SHORTCUT_RADIUS, SETTINGS_SHORTCUTS_WIDTH};
use services::keyboards::in_use;

use crate::controls::{keep, secondary, sheet_button};
use crate::key_drawing::printed_keys;
use crate::keyboard::{DOMAIN, use_keyboard};
use crate::localize::tr;

const KEY: f32 = 40.0;
const SHIFT: f32 = 64.0;
const KEYS_BESIDE_SHIFT: usize = 4;

fn kind_of(pressed: &Key, sources: &[String]) -> Option<usize> {
    let Key::Character(typed) = pressed else {
        return None;
    };
    let typed = typed.to_lowercase();
    let kind = sources.iter().find_map(|source| {
        let bottom_row = printed_keys(source, KeyboardType::Iso).pop()?;
        let place = bottom_row.iter().position(|key| *key == typed)?;
        [KeyboardType::Iso, KeyboardType::Ansi].get(place).copied()
    })?;
    KeyboardType::ALL.iter().position(|each| *each == kind)
}

#[derive(PartialEq)]
pub struct KeyboardSetup;

impl Component for KeyboardSetup {
    fn render(&self) -> impl IntoElement {
        sheet_button(tr!("change-keyboard-type"), |open| {
            Assistant { open }.into_element()
        })
    }
}

#[derive(PartialEq)]
struct Assistant {
    open: State<bool>,
}

impl Component for Assistant {
    fn render(&self) -> impl IntoElement {
        let settings = use_keyboard();
        let current = settings.keyboard_type;
        let sources = in_use(&settings);
        let identified = use_state(|| false);
        let kind = use_state(|| {
            KeyboardType::ALL
                .iter()
                .position(|each| *each == current)
                .unwrap_or_default()
        });
        let mut open = self.open;
        let (title, body, buttons) = match *identified.read() {
            false => (
                tr!("keyboard-setup-identify"),
                identify().into_element(),
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| open.set(false),
                    tr!("keyboard-setup-skip"),
                    move |_| {
                        let mut identified = identified;
                        identified.set(true);
                    },
                ),
            ),
            true => (
                tr!("keyboard-setup-select"),
                select(kind).into_element(),
                SheetButtons::new(
                    tr!("keyboard-setup-back"),
                    move |_| {
                        let mut identified = identified;
                        identified.set(false);
                    },
                    tr!("done"),
                    move |_| {
                        let chosen = KeyboardType::KEYS[*kind.read()];
                        if keep(DOMAIN, "keyboard-type", chosen).is_ok() {
                            open.set(false);
                        }
                    },
                ),
            ),
        };
        rect()
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                let (mut identified, mut kind) = (identified, kind);
                let pressed = kind_of(&event.key, &sources);
                if let Some(pressed) = pressed.filter(|_| !*identified.peek()) {
                    kind.set(pressed);
                    identified.set(true);
                }
            })
            .child(
                VStack::new()
                    .width(Size::px(SETTINGS_SHORTCUTS_WIDTH))
                    .spacing(SPACE_3)
                    .child(Text::new(tr!("keyboard-setup-title")).font(HEADLINE))
                    .child(Text::new(title).font(TITLE_3))
                    .child(body)
                    .child(buttons),
            )
    }
}

fn key(label: &'static str, width: f32, chosen: bool) -> Rect {
    let fill = match chosen {
        true => Role::SelectedContent,
        false => Role::ControlBackground,
    };
    rect()
        .width(Size::px(width))
        .height(Size::px(KEY))
        .center()
        .corner_radius(SETTINGS_SHORTCUT_RADIUS)
        .background_style(ShapeStyle::Role(fill))
        .child(Text::new(label))
}

fn identify() -> VStack {
    let keys = (0..KEYS_BESIDE_SHIFT).map(|index| key("", KEY, index == 0));
    VStack::new()
        .width(Size::fill())
        .spacing(SPACE_3)
        .child(Text::new(tr!("keyboard-setup-press")).width(Size::fill()))
        .child(secondary(tr!("keyboard-setup-press-once")).width(Size::fill()))
        .child(
            HStack::new()
                .spacing(SPACE_2)
                .child(key("\u{21e7}", SHIFT, false))
                .children(keys),
        )
        .child(secondary(tr!("keyboard-setup-this-key")))
}

fn select(kind: State<usize>) -> VStack {
    let details = [
        tr!("keyboard-type-ansi-detail"),
        tr!("keyboard-type-iso-detail"),
        tr!("keyboard-type-jis-detail"),
    ];
    let detail = details.get(*kind.read()).copied().unwrap_or_default();
    VStack::new()
        .width(Size::fill())
        .spacing(SPACE_3)
        .child(Text::new(tr!("keyboard-setup-identified")).width(Size::fill()))
        .child(
            RadioGroup::new(tr!("keyboard-setup-select"), kind)
                .option(tr!("keyboard-type-ansi"))
                .option(tr!("keyboard-type-iso"))
                .option(tr!("keyboard-type-jis")),
        )
        .child(secondary(detail))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_beside_left_shift_is_iso_and_z_is_ansi_whatever_the_layout_types() {
        let position = |kind| KeyboardType::ALL.iter().position(|each| *each == kind);
        let us = ["us".to_owned()];
        let german = ["de".to_owned()];
        let typed = |text: &str| Key::Character(text.into());
        assert_eq!(kind_of(&typed("<"), &us), position(KeyboardType::Iso));
        assert_eq!(kind_of(&typed("Z"), &us), position(KeyboardType::Ansi));
        assert_eq!(kind_of(&typed("y"), &german), position(KeyboardType::Ansi));
        assert_eq!(kind_of(&typed("a"), &us), None);
    }
}
