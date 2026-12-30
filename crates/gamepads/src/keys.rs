const KEYS: &[(&str, u16, &str)] = &[
    ("KeyQ", 16, "Q"),
    ("KeyW", 17, "W"),
    ("KeyE", 18, "E"),
    ("KeyR", 19, "R"),
    ("KeyT", 20, "T"),
    ("KeyY", 21, "Y"),
    ("KeyU", 22, "U"),
    ("KeyI", 23, "I"),
    ("KeyO", 24, "O"),
    ("KeyP", 25, "P"),
    ("KeyA", 30, "A"),
    ("KeyS", 31, "S"),
    ("KeyD", 32, "D"),
    ("KeyF", 33, "F"),
    ("KeyG", 34, "G"),
    ("KeyH", 35, "H"),
    ("KeyJ", 36, "J"),
    ("KeyK", 37, "K"),
    ("KeyL", 38, "L"),
    ("KeyZ", 44, "Z"),
    ("KeyX", 45, "X"),
    ("KeyC", 46, "C"),
    ("KeyV", 47, "V"),
    ("KeyB", 48, "B"),
    ("KeyN", 49, "N"),
    ("KeyM", 50, "M"),
    ("Digit1", 2, "1"),
    ("Digit2", 3, "2"),
    ("Digit3", 4, "3"),
    ("Digit4", 5, "4"),
    ("Digit5", 6, "5"),
    ("Digit6", 7, "6"),
    ("Digit7", 8, "7"),
    ("Digit8", 9, "8"),
    ("Digit9", 10, "9"),
    ("Digit0", 11, "0"),
    ("F1", 59, "F1"),
    ("F2", 60, "F2"),
    ("F3", 61, "F3"),
    ("F4", 62, "F4"),
    ("F5", 63, "F5"),
    ("F6", 64, "F6"),
    ("F7", 65, "F7"),
    ("F8", 66, "F8"),
    ("F9", 67, "F9"),
    ("F10", 68, "F10"),
    ("F11", 87, "F11"),
    ("F12", 88, "F12"),
    ("Escape", 1, "Esc"),
    ("Minus", 12, "-"),
    ("Equal", 13, "="),
    ("Backspace", 14, "⌫"),
    ("Tab", 15, "⇥"),
    ("BracketLeft", 26, "["),
    ("BracketRight", 27, "]"),
    ("Enter", 28, "↩"),
    ("ControlLeft", 29, "Ctrl"),
    ("Semicolon", 39, ";"),
    ("Quote", 40, "'"),
    ("Backquote", 41, "`"),
    ("ShiftLeft", 42, "⇧"),
    ("Backslash", 43, "\\"),
    ("Comma", 51, ","),
    ("Period", 52, "."),
    ("Slash", 53, "/"),
    ("ShiftRight", 54, "⇧"),
    ("AltLeft", 56, "Alt"),
    ("Space", 57, "␣"),
    ("CapsLock", 58, "⇪"),
    ("ControlRight", 97, "Ctrl"),
    ("AltRight", 100, "Alt"),
    ("Home", 102, "Home"),
    ("ArrowUp", 103, "↑"),
    ("PageUp", 104, "PgUp"),
    ("ArrowLeft", 105, "←"),
    ("ArrowRight", 106, "→"),
    ("End", 107, "End"),
    ("ArrowDown", 108, "↓"),
    ("PageDown", 109, "PgDn"),
    ("Insert", 110, "Ins"),
    ("Delete", 111, "⌦"),
    ("MetaLeft", 125, "⌘"),
];

pub fn of_code(code: &str) -> Option<u16> {
    KEYS.iter()
        .find(|(own, ..)| *own == code)
        .map(|(_, key, _)| *key)
}

pub fn name(key: u16) -> &'static str {
    KEYS.iter()
        .find(|(_, own, _)| *own == key)
        .map_or("?", |(.., name)| name)
}

pub fn of_name(name: &str) -> Option<u16> {
    match name.to_lowercase().as_str() {
        "space" => Some(57),
        "left" => Some(105),
        "right" => Some(106),
        "up" => Some(103),
        "down" => Some(108),
        lower => KEYS
            .iter()
            .find(|(.., shown)| shown.to_lowercase() == lower)
            .map(|(_, key, _)| *key),
    }
}

pub fn all() -> impl Iterator<Item = u16> {
    KEYS.iter().map(|(_, key, _)| *key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_named_by_the_browser_is_found_by_its_linux_code_and_back() {
        assert_eq!(of_code("KeyA"), Some(30));
        assert_eq!(of_code("Space"), Some(57));
        assert_eq!(name(30), "A");
        assert_eq!(of_code("Nothing"), None);
        assert_eq!(of_name("3"), Some(4));
        assert_eq!(of_name("space"), Some(57));
    }
}
