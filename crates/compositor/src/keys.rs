use std::any::{Any, TypeId};
use std::sync::mpsc::{Sender, channel};

use config::{
    Action, Chord, GlobeKeyAction, Held, INPUT_SOURCES, Keyboard, ModifierKey, apple_keyboard,
    input_devices, input_source_parts, kernel_sends_function_keys_first, keyboard_id,
};
use smithay::backend::input::InputBackend;
use smithay::backend::input::KeyState;
use smithay::backend::libinput::LibinputInputBackend;
use smithay::input::keyboard::{
    Keycode, Keysym, KeysymHandle, ModifiersState, XkbConfig, keysyms, xkb,
};
use smithay::reexports::input::Device as InputDevice;
use smithay::reexports::wayland_server::{DisplayHandle, Resource};
use smithay::wayland::keyboard_shortcuts_inhibit::{
    KeyboardShortcutsInhibitHandler, KeyboardShortcutsInhibitState, KeyboardShortcutsInhibitor,
    KeyboardShortcutsInhibitorSeat,
};

use crate::security::unsandboxed;
use crate::state::State;

pub const GLOBE: u32 = 472;
pub const CONTROL: [u32; 2] = [37, 105];
pub const COMMAND: [u32; 2] = [133, 134];
const KEYS: [(ModifierKey, [u32; 2]); 6] = [
    (ModifierKey::CapsLock, [66, 66]),
    (ModifierKey::Control, CONTROL),
    (ModifierKey::Option, [64, 108]),
    (ModifierKey::Command, COMMAND),
    (ModifierKey::Globe, [GLOBE, GLOBE]),
    (ModifierKey::Escape, [9, 9]),
];
const POSITIONAL_KEYCODES: [u32; 11] = [10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 49];
const FUNCTION_ROW: [(u32, [u32; 2]); 12] = [
    (67, [232, 232]),
    (68, [233, 233]),
    (69, [128, 128]),
    (70, [225, 212]),
    (71, [256, 237]),
    (72, [150, 238]),
    (73, [173, 173]),
    (74, [172, 172]),
    (75, [171, 171]),
    (76, [121, 121]),
    (95, [122, 122]),
    (96, [123, 123]),
];
const APPEARANCE: &str = "appearance";
const MAC_KEY_LABELS: &str = "mac_key_labels";

#[derive(Debug, PartialEq)]
enum BoundKey {
    Position(u32),
    Symbol(u32),
}

#[derive(Debug, PartialEq)]
pub struct Binding {
    held: Held,
    key: BoundKey,
    action: Action,
}

pub struct Keys {
    bindings: Vec<Binding>,
    last_device: Option<InputDevice>,
    modifiers: [ModifierKey; 5],
    globe_alone: bool,
    pub apple_keyboard: bool,
    swaps_function_row: bool,
    printed_features: [u32; 12],
    labels: Sender<bool>,
    mac_labels: Option<bool>,
    inhibit: KeyboardShortcutsInhibitState,
}

impl Keys {
    pub fn new(display: &DisplayHandle, keyboard: &Keyboard) -> Keys {
        let (labels, wanted) = channel::<bool>();
        std::thread::spawn(move || {
            for mac in wanted {
                if let Err(error) = config::store(APPEARANCE, MAC_KEY_LABELS, mac) {
                    tracing::warn!(%error, "the key labels were not published");
                }
            }
        });
        let mut keys = Keys {
            bindings: bindings(keyboard),
            last_device: None,
            modifiers: keyboard.modifiers_of(None),
            globe_alone: false,
            apple_keyboard: apple_keyboard(&input_devices(), None).unwrap_or_default(),
            swaps_function_row: false,
            printed_features: FUNCTION_ROW.map(|(_, printed)| printed[0]),
            labels,
            mac_labels: None,
            inhibit: KeyboardShortcutsInhibitState::new::<State>(display),
        };
        keys.follow(keyboard);
        keys
    }

    pub fn shows_mac_labels(&self) -> bool {
        self.mac_labels == Some(true)
    }

    fn follow(&mut self, keyboard: &Keyboard) {
        let device = self
            .last_device
            .as_ref()
            .map(|device| keyboard_id(device.id_vendor(), device.id_product()));
        self.modifiers = keyboard.modifiers_of(device.as_deref());
        self.swaps_function_row = self.apple_keyboard
            && kernel_sends_function_keys_first()
                .is_some_and(|first| first != keyboard.standard_function_keys);
        let mac = keyboard.shows_mac_keys(self.apple_keyboard);
        if self.mac_labels.replace(mac) != Some(mac) {
            let _ = self.labels.send(mac);
        }
    }
}

