use std::any::Any;
use std::collections::BTreeMap;

use smithay::input::keyboard::{Keysym, ModifiersState};
use smithay::reexports::wayland_protocols::wp::text_input::zv3::server::{
    zwp_text_input_manager_v3 as manager,
    zwp_text_input_v3::{ContentHint, ContentPurpose, Request, ZwpTextInputV3},
};
use smithay::reexports::wayland_protocols_misc::zwp_input_method_v2::server::zwp_input_method_v2::ZwpInputMethodV2;
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use smithay::utils::{Logical, Rectangle};
use smithay::wayland::input_method::InputMethodSeat;
use smithay::wayland::text_input::TextInputSeat;
use smithay::wayland::{Dispatch2, GlobalDispatch2};

use crate::state::State;

const LONGEST_MESSAGE: usize = 4000;
const BACKSPACE: char = '\u{8}';

#[derive(Default)]
pub struct Typing {
    typed: String,
    pub field: Option<ZwpTextInputV3>,
    pub before_cursor: String,
    pub after_cursor: String,
    pub caret: Option<Rectangle<i32, Logical>>,
    pub secret: bool,
    prose: bool,
    after_return: bool,
}

impl Typing {
    pub fn interrupt(&mut self) {
        self.typed.clear();
    }

    fn hear(&mut self, field: &ZwpTextInputV3, request: &Request) {
        if let Request::Enable = request {
            self.field = Some(field.clone());
            self.before_cursor.clear();
            self.after_cursor.clear();
            self.caret = None;
            self.secret = false;
            self.prose = true;
            self.after_return = false;
        }
        if self.field.as_ref() != Some(field) {
            return;
        }
        match request {
            Request::Disable | Request::Destroy => self.field = None,
            Request::SetSurroundingText {
                text,
                cursor,
                anchor,
            } => {
                let around = usize::try_from(*cursor)
                    .ok()
                    .filter(|_| cursor == anchor)
                    .and_then(|cursor| text.split_at_checked(cursor));
                let (before, after) = around.unwrap_or_default();
                self.place_cursor(before, after);
            }
            Request::SetContentType { hint, purpose } => {
                let hint = ContentHint::from_bits_truncate(u32::from(*hint));
                let purpose = purpose.into_result().unwrap_or(ContentPurpose::Normal);
                self.secret = is_secret(hint, purpose);
                self.prose = is_prose(hint, purpose);
            }
            Request::SetCursorRectangle {
                x,
                y,
                width,
                height,
            } => {
                self.caret = Some(Rectangle::new(
                    (*x, *y).into(),
                    ((*width).max(0), (*height).max(0)).into(),
                ));
            }
            _ => {}
        }
    }

    fn place_cursor(&mut self, before: &str, after: &str) {
        self.after_return &= self.before_cursor == before;
        self.before_cursor.clear();
        self.before_cursor.push_str(before);
        self.after_cursor.clear();
        self.after_cursor
            .push_str(after.split('\n').next().unwrap_or_default());
    }

    pub fn line_before_cursor(&self) -> &str {
        match self.after_return {
            true => "",
            false => &self.before_cursor,
        }
    }

    fn keep_last(&mut self, longest: usize) {
        let extra = self.typed.len().saturating_sub(longest);
        self.typed.drain(..self.typed.ceil_char_boundary(extra));
    }
}

fn is_secret(hint: ContentHint, purpose: ContentPurpose) -> bool {
    hint.intersects(ContentHint::HiddenText | ContentHint::SensitiveData)
        || matches!(purpose, ContentPurpose::Password | ContentPurpose::Pin)
}

fn is_prose(hint: ContentHint, purpose: ContentPurpose) -> bool {
    !is_secret(hint, purpose)
        && matches!(
            purpose,
            ContentPurpose::Normal | ContentPurpose::Alpha | ContentPurpose::Name
        )
}

