use freya_core::accessibility::tree::ACCESSIBILITY_ROOT_ID;
use freya_core::integration::UserEvent;
use freya_core::prelude::*;

use crate::shared::base::layer::StripHandle;

pub(crate) fn use_lit(item: AccessibilityId) -> bool {
    let focus = use_focus(item);
    let window = Platform::get().current_window();
    focus() == Focus::Keyboard && *window.is_app_focused.read()
}

pub(crate) fn opened_by_keys(open: impl Fn() + 'static) -> impl Fn(Event<KeyboardEventData>) {
    move |event| {
        if event.is_press_event() || event.key == Key::Named(NamedKey::ArrowDown) {
            open();
        }
    }
}

fn move_focus(strategy: AccessibilityFocusStrategy) {
    let window = Platform::get().current_window();
    window.send(UserEvent::FocusAccessibilityNode(strategy));
}

pub(crate) fn use_forgotten_focus() {
    let has_keys = Platform::get().current_window().is_app_focused;
    use_side_effect(move || {
        if !*has_keys.read() {
            move_focus(AccessibilityFocusStrategy::Node(ACCESSIBILITY_ROOT_ID));
        }
    });
}

pub(crate) fn walk(
    strip: StripHandle,
    names: Vec<String>,
    titles: Vec<AccessibilityId>,
) -> impl Fn(Event<KeyboardEventData>) {
    move |event| {
        let focused = *Platform::get()
            .current_window()
            .focused_accessibility_id
            .peek();
        if focused == ACCESSIBILITY_ROOT_ID {
            return;
        }
        let across = AccessibilityFocusMovement::OutsideGroup;
        move_focus(match &event.key {
            Key::Named(NamedKey::Escape) => return strip.give_back_keys(),
            Key::Named(NamedKey::ArrowLeft) => AccessibilityFocusStrategy::Backward(across),
            Key::Named(NamedKey::ArrowRight) => AccessibilityFocusStrategy::Forward(across),
            Key::Character(letter) => {
                let at = titles.iter().position(|title| *title == focused);
                match next_with_letter(&names, at, letter) {
                    Some(next) => AccessibilityFocusStrategy::Node(titles[next]),
                    None => return,
                }
            }
            _ => return,
        });
    }
}

fn next_with_letter(names: &[String], at: Option<usize>, letter: &str) -> Option<usize> {
    let letter = letter.to_lowercase();
    let first = at.map_or(0, |at| at + 1);
    (first..names.len())
        .chain(0..first.min(names.len()))
        .find(|index| names[*index].to_lowercase().starts_with(&letter))
}

#[cfg(test)]
mod tests {
    use super::next_with_letter;

    #[test]
    fn a_letter_goes_to_the_next_menu_that_starts_with_it_and_wraps() {
        let names = ["", "Files", "File", "Edit", "Élan", "Format"].map(str::to_owned);
        assert_eq!(next_with_letter(&names, Some(0), "f"), Some(1));
        assert_eq!(next_with_letter(&names, Some(2), "F"), Some(5));
        assert_eq!(next_with_letter(&names, Some(5), "f"), Some(1));
        assert_eq!(next_with_letter(&names, None, "é"), Some(4));
        assert_eq!(next_with_letter(&names, Some(3), "e"), Some(3));
        assert_eq!(next_with_letter(&names, Some(3), "z"), None);
    }
}