fn bindings(keyboard: &Keyboard) -> Vec<Binding> {
    keyboard
        .bound()
        .filter_map(|(chord, action)| binding(chord, action))
        .collect()
}

fn binding(chord: Chord, action: Action) -> Option<Binding> {
    let key = match chord.position() {
        Some(position) => BoundKey::Position(POSITIONAL_KEYCODES[position]),
        None => BoundKey::Symbol(symbol(chord.key)?),
    };
    Some(Binding {
        held: chord.held,
        key,
        action,
    })
}

fn symbol(key: &str) -> Option<u32> {
    let mut characters = key.chars();
    let keysym = match (characters.next(), characters.next()) {
        (Some(character), None) => xkb::utf32_to_keysym(character as u32),
        _ if key.contains('\0') => return None,
        _ => xkb::keysym_from_name(key, xkb::KEYSYM_CASE_INSENSITIVE),
    };
    (keysym.raw() != xkb::keysyms::KEY_NoSymbol).then(|| lower_case(keysym))
}

fn lower_case(keysym: Keysym) -> u32 {
    keysym
        .key_char()
        .filter(|character| character.is_uppercase())
        .and_then(|upper| upper.to_lowercase().next())
        .map_or(keysym.raw(), |lower| {
            xkb::utf32_to_keysym(lower as u32).raw()
        })
}

fn bound_action(
    bindings: &[Binding],
    modifiers: &ModifiersState,
    keycode: u32,
    symbols: [Keysym; 2],
) -> Option<(Action, bool)> {
    let held = Held {
        control: modifiers.ctrl,
        option: modifiers.alt,
        shift: modifiers.shift,
        command: modifiers.logo,
    };
    let symbols = symbols.map(lower_case);
    bindings.iter().find_map(|binding| {
        let pressed = match binding.key {
            BoundKey::Position(position) => position == keycode,
            BoundKey::Symbol(keysyms::KEY_equal) => symbols
                .iter()
                .any(|symbol| matches!(*symbol, keysyms::KEY_equal | keysyms::KEY_plus)),
            BoundKey::Symbol(symbol) => symbols.contains(&symbol),
        };
        let back = binding.action.goes_back_with_shift()
            && !binding.held.shift
            && held
                == Held {
                    shift: true,
                    ..binding.held
                };
        (pressed && (back || held == binding.held)).then_some((binding.action, back))
    })
}

fn swapped_in_function_row(pressed: u32, printed_features: &mut [u32; 12]) -> u32 {
    for (index, (function_key, printed)) in FUNCTION_ROW.iter().enumerate() {
        if printed.contains(&pressed) {
            printed_features[index] = pressed;
            return *function_key;
        }
        if *function_key == pressed {
            return printed_features[index];
        }
    }
    pressed
}

