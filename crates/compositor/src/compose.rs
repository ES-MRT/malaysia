use std::env;
use std::ffi::OsString;
use std::ops::RangeInclusive;

use smithay::input::keyboard::xkb::compose::{
    COMPILE_NO_FLAGS, FeedResult, STATE_NO_FLAGS, State as Sequence, Status, Table,
};
use smithay::input::keyboard::{Keysym, ModifiersState, keysyms, xkb};
use smithay::wayland::input_method::InputMethodSeat;
use smithay::wayland::text_input::TextInputSeat;

use crate::state::State;

const DEAD_KEYS: RangeInclusive<u32> = keysyms::KEY_dead_grave..=keysyms::KEY_dead_greek;
const COMPOSE_KEY: &str = "·";

pub struct Composer {
    sequence: Sequence,
    waiting: Vec<Keysym>,
}

impl Composer {
    pub fn of_the_locale() -> Option<Composer> {
        let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
            .into_iter()
            .filter_map(env::var_os)
            .find(|locale| !locale.is_empty());
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let table = locale
            .into_iter()
            .chain([OsString::from("C")])
            .find_map(|locale| Table::new_from_locale(&context, &locale, COMPILE_NO_FLAGS).ok());
        if table.is_none() {
            tracing::warn!("no table of dead keys was found");
        }
        table.map(|table| Composer::new(&table))
    }

    fn new(table: &Table) -> Composer {
        Composer {
            sequence: Sequence::new(table, STATE_NO_FLAGS),
            waiting: Vec::new(),
        }
    }

    fn press(&mut self, keysym: Keysym) -> Option<String> {
        if let FeedResult::Ignored = self.sequence.feed(keysym) {
            return None;
        }
        match self.sequence.status() {
            Status::Nothing => None,
            Status::Composing => {
                self.waiting.push(keysym);
                Some(String::new())
            }
            Status::Composed => {
                self.waiting.clear();
                Some(self.sequence.utf8().unwrap_or_default())
            }
            Status::Cancelled => {
                let given_up = matches!(keysym.raw(), keysyms::KEY_Escape | keysyms::KEY_BackSpace)
                    || !self.waiting.iter().all(is_dead);
                let mut written = self.shown();
                self.waiting.clear();
                if given_up {
                    return Some(String::new());
                }
                match self.press(keysym) {
                    Some(composed) => written.push_str(&composed),
                    None => written.extend(keysym.key_char().filter(|c| !c.is_control())),
                }
                Some(written)
            }
        }
    }

    fn shown(&self) -> String {
        self.waiting
            .iter()
            .filter_map(|keysym| match keysym.raw() {
                keysyms::KEY_Multi_key => Some(COMPOSE_KEY.to_owned()),
                _ if is_dead(keysym) => self.accent_alone(*keysym),
                _ => keysym.key_char().map(String::from),
            })
            .collect()
    }

    fn accent_alone(&self, dead_key: Keysym) -> Option<String> {
        let mut twice = Sequence::new(&self.sequence.compose_table(), STATE_NO_FLAGS);
        twice.feed(dead_key);
        twice.feed(dead_key);
        twice.utf8()
    }

    fn give_up(&mut self) -> bool {
        self.sequence.reset();
        let waited = !self.waiting.is_empty();
        self.waiting.clear();
        waited
    }
}

fn is_dead(keysym: &Keysym) -> bool {
    DEAD_KEYS.contains(&keysym.raw())
}

impl State {
    pub fn composes(&mut self, modifiers: &ModifiersState, keysym: Keysym) -> bool {
        if keysym.is_modifier_key() {
            return false;
        }
        let shortcut = modifiers.ctrl || modifiers.alt || modifiers.logo;
        if shortcut || self.seat.input_method().has_instance() || !self.has_active_field() {
            self.give_up_composing();
            return false;
        }
        let pressed = self
            .composer
            .as_mut()
            .map(|composer| composer.press(keysym));
        let Some(written) = pressed.flatten() else {
            return false;
        };
        self.follow_composed(&written);
        self.write_composed(written);
        true
    }

