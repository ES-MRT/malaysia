use std::any::TypeId;

use malaysia_config::{INPUT_SOURCES, Keyboard, ModifierKey, input_source_parts};
use smithay::backend::input::InputBackend;
use smithay::backend::libinput::LibinputInputBackend;
use smithay::input::keyboard::{Keycode, Keysym, KeysymHandle, XkbConfig};

use crate::state::State;

const KEYS: [(ModifierKey, [u32; 2]); 5] = [
    (ModifierKey::CapsLock, [66, 66]),
    (ModifierKey::Control, [37, 105]),
    (ModifierKey::Option, [64, 108]),
    (ModifierKey::Command, [133, 134]),
    (ModifierKey::Escape, [9, 9]),
];

fn acts_as(pressed: u32, modifiers: [ModifierKey; 4]) -> Option<u32> {
    let modifier = KEYS.iter().zip(modifiers).find_map(|((_, codes), wanted)| {
        let side = codes.iter().position(|code| *code == pressed)?;
        Some((side, wanted))
    });
    let Some((side, wanted)) = modifier else {
        return Some(pressed);
    };
    KEYS.iter()
        .find(|(key, _)| *key == wanted)
        .map(|(_, codes)| codes[side])
}

pub fn shortcut_keysym(handle: &KeysymHandle) -> Keysym {
    let keysym = handle.modified_sym();
    match keysym.key_char() {
        Some(character) if !character.is_ascii() => {
            handle.raw_latin_sym_or_raw_current_sym().unwrap_or(keysym)
        }
        _ => keysym,
    }
}

impl State {
    pub fn remapped<I: InputBackend + 'static>(&self, pressed: Keycode) -> Option<Keycode> {
        match TypeId::of::<I>() == TypeId::of::<LibinputInputBackend>() {
            true => acts_as(pressed.raw(), self.keyboard.modifiers()).map(Keycode::new),
            false => Some(pressed),
        }
    }

    pub fn reload_keyboard(&mut self) {
        let before = std::mem::replace(&mut self.keyboard, Keyboard::load());
        self.seat.get_keyboard().unwrap().change_repeat_info(
            self.keyboard.repeat_rate.into(),
            self.keyboard.repeat_delay.into(),
        );
        if before.modifiers() != self.keyboard.modifiers() {
            self.release_keys();
        }
        if (&before.input_sources, before.switch_input_source)
            != (
                &self.keyboard.input_sources,
                self.keyboard.switch_input_source,
            )
        {
            self.apply_input_sources();
        }
    }

    pub fn apply_input_sources(&mut self) {
        let (layouts, variants): (Vec<&str>, Vec<&str>) = self
            .keyboard
            .input_sources
            .iter()
            .filter(|source| !source.contains('\0'))
            .take(INPUT_SOURCES)
            .map(|source| input_source_parts(source))
            .unzip();
        let (layout, variant) = (layouts.join(","), variants.join(","));
        let config = match layouts.is_empty() {
            true => XkbConfig::default(),
            false => XkbConfig {
                layout: &layout,
                variant: &variant,
                options: Some(self.keyboard.switch_input_source.xkb_option().to_owned()),
                ..XkbConfig::default()
            },
        };
        let keyboard = self.seat.get_keyboard().unwrap();
        if let Err(error) = keyboard.set_xkb_config(self, config) {
            tracing::warn!(?error, layout, variant, "the input sources were refused");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_modifier_key_acts_as_the_chosen_one_on_its_own_side_and_other_keys_stay() {
        use ModifierKey::{CapsLock, Command, Control};
        let usual = [CapsLock, Control, ModifierKey::Option, Command];
        for code in [66, 37, 105, 64, 108, 133, 134, 9, 38] {
            assert_eq!(acts_as(code, usual), Some(code));
        }
        let chosen = [Control, Command, ModifierKey::None, Control];
        assert_eq!(acts_as(66, chosen), Some(37));
        assert_eq!(acts_as(105, chosen), Some(134));
        assert_eq!(acts_as(134, chosen), Some(105));
        assert_eq!(acts_as(64, chosen), None);
        assert_eq!(acts_as(9, chosen), Some(9));
    }
}