fn acts_as(pressed: u32, modifiers: [ModifierKey; 5]) -> Option<u32> {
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
    pub fn remapped<I: InputBackend + 'static>(&mut self, pressed: Keycode) -> Option<Keycode> {
        if TypeId::of::<I>() != TypeId::of::<LibinputInputBackend>() {
            return Some(pressed);
        }
        let pressed = match self.keys.swaps_function_row {
            true => swapped_in_function_row(pressed.raw(), &mut self.keys.printed_features),
            false => pressed.raw(),
        };
        acts_as(pressed, self.keys.modifiers).map(Keycode::new)
    }

    pub fn note_keyboard(&mut self, device: &dyn Any) {
        let Some(device) = device.downcast_ref::<InputDevice>() else {
            return;
        };
        if self.keys.last_device.as_ref() == Some(device) {
            return;
        }
        self.keys.last_device = Some(device.clone());
        let apple = apple_keyboard(&input_devices(), Some(device.sysname()));
        let changed = apple.filter(|apple| *apple != self.keys.apple_keyboard);
        if let Some(apple) = changed {
            self.keys.apple_keyboard = apple;
        }
        let modifiers = self.keys.modifiers;
        self.keys.follow(&self.keyboard);
        if changed.is_some() || modifiers != self.keys.modifiers {
            self.release_keys();
        }
    }

    pub fn forget_lone_keys(&mut self) {
        self.keys.globe_alone = false;
        self.assisted_keys.forget_taps();
    }

    pub fn note_globe(&mut self, keycode: Keycode, state: KeyState) {
        let globe = keycode.raw() == GLOBE;
        match state {
            KeyState::Pressed => self.keys.globe_alone = globe,
            KeyState::Released if globe && std::mem::take(&mut self.keys.globe_alone) => {
                if self.keyboard.press_globe_key == GlobeKeyAction::ChangeInputSource {
                    self.next_input_source(false);
                }
            }
            KeyState::Released => {}
        }
    }

    pub fn next_input_source(&mut self, back: bool) {
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.with_xkb_state(self, |mut context| match back {
            true => context.cycle_prev_layout(),
            false => context.cycle_next_layout(),
        });
    }

    pub fn bound_action(
        &self,
        modifiers: &ModifiersState,
        keycode: Keycode,
        handle: &KeysymHandle,
    ) -> Option<(Action, bool)> {
        let unshifted = handle.raw_latin_sym_or_raw_current_sym();
        let symbols = [
            unshifted.unwrap_or(handle.modified_sym()),
            handle.modified_sym(),
        ];
        bound_action(&self.keys.bindings, modifiers, keycode.raw(), symbols)
    }

    pub fn shortcuts_inhibited(&self) -> bool {
        let focus = self.seat.get_keyboard().unwrap().current_focus();
        focus.is_some_and(|surface| {
            self.seat
                .keyboard_shortcuts_inhibitor_for_surface(&surface)
                .is_some_and(|inhibitor| inhibitor.is_active())
        })
    }

    pub fn reload_keyboard(&mut self) {
        let before = std::mem::replace(&mut self.keyboard, Keyboard::load());
        self.seat.get_keyboard().unwrap().change_repeat_info(
            self.keyboard.repeat_rate.into(),
            self.keyboard.repeat_delay.into(),
        );
        if before != self.keyboard {
            let modifiers = self.keys.modifiers;
            self.keys.bindings = bindings(&self.keyboard);
            self.keys.follow(&self.keyboard);
            if modifiers != self.keys.modifiers {
                self.release_keys();
            }
        }
        if before.turn_backlight_off_after != self.keyboard.turn_backlight_off_after {
            self.watch_idle();
        }
        if before.adjust_backlight_in_low_light != self.keyboard.adjust_backlight_in_low_light {
            self.settle_keyboard_light();
        }
        if before.input_sources != self.keyboard.input_sources {
            self.apply_input_sources();
        }
        if before.touch_bar_shows != self.keyboard.touch_bar_shows {
            self.show_on_touch_bar();
        }
    }

    pub fn show_on_touch_bar(&self) {
        let wanted = self.keyboard.touch_bar_shows.clone();
        std::thread::spawn(move || {
            let shown = config::TouchBar::connected().map(|bar| bar.show(&wanted));
            if let Some(Err(error)) = shown {
                tracing::warn!(%error, "the Touch Bar's keys were not changed");
            }
        });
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
                ..XkbConfig::default()
            },
        };
        let keyboard = self.seat.get_keyboard().unwrap();
        let locked = self
            .virtual_keymap
            .take()
            .unwrap_or_else(|| keyboard.modifier_state().serialized.locked);
        if let Err(error) = keyboard.set_xkb_config(self, config) {
            tracing::warn!(?error, layout, variant, "the input sources were refused");
        }
        let held = keyboard.modifier_state().serialized;
        keyboard.with_xkb_state(self, |mut context| {
            context.set_modifier_mask(held.depressed, held.latched, locked, 0)
        });
    }
}

impl KeyboardShortcutsInhibitHandler for State {
    fn keyboard_shortcuts_inhibit_state(&mut self) -> &mut KeyboardShortcutsInhibitState {
        &mut self.keys.inhibit
    }

