use bk::prelude::*;
use config::{KeyboardType, input_source_parts};
use design::SETTINGS_SHORTCUT_RADIUS;
use torin::prelude::Gaps;
use xkbcommon::xkb;

const KEY: f32 = 17.0;
const PITCH: f32 = 20.0;
const ROW_SHIFT: f32 = 5.0;
const SPACE_BAR: f32 = 132.0;
const ISO_ROWS: [&[u32]; 4] = [
    &[49, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21],
    &[24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35],
    &[38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 51],
    &[94, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61],
];
const ANSI_ROWS: [&[u32]; 4] = [
    ISO_ROWS[0],
    &[24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 51],
    &[38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48],
    &[52, 53, 54, 55, 56, 57, 58, 59, 60, 61],
];
const DEAD_KEYS: [(u32, &str); 12] = [
    (xkb::keysyms::KEY_dead_grave, "`"),
    (xkb::keysyms::KEY_dead_acute, "\u{b4}"),
    (xkb::keysyms::KEY_dead_circumflex, "^"),
    (xkb::keysyms::KEY_dead_tilde, "~"),
    (xkb::keysyms::KEY_dead_macron, "\u{af}"),
    (xkb::keysyms::KEY_dead_breve, "\u{2d8}"),
    (xkb::keysyms::KEY_dead_abovedot, "\u{2d9}"),
    (xkb::keysyms::KEY_dead_diaeresis, "\u{a8}"),
    (xkb::keysyms::KEY_dead_abovering, "\u{2da}"),
    (xkb::keysyms::KEY_dead_doubleacute, "\u{2dd}"),
    (xkb::keysyms::KEY_dead_caron, "\u{2c7}"),
    (xkb::keysyms::KEY_dead_cedilla, "\u{b8}"),
];

fn printed(state: &xkb::State, code: u32) -> String {
    let code = xkb::Keycode::new(code);
    let typed = state.key_get_utf8(code);
    if typed.chars().any(|character| !character.is_control()) {
        return typed;
    }
    let keysym = state.key_get_one_sym(code).raw();
    DEAD_KEYS
        .iter()
        .find(|(dead, _)| *dead == keysym)
        .map_or_else(String::new, |(_, mark)| (*mark).to_owned())
}

pub fn printed_keys(source: &str, kind: KeyboardType) -> Vec<Vec<String>> {
    if source.contains('\0') {
        return Vec::new();
    }
    let (layout, variant) = input_source_parts(source);
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let keymap = xkb::Keymap::new_from_names(
        &context,
        "",
        "",
        layout,
        variant,
        None,
        xkb::KEYMAP_COMPILE_NO_FLAGS,
    );
    let Some(keymap) = keymap else {
        return Vec::new();
    };
    let state = xkb::State::new(&keymap);
    let rows = match kind {
        KeyboardType::Ansi => ANSI_ROWS,
        _ => ISO_ROWS,
    };
    rows.iter()
        .map(|row| row.iter().map(|code| printed(&state, *code)).collect())
        .collect()
}

fn key(label: String, width: f32) -> Rect {
    rect()
        .width(Size::px(width))
        .height(Size::px(KEY))
        .center()
        .corner_radius(SETTINGS_SHORTCUT_RADIUS)
        .background_style(ShapeStyle::Role(Role::ControlBackground))
        .child(Text::new(label).font(CAPTION))
}

pub fn drawing(rows: Vec<Vec<String>>) -> Rect {
    let lines = rows.into_iter().enumerate().map(|(index, row)| {
        rect()
            .padding(Gaps::new(0.0, 0.0, 0.0, ROW_SHIFT * index as f32))
            .child(
                HStack::new()
                    .spacing(PITCH - KEY)
                    .children(row.into_iter().map(|label| key(label, KEY))),
            )
    });
    rect()
        .padding(SPACE_2)
        .corner_radius(SETTINGS_SHORTCUT_RADIUS)
        .background_style(ShapeStyle::Role(Role::SunkenBackground))
        .child(
            VStack::new().spacing(PITCH - KEY).children(lines).child(
                rect()
                    .width(Size::fill())
                    .center()
                    .child(key(String::new(), SPACE_BAR)),
            ),
        )
}