fn ends_a_word(character: char) -> bool {
    character.is_whitespace() || character.is_ascii_punctuation()
}

fn ends_with_word(written: &str, word: &str) -> bool {
    !word.is_empty()
        && written
            .strip_suffix(word)
            .is_some_and(|start| start.chars().next_back().is_none_or(char::is_whitespace))
}

fn replacement<'a>(
    typed: &str,
    before_cursor: &str,
    table: &'a BTreeMap<String, String>,
) -> Option<(&'a str, &'a str)> {
    table
        .iter()
        .find(|(text, _)| ends_with_word(typed, text) && ends_with_word(before_cursor, text))
        .filter(|(_, with)| with.len() <= LONGEST_MESSAGE && !with.contains('\0'))
        .map(|(text, with)| (text.as_str(), with.as_str()))
}

impl State {
    fn replaces_text(&self) -> bool {
        !self.keyboard.text_substitutions.is_empty() && !self.seat.input_method().has_instance()
    }

    pub fn follow_typing(&mut self, modifiers: &ModifiersState, keysym: Keysym) {
        if keysym.is_modifier_key() {
            return;
        }
        self.typing.after_return = matches!(keysym, Keysym::Return | Keysym::KP_Enter);
        if !self.replaces_here() {
            return self.typing.interrupt();
        }
        let shortcut = modifiers.ctrl || modifiers.alt || modifiers.logo;
        match keysym.key_char().filter(|_| !shortcut) {
            Some(BACKSPACE) => _ = self.typing.typed.pop(),
            Some(character) if !character.is_control() => self.follow_character(character),
            _ => self.typing.interrupt(),
        }
    }

    pub fn follow_composed(&mut self, written: &str) {
        if self.replaces_here() {
            for character in written.chars() {
                self.follow_character(character);
            }
        }
    }

    fn replaces_here(&self) -> bool {
        self.replaces_text() && self.typing.field.is_some() && self.typing.prose
    }

    fn follow_character(&mut self, character: char) {
        if ends_a_word(character) {
            self.replace_typed();
        }
        self.typing.typed.push(character);
    }

    fn replace_typed(&mut self) {
        let typing = &mut self.typing;
        let table = &self.keyboard.text_substitutions;
        let found = replacement(&typing.typed, &typing.before_cursor, table);
        let Some((text, with)) = found else {
            let longest = table.keys().map(String::len).max().unwrap_or_default();
            return typing.keep_last(longest);
        };
        typing.interrupt();
        let text_input = self.seat.text_input();
        let mut replaced = false;
        text_input.with_active_text_input(|field, _| {
            if typing.field.as_ref() == Some(field) {
                field.delete_surrounding_text(text.len() as u32, 0);
                field.commit_string(Some(with.to_owned()));
                replaced = true;
            }
        });
        if replaced {
            text_input.done(false);
        }
    }

    fn enter_newest_text_input(&self, client: &Client) {
        if self.seat.input_method().has_instance() {
            return;
        }
        let mut newest = None;
        let text_input = self.seat.text_input();
        text_input.with_focused_text_input(|field, surface| {
            newest = Some((field.clone(), surface.clone()));
        });
        if let Some((field, surface)) = newest
            && field.client().as_ref() == Some(client)
        {
            field.enter(&surface);
        }
    }
}

impl<I, Data> Dispatch<I, Data> for State
where
    I: Resource + 'static,
    I::Request: 'static,
    Data: Dispatch2<I, State>,
{
    fn request(
        state: &mut Self,
        client: &Client,
        resource: &I,
        request: I::Request,
        data: &Data,
        display: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        let any: &dyn Any = &request;
        if let Some(field) = (resource as &dyn Any).downcast_ref()
            && let Some(request) = any.downcast_ref()
            && !state.seat.input_method().has_instance()
        {
            state.typing.hear(field, request);
            if state.typing.field.is_none() {
                state.discard_dictation();
            }
        }
        let new_field = matches!(
            any.downcast_ref(),
            Some(manager::Request::GetTextInput { .. })
        );
        data.request(state, client, resource, request, display, data_init);
        if new_field {
            state.enter_newest_text_input(client);
        }
    }

    fn destroyed(state: &mut Self, client: ClientId, resource: &I, data: &Data) {
        data.destroyed(state, client, resource);
        let input_method = (resource as &dyn Any).is::<ZwpInputMethodV2>();
        if input_method && !state.seat.input_method().has_instance() {
            state.seat.text_input().enter();
        }
    }
}

