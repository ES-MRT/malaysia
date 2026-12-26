use std::collections::BTreeMap;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Keyboard {
    pub repeat_delay: u16,
    pub repeat_rate: u16,
    #[serde(rename = "caps-lock-key")]
    pub caps_lock: ModifierKey,
    #[serde(rename = "control-key")]
    pub control: ModifierKey,
    #[serde(rename = "option-key")]
    pub option: ModifierKey,
    #[serde(rename = "command-key")]
    pub command: ModifierKey,
    pub input_sources: Vec<String>,
    pub switch_input_source: SwitchInputSource,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub shortcuts: BTreeMap<String, String>,
    pub shortcuts_off: Vec<String>,
    pub standard_function_keys: bool,
    pub key_labels: KeyLabels,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum KeyLabels {
    #[default]
    Automatic,
    Mac,
    Generic,
}

impl KeyLabels {
    pub const ALL: [KeyLabels; 3] = [Self::Automatic, Self::Mac, Self::Generic];
    pub const KEYS: &[&str] = &["automatic", "mac", "generic"];
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum ModifierKey {
    CapsLock,
    Control,
    Option,
    Command,
    Escape,
    None,
}

impl ModifierKey {
    pub const ALL: [ModifierKey; 6] = [
        Self::CapsLock,
        Self::Control,
        Self::Option,
        Self::Command,
        Self::Escape,
        Self::None,
    ];
    pub const KEYS: &[&str] = &[
        "caps-lock",
        "control",
        "option",
        "command",
        "escape",
        "none",
    ];
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum SwitchInputSource {
    #[default]
    ControlSpace,
    OptionShift,
    CapsLock,
}

impl SwitchInputSource {
    pub const ALL: [SwitchInputSource; 3] = [Self::ControlSpace, Self::OptionShift, Self::CapsLock];
    pub const KEYS: &[&str] = &["control-space", "option-shift", "caps-lock"];

    pub fn xkb_option(self) -> &'static str {
        match self {
            Self::ControlSpace => "grp:ctrl_space_toggle",
            Self::OptionShift => "grp:alt_shift_toggle",
            Self::CapsLock => "grp:caps_toggle",
        }
    }
}

impl Keyboard {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "repeat-delay",
            ValueKind::Integer(0, u16::MAX as i64),
            "Milliseconds a key is held before it starts repeating.",
        ),
        Setting::new(
            "repeat-rate",
            ValueKind::Integer(0, u16::MAX as i64),
            "Times per second a held key repeats; 0 turns repeating off.",
        ),
        Setting::new(
            "caps-lock-key",
            ValueKind::Choice(ModifierKey::KEYS),
            "What the Caps Lock key does.",
        ),
        Setting::new(
            "control-key",
            ValueKind::Choice(ModifierKey::KEYS),
            "What the Control keys do.",
        ),
        Setting::new(
            "option-key",
            ValueKind::Choice(ModifierKey::KEYS),
            "What the Option (Alt) keys do.",
        ),
        Setting::new(
            "command-key",
            ValueKind::Choice(ModifierKey::KEYS),
            "What the Command (Super) keys do.",
        ),
        Setting::new(
            "input-sources",
            ValueKind::List,
            "The keyboard layouts, first the one in use after logging in, as XKB names such as es, latam or us(intl); at most four. Empty follows the system.",
        ),
        Setting::new(
            "switch-input-source",
            ValueKind::Choice(SwitchInputSource::KEYS),
            "The keys that change to the next input source.",
        ),
        Setting::new(
            "shortcuts",
            ValueKind::Table,
            "The keys of each desktop shortcut that differs from its default, by the shortcut's name, written as modifiers and a key joined by +, such as Control+Super+q or Shift+Super+3.",
        ),
        Setting::new(
            "shortcuts-off",
            ValueKind::List,
            "The names of the desktop shortcuts that are turned off.",
        ),
        Setting::new(
            "standard-function-keys",
            ValueKind::Switch,
            "On an Apple keyboard F1 to F12 act as function keys, and with fn held as their printed feature.",
        ),
        Setting::new(
            "key-labels",
            ValueKind::Choice(KeyLabels::KEYS),
            "How shortcuts name the modifier keys: as a Mac keyboard prints them, as a PC keyboard does, or by the keyboard used last.",
        ),
    ];
}

impl Default for Keyboard {
    fn default() -> Keyboard {
        Keyboard {
            repeat_delay: 200,
            repeat_rate: 25,
            caps_lock: ModifierKey::CapsLock,
            control: ModifierKey::Control,
            option: ModifierKey::Option,
            command: ModifierKey::Command,
            input_sources: Vec::new(),
            switch_input_source: SwitchInputSource::default(),
            shortcuts: BTreeMap::new(),
            shortcuts_off: Vec::new(),
            standard_function_keys: false,
            key_labels: KeyLabels::default(),
        }
    }
}

impl Keyboard {
    pub fn load() -> Keyboard {
        crate::load("keyboard")
    }

    pub fn modifiers(&self) -> [ModifierKey; 4] {
        [self.caps_lock, self.control, self.option, self.command]
    }

    pub fn shows_mac_keys(&self, apple_keyboard: bool) -> bool {
        match self.key_labels {
            KeyLabels::Automatic => apple_keyboard,
            KeyLabels::Mac => true,
            KeyLabels::Generic => false,
        }
    }
}

const INPUT_DEVICES: &str = "/proc/bus/input/devices";
const FUNCTION_KEY_MODE: &str = "/sys/module/hid_apple/parameters/fnmode";
const KEYS_OF_A_KEYBOARD: u64 = 0xFFFF_FFFE;
const APPLE_OVER_BLUETOOTH: &str = "004c";
const APPLE_OVER_USB: &str = "05ac";
const BLUETOOTH: &str = "0005";