    fn new_inhibitor(&mut self, inhibitor: KeyboardShortcutsInhibitor) {
        if inhibitor
            .wl_surface()
            .client()
            .as_ref()
            .is_some_and(unsandboxed)
        {
            inhibitor.activate();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pressed(keyboard: &Keyboard, held: Held, keycode: u32, symbols: [u32; 2]) -> Option<Action> {
        let modifiers = ModifiersState {
            ctrl: held.control,
            alt: held.option,
            shift: held.shift,
            logo: held.command,
            ..ModifiersState::default()
        };
        bound_action(
            &bindings(keyboard),
            &modifiers,
            keycode,
            symbols.map(Keysym::new),
        )
        .map(|(action, _)| action)
    }

    const NONE: Held = Held {
        control: false,
        option: false,
        shift: false,
        command: false,
    };
    const COMMAND: Held = Held {
        command: true,
        ..NONE
    };
    const SHIFT_COMMAND: Held = Held {
        shift: true,
        ..COMMAND
    };

    #[test]
    fn a_shortcut_needs_exactly_its_modifiers_and_its_letter_in_either_case() {
        let keyboard = Keyboard::default();
        let q = |held, symbol| pressed(&keyboard, held, 24, [keysyms::KEY_q, symbol]);
        assert_eq!(q(COMMAND, keysyms::KEY_q), Some(Action::QuitApp));
        assert_eq!(q(COMMAND, keysyms::KEY_Q), Some(Action::QuitApp));
        assert_eq!(q(SHIFT_COMMAND, keysyms::KEY_Q), Some(Action::LogOut));
        assert_eq!(q(NONE, keysyms::KEY_q), None);
        let control_option_command = Held {
            control: true,
            option: true,
            ..COMMAND
        };
        assert_eq!(q(control_option_command, keysyms::KEY_q), None);
    }

    #[test]
    fn digits_and_the_key_above_tab_go_by_their_place_and_the_rest_by_what_they_type() {
        let keyboard = Keyboard::default();
        let quote_on_azerty = [keysyms::KEY_quotedbl, keysyms::KEY_3];
        assert_eq!(
            pressed(&keyboard, SHIFT_COMMAND, 12, quote_on_azerty),
            Some(Action::SaveScreen)
        );
        assert_eq!(pressed(&keyboard, SHIFT_COMMAND, 30, quote_on_azerty), None);
        let masculine_on_spanish = [keysyms::KEY_masculine, keysyms::KEY_masculine];
        assert_eq!(
            pressed(&keyboard, COMMAND, 49, masculine_on_spanish),
            Some(Action::NextWindow)
        );
        let question = [keysyms::KEY_apostrophe, keysyms::KEY_question];
        assert_eq!(
            pressed(&keyboard, SHIFT_COMMAND, 20, question),
            Some(Action::Help)
        );
        let print_with_alt = [keysyms::KEY_Print, keysyms::KEY_Sys_Req];
        let option = Held {
            option: true,
            ..NONE
        };
        assert_eq!(
            pressed(&keyboard, option, 107, print_with_alt),
            Some(Action::SaveWindow)
        );
    }

    #[test]
    fn shift_goes_back_through_apps_and_windows_and_a_changed_shortcut_replaces_its_default() {
        let mut keyboard = Keyboard::default();
        let tab = [keysyms::KEY_Tab, keysyms::KEY_ISO_Left_Tab];
        let modifiers = |shift| ModifiersState {
            logo: true,
            shift,
            ..ModifiersState::default()
        };
        let switch = |keyboard: &Keyboard, shift| {
            bound_action(
                &bindings(keyboard),
                &modifiers(shift),
                23,
                tab.map(Keysym::new),
            )
        };
        assert_eq!(switch(&keyboard, false), Some((Action::SwitchApps, false)));
        assert_eq!(switch(&keyboard, true), Some((Action::SwitchApps, true)));
        keyboard
            .shortcuts
            .insert("switch-apps".into(), "Control+Tab".into());
        keyboard
            .shortcuts
            .insert("minimize".into(), "Super+Tab".into());
        assert_eq!(switch(&keyboard, false), Some((Action::Minimize, false)));
        assert_eq!(switch(&keyboard, true), None);
    }

    #[test]
    fn the_function_row_swaps_each_key_with_its_printed_feature_and_remembers_which_one_it_has() {
        let mut printed = FUNCTION_ROW.map(|(_, printed)| printed[0]);
        assert_eq!(swapped_in_function_row(121, &mut printed), 76);
        assert_eq!(swapped_in_function_row(76, &mut printed), 121);
        assert_eq!(swapped_in_function_row(71, &mut printed), 256);
        assert_eq!(swapped_in_function_row(237, &mut printed), 71);
        assert_eq!(swapped_in_function_row(71, &mut printed), 237);
        assert_eq!(swapped_in_function_row(38, &mut printed), 38);
    }

    #[test]
    fn a_modifier_key_acts_as_the_chosen_one_on_its_own_side_and_other_keys_stay() {
        use ModifierKey::{CapsLock, Command, Control, Globe};
        let usual = [CapsLock, Control, ModifierKey::Option, Command, Globe];
        for code in [66, 37, 105, 64, 108, 133, 134, 472, 9, 38] {
            assert_eq!(acts_as(code, usual), Some(code));
        }
        let chosen = [Globe, Command, ModifierKey::None, Control, Control];
        assert_eq!(acts_as(66, chosen), Some(472));
        assert_eq!(acts_as(105, chosen), Some(134));
        assert_eq!(acts_as(134, chosen), Some(105));
        assert_eq!(acts_as(472, chosen), Some(37));
        assert_eq!(acts_as(64, chosen), None);
        assert_eq!(acts_as(9, chosen), Some(9));
    }
}