    pub fn interrupt_typing(&mut self) {
        self.typing.interrupt();
        self.give_up_composing();
        self.discard_dictation();
    }

    fn give_up_composing(&mut self) {
        if self.composer.as_mut().is_some_and(Composer::give_up) {
            self.write_composed(String::new());
        }
    }

    fn has_active_field(&self) -> bool {
        let mut active = false;
        self.seat
            .text_input()
            .with_active_text_input(|_, _| active = true);
        active
    }

    pub fn write_composed(&self, written: String) {
        let waiting = self.composer.as_ref().map(Composer::shown);
        let waiting = waiting.filter(|waiting| !waiting.is_empty());
        let end = waiting.as_ref().map_or(0, String::len) as i32;
        let text_input = self.seat.text_input();
        text_input.with_active_text_input(|field, _| {
            if !written.is_empty() {
                field.commit_string(Some(written.clone()));
            }
            field.preedit_string(waiting.clone(), end, end);
        });
        text_input.done(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = r#"
<dead_acute> <e> : "é"
<dead_acute> <space> : "'"
<dead_acute> <dead_acute> : "´"
<dead_grave> <dead_grave> : "`"
<dead_grave> <e> : "è"
<Multi_key> <less> <3> : "♥"
"#;

    fn typed(keys: &[u32]) -> (Vec<Option<String>>, String) {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let table = Table::new_from_buffer(
            &context,
            TABLE,
            "en_US.UTF-8",
            xkb::compose::FORMAT_TEXT_V1,
            COMPILE_NO_FLAGS,
        );
        let mut composer = Composer::new(&table.unwrap());
        let written = keys
            .iter()
            .map(|key| composer.press(Keysym::new(*key)))
            .collect();
        (written, composer.shown())
    }

    fn check(keys: &[u32], written: &[Option<&str>], shown: &str) {
        let written = written.iter().map(|text| text.map(str::to_owned)).collect();
        assert_eq!(typed(keys), (written, shown.to_owned()));
    }

    use keysyms::{
        KEY_3, KEY_BackSpace, KEY_Escape, KEY_Multi_key, KEY_Return, KEY_Shift_L, KEY_dead_acute,
        KEY_dead_grave, KEY_e, KEY_less, KEY_space, KEY_x,
    };

    #[test]
    fn a_dead_key_waits_in_sight_and_its_letter_is_written_once_with_the_accent() {
        check(&[KEY_dead_acute], &[Some("")], "´");
        check(
            &[KEY_dead_acute, KEY_Shift_L, KEY_e, KEY_e],
            &[Some(""), None, Some("é"), None],
            "",
        );
        check(&[KEY_dead_acute, KEY_space], &[Some(""), Some("'")], "");
        check(
            &[KEY_Multi_key, KEY_less, KEY_3],
            &[Some(""), Some(""), Some("♥")],
            "",
        );
        check(&[KEY_Multi_key, KEY_less], &[Some(""), Some("")], "·<");
    }

    #[test]
    fn an_accent_that_does_not_combine_is_written_before_the_letter_as_gtk_3_does() {
        check(&[KEY_dead_acute, KEY_x], &[Some(""), Some("´x")], "");
        check(&[KEY_dead_acute, KEY_Return], &[Some(""), Some("´")], "");
        check(
            &[KEY_dead_acute, KEY_dead_grave, KEY_e],
            &[Some(""), Some("´"), Some("è")],
            "",
        );
        check(
            &[KEY_dead_acute, KEY_dead_grave],
            &[Some(""), Some("´")],
            "`",
        );
    }

    #[test]
    fn escape_delete_and_a_wrong_compose_sequence_write_nothing() {
        for key in [KEY_Escape, KEY_BackSpace] {
            check(&[key], &[None], "");
            check(&[KEY_dead_acute, key], &[Some(""), Some("")], "");
        }
        check(
            &[KEY_Multi_key, KEY_x, KEY_e],
            &[Some(""), Some(""), None],
            "",
        );
    }
}