impl<I, Data> GlobalDispatch<I, Data> for State
where
    I: Resource,
    Data: GlobalDispatch2<I, State>,
{
    fn bind(
        state: &mut Self,
        display: &DisplayHandle,
        client: &Client,
        resource: New<I>,
        data: &Data,
        data_init: &mut DataInit<'_, Self>,
    ) {
        data.bind(state, display, client, resource, data_init);
    }

    fn can_view(client: Client, data: &Data) -> bool {
        data.can_view(&client)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(typed: &str, before_cursor: &str) -> Option<String> {
        let table = BTreeMap::from(
            [
                ("omw", "On my way!"),
                (":ok:", "👌"),
                ("tel", "\0"),
                ("", "never"),
            ]
            .map(|(text, with)| (text.to_owned(), with.to_owned())),
        );
        replacement(typed, before_cursor, &table).map(|(_, with)| with.to_owned())
    }

    #[test]
    fn a_word_is_replaced_only_when_the_keys_and_the_field_both_end_with_it() {
        let way = Some("On my way!".to_owned());
        assert_eq!(found("omw", "omw"), way);
        assert_eq!(found("ok omw", "¡Sí! omw"), way);
        assert_eq!(found("so :ok:", "so :ok:").as_deref(), Some("👌"));
        assert_eq!(found("nomw", "nomw"), None);
        assert_eq!(found("omw", "nomw"), None);
        assert_eq!(found("omwx", "omw"), None);
        assert_eq!(found("omw", "om"), None);
        assert_eq!(found("omw", ""), None);
        assert_eq!(found("tel", "tel"), None);
        assert_eq!(found("", ""), None);
    }

    #[test]
    fn after_return_the_line_is_empty_until_the_field_tells_another_text() {
        let mut typing = Typing::default();
        typing.place_cursor("ab", "");
        assert_eq!(typing.line_before_cursor(), "ab");
        typing.after_return = true;
        typing.place_cursor("ab", "");
        assert_eq!(typing.line_before_cursor(), "");
        typing.place_cursor("c", "");
        assert_eq!(typing.line_before_cursor(), "c");
    }

    #[test]
    fn only_fields_for_prose_are_replaced_in_and_never_hidden_or_terminal_ones() {
        let none = ContentHint::None;
        assert!(is_prose(none, ContentPurpose::Normal));
        assert!(is_prose(ContentHint::Multiline, ContentPurpose::Name));
        assert!(!is_prose(ContentHint::HiddenText, ContentPurpose::Normal));
        assert!(!is_prose(
            ContentHint::SensitiveData,
            ContentPurpose::Normal
        ));
        for purpose in [
            ContentPurpose::Password,
            ContentPurpose::Pin,
            ContentPurpose::Terminal,
            ContentPurpose::Url,
            ContentPurpose::Email,
            ContentPurpose::Number,
        ] {
            assert!(!is_prose(none, purpose), "{purpose:?}");
        }
    }

    #[test]
    fn long_typing_keeps_only_the_last_whole_characters_that_a_word_may_need() {
        let mut typing = Typing {
            typed: "una señal".to_owned(),
            ..Typing::default()
        };
        typing.keep_last(4);
        assert_eq!(typing.typed, "ñal");
        typing.keep_last(40);
        assert_eq!(typing.typed, "ñal");
    }
}