pub fn input_devices() -> String {
    std::fs::read_to_string(INPUT_DEVICES).unwrap_or_default()
}

pub fn apple_keyboard(devices: &str, handler: Option<&str>) -> Option<bool> {
    devices
        .split("\n\n")
        .filter_map(|device| {
            let field = |name: &str| device.lines().find_map(|line| line.strip_prefix(name));
            let handled = field("H: Handlers=")?
                .split_whitespace()
                .any(|each| handler.is_none_or(|handler| each == handler));
            let lowest_keys = field("B: KEY=")?.split_whitespace().next_back()?;
            let lowest_keys = u64::from_str_radix(lowest_keys, 16).ok()?;
            if !handled || lowest_keys & KEYS_OF_A_KEYBOARD != KEYS_OF_A_KEYBOARD {
                return None;
            }
            let identity = field("I: ")?;
            let id = |name: &str| {
                identity
                    .split_whitespace()
                    .find_map(|part| part.strip_prefix(name))
            };
            let vendor = id("Vendor=")?;
            Some(
                vendor == APPLE_OVER_BLUETOOTH
                    || vendor == APPLE_OVER_USB && id("Bus=") == Some(BLUETOOTH)
                    || field("N: Name=\"").is_some_and(|name| name.starts_with("Apple")),
            )
        })
        .reduce(|any, apple| any || apple)
}

pub fn kernel_sends_function_keys_first() -> Option<bool> {
    function_keys_first(&std::fs::read_to_string(FUNCTION_KEY_MODE).ok()?)
}

fn function_keys_first(mode: &str) -> Option<bool> {
    match mode.trim() {
        "1" | "3" => Some(false),
        "2" => Some(true),
        _ => None,
    }
}

pub const INPUT_SOURCES: usize = 4;

pub fn input_source_parts(source: &str) -> (&str, &str) {
    match source.split_once('(') {
        Some((layout, variant)) => (layout, variant.trim_end_matches(')')),
        None => (source, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAGIC: &str = "I: Bus=0005 Vendor=004c Product=0267 Version=0067\nN: Name=\"Teclado de Ana\"\nH: Handlers=sysrq kbd event4 leds \nB: KEY=10000 0 0 0 1007b00001007 ff9f207ac14057ff ffbeffdfffefffff fffffffffffffffe\n";
    const MACBOOK: &str = "I: Bus=001c Vendor=0000 Product=0000 Version=0000\nN: Name=\"Apple SPI Keyboard\"\nH: Handlers=sysrq kbd event2 leds \nB: KEY=10000 0 0 0 1007b00001007 ff9f207ac14057ff ffbeffdfffefffff fffffffffffffffe\n";
    const KEYCHRON: &str = "I: Bus=0003 Vendor=05ac Product=024f Version=0111\nN: Name=\"Keychron K3\"\nH: Handlers=sysrq kbd event9 leds \nB: KEY=1000000000007 ff9f207ac14057ff febeffdfffefffff fffffffffffffffe\n";
    const PC: &str = "I: Bus=0011 Vendor=0001 Product=0001 Version=ab83\nN: Name=\"AT Translated Set 2 keyboard\"\nH: Handlers=sysrq kbd leds event3 \nB: KEY=402000000 3803078f800d001 feffffdfffefffff fffffffffffffffe\n";
    const POWER_BUTTON: &str = "I: Bus=0019 Vendor=0000 Product=0001 Version=0000\nN: Name=\"Power Button\"\nH: Handlers=kbd event0 \nB: KEY=10000000000000 0\n";
    const MAGIC_MOUSE: &str = "I: Bus=0005 Vendor=004c Product=0269 Version=0001\nN: Name=\"Magic Mouse\"\nH: Handlers=mouse1 event7 \nB: KEY=30000 0 0 0 0\n";

    #[test]
    fn an_apple_keyboard_is_told_from_a_pc_one_a_clone_a_power_button_and_an_apple_mouse() {
        let of = |devices: &[&str], handler| apple_keyboard(&devices.join("\n"), handler);
        assert_eq!(of(&[POWER_BUTTON, MAGIC_MOUSE], None), None);
        assert_eq!(of(&[POWER_BUTTON, PC, KEYCHRON], None), Some(false));
        assert_eq!(of(&[PC, MAGIC], None), Some(true));
        assert_eq!(of(&[MACBOOK], None), Some(true));
        assert_eq!(of(&[PC, MAGIC], Some("event3")), Some(false));
        assert_eq!(of(&[PC, MAGIC], Some("event4")), Some(true));
        assert_eq!(of(&[PC, MAGIC, POWER_BUTTON], Some("event0")), None);
        assert_eq!(of(&[PC, MAGIC], Some("event")), None);
    }

    #[test]
    fn the_kernel_sends_the_printed_features_first_unless_told_to_send_function_keys() {
        assert_eq!(function_keys_first("3\n"), Some(false));
        assert_eq!(function_keys_first("1"), Some(false));
        assert_eq!(function_keys_first("2\n"), Some(true));
        assert_eq!(function_keys_first("0\n"), None);
        assert_eq!(function_keys_first("4\n"), None);
    }

    #[test]
    fn the_labels_follow_the_keyboard_only_when_automatic() {
        let with = |key_labels| Keyboard {
            key_labels,
            ..Keyboard::default()
        };
        assert!(with(KeyLabels::Automatic).shows_mac_keys(true));
        assert!(!with(KeyLabels::Automatic).shows_mac_keys(false));
        assert!(with(KeyLabels::Mac).shows_mac_keys(false));
        assert!(!with(KeyLabels::Generic).shows_mac_keys(true));
    }
}
