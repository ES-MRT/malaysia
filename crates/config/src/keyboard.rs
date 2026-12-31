use std::collections::BTreeMap;
use std::io;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

use crate::touch_bar::TOUCH_BAR_SHOWS;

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
    #[serde(rename = "globe-key")]
    pub globe: ModifierKey,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub keyboard_modifier_keys: BTreeMap<String, BTreeMap<String, ModifierKey>>,
    pub press_globe_key: GlobeKeyAction,
    pub keyboard_navigation: bool,
    pub keyboard_access: bool,
    pub adjust_backlight_in_low_light: bool,
    pub turn_backlight_off_after: u32,
    pub touch_bar_shows: String,
    pub keyboard_type: KeyboardType,
    pub input_sources: Vec<String>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub shortcuts: BTreeMap<String, String>,
    pub shortcuts_off: Vec<String>,
    pub shortcuts_on: Vec<String>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub app_shortcuts: BTreeMap<String, BTreeMap<String, String>>,
    pub standard_function_keys: bool,
    pub key_labels: KeyLabels,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub text_substitutions: BTreeMap<String, String>,
    pub show_keyboard_menu: bool,
    pub correct_spelling: bool,
    pub capitalize_words: bool,
    pub predictive_text: bool,
    pub suggested_replies: bool,
    pub double_space_period: bool,
    pub spelling: String,
    pub smart_quotes: bool,
    pub double_quotes: String,
    pub single_quotes: String,
    pub dictation: bool,
    pub dictation_languages: Vec<String>,
    pub dictation_microphone: String,
    pub dictation_shortcut: String,
    pub dictation_punctuation: bool,
    pub dictation_offer: bool,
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
    Globe,
    Escape,
    None,
}

impl ModifierKey {
    pub const ALL: [ModifierKey; 7] = [
        Self::CapsLock,
        Self::Control,
        Self::Option,
        Self::Command,
        Self::Globe,
        Self::Escape,
        Self::None,
    ];
    pub const KEYS: &[&str] = &[
        "caps-lock",
        "control",
        "option",
        "command",
        "globe",
        "escape",
        "none",
    ];
}

pub const MODIFIER_KEYS: [&str; 5] = [
    "caps-lock-key",
    "control-key",
    "option-key",
    "command-key",
    "globe-key",
];

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum GlobeKeyAction {
    ChangeInputSource,
    #[default]
    ShowEmoji,
    StartDictation,
    DoNothing,
}

impl GlobeKeyAction {
    pub const ALL: [GlobeKeyAction; 4] = [
        Self::ChangeInputSource,
        Self::ShowEmoji,
        Self::StartDictation,
        Self::DoNothing,
    ];
    pub const KEYS: &[&str] = &[
        "change-input-source",
        "show-emoji",
        "start-dictation",
        "do-nothing",
    ];
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum KeyboardType {
    Ansi,
    #[default]
    Iso,
    Jis,
}

impl KeyboardType {
    pub const ALL: [KeyboardType; 3] = [Self::Ansi, Self::Iso, Self::Jis];
    pub const KEYS: &[&str] = &["ansi", "iso", "jis"];
}

pub const LEDS: &str = "/sys/class/leds";
pub const KEYBOARD_LED: &str = "kbd_backlight";
pub const BACKLIGHT_OFF_AFTER: [u32; 6] = [0, 5, 10, 30, 60, 300];
pub const DICTATION_SHORTCUTS: &[&str] = &[
    "off",
    "control-twice",
    "globe-twice",
    "right-command-twice",
    "left-command-twice",
    "command-twice",
];
pub const DOUBLE_QUOTES: &[&str] = &[
    "\u{201c}abc\u{201d}",
    "\u{201e}abc\u{201c}",
    "\u{201e}abc\u{201d}",
    "\u{201d}abc\u{201d}",
    "\u{ab} abc \u{bb}",
    "\u{ab}abc\u{bb}",
    "\u{bb}abc\u{ab}",
    "\"abc\"",
];
pub const SINGLE_QUOTES: &[&str] = &[
    "\u{2018}abc\u{2019}",
    "\u{201a}abc\u{2018}",
    "\u{201a}abc\u{2019}",
    "\u{2019}abc\u{2019}",
    "\u{2039} abc \u{203a}",
    "\u{2039}abc\u{203a}",
    "\u{203a}abc\u{2039}",
    "'abc'",
];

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
            "globe-key",
            ValueKind::Choice(ModifierKey::KEYS),
            "What the Globe (fn) key does as a modifier.",
        ),
        Setting::new(
            "keyboard-modifier-keys",
            ValueKind::Table,
            "What each modifier key does on one keyboard, by the keyboard's vendor:product in hexadecimal such as 05ac:024f, with the keys caps-lock-key, control-key, option-key, command-key and globe-key; a keyboard without one uses the value of that key above.",
        ),
        Setting::new(
            "press-globe-key",
            ValueKind::Choice(GlobeKeyAction::KEYS),
            "What pressing the Globe (fn) key alone does: change to the next input source, show emoji and symbols, start dictation or nothing.",
        ),
        Setting::new(
            "keyboard-navigation",
            ValueKind::Switch,
            "Tab moves the focus to the next control and Shift-Tab to the previous one, not only between text fields and lists.",
        ),
        Setting::new(
            "keyboard-access",
            ValueKind::Switch,
            "The shortcuts that move the keyboard focus to the menu bar, the Dock, the next window, the toolbar, a floating window and the status menus work.",
        ),
        Setting::new(
            "adjust-backlight-in-low-light",
            ValueKind::Switch,
            "The keyboard light follows the light around the computer.",
        ),
        Setting::new(
            "turn-backlight-off-after",
            ValueKind::Integer(0, 86400),
            "Seconds without use after which the keyboard light turns off; 0 keeps it on.",
        ),
        Setting::new(
            "touch-bar-shows",
            ValueKind::Choice(TOUCH_BAR_SHOWS),
            "What the Touch Bar shows while the Globe (fn) key is up; automatic leaves what its driver chose.",
        ),
        Setting::new(
            "keyboard-type",
            ValueKind::Choice(KeyboardType::KEYS),
            "The shape of the keyboard: ansi (US, 101 or 102 keys), iso (international, with a key beside the left Shift) or jis (Japanese); Settings draws the keys of each input source with it.",
        ),
        Setting::new(
            "input-sources",
            ValueKind::List,
            "The keyboard layouts, first the one in use after logging in, as XKB names such as es, latam or us(intl); at most four. Empty follows the system.",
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
            "shortcuts-on",
            ValueKind::List,
            "The names of the desktop shortcuts that are off until turned on, and are turned on.",
        ),
        Setting::new(
            "app-shortcuts",
            ValueKind::Table,
            "Keys for menu commands, by app id (all for every app) and then by the exact title of the command, written as in shortcuts.",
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
        Setting::new(
            "text-substitutions",
            ValueKind::Table,
            "Text that is replaced as it is typed, by the text it replaces.",
        ),
        Setting::new(
            "show-keyboard-menu",
            ValueKind::Switch,
            "The menu bar shows the input source in use and a menu to change it.",
        ),
        Setting::new(
            "correct-spelling",
            ValueKind::Switch,
            "Misspelled words are corrected as they are typed.",
        ),
        Setting::new(
            "capitalize-words",
            ValueKind::Switch,
            "The first word of a sentence starts with a capital letter.",
        ),
        Setting::new(
            "predictive-text",
            ValueKind::Switch,
            "The rest of a word or a phrase is offered as you type.",
        ),
        Setting::new(
            "suggested-replies",
            ValueKind::Switch,
            "Short replies are offered in conversations.",
        ),
        Setting::new(
            "double-space-period",
            ValueKind::Switch,
            "Two spaces in a row write a period and a space.",
        ),
        Setting::new(
            "spelling",
            ValueKind::Text,
            "The language spelling is checked in, as a language code such as es or en_GB; empty follows the language of the text.",
        ),
        Setting::new(
            "smart-quotes",
            ValueKind::Switch,
            "Straight quotes and double hyphens become typographic quotes and dashes.",
        ),
        Setting::new(
            "double-quotes",
            ValueKind::Choice(DOUBLE_QUOTES),
            "The double quotes smart quotes write, around abc.",
        ),
        Setting::new(
            "single-quotes",
            ValueKind::Choice(SINGLE_QUOTES),
            "The single quotes smart quotes write, around abc.",
        ),
        Setting::new(
            "dictation",
            ValueKind::Switch,
            "Dictation writes what you say wherever you can type.",
        ),
        Setting::new(
            "dictation-languages",
            ValueKind::List,
            "The languages dictation listens for, as locales such as es_MX; empty, or several, tell the language from the voice.",
        ),
        Setting::new(
            "dictation-microphone",
            ValueKind::Text,
            "The PipeWire or PulseAudio source dictation listens to; empty uses the one in use.",
        ),
        Setting::new(
            "dictation-shortcut",
            ValueKind::Choice(DICTATION_SHORTCUTS),
            "The keys that start dictation.",
        ),
        Setting::new(
            "dictation-punctuation",
            ValueKind::Switch,
            "Dictation writes commas, periods and question marks by itself.",
        ),
        Setting::new(
            "dictation-offer",
            ValueKind::Switch,
            "While Dictation is off, its shortcut asks whether to turn it on.",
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
            globe: ModifierKey::Globe,
            keyboard_modifier_keys: BTreeMap::new(),
            press_globe_key: GlobeKeyAction::default(),
            keyboard_navigation: true,
            keyboard_access: true,
            adjust_backlight_in_low_light: true,
            turn_backlight_off_after: 0,
            touch_bar_shows: TOUCH_BAR_SHOWS[0].to_owned(),
            keyboard_type: KeyboardType::default(),
            input_sources: Vec::new(),
            shortcuts: BTreeMap::new(),
            shortcuts_off: Vec::new(),
            shortcuts_on: Vec::new(),
            app_shortcuts: BTreeMap::new(),
            standard_function_keys: false,
            key_labels: KeyLabels::default(),
            text_substitutions: BTreeMap::new(),
            show_keyboard_menu: false,
            correct_spelling: true,
            capitalize_words: true,
            predictive_text: true,
            suggested_replies: true,
            double_space_period: true,
            spelling: String::new(),
            smart_quotes: true,
            double_quotes: DOUBLE_QUOTES[0].to_owned(),
            single_quotes: SINGLE_QUOTES[0].to_owned(),
            dictation: false,
            dictation_languages: Vec::new(),
            dictation_microphone: String::new(),
            dictation_shortcut: DICTATION_SHORTCUTS[1].to_owned(),
            dictation_punctuation: true,
            dictation_offer: true,
        }
    }
}

impl Keyboard {
    pub fn load() -> Keyboard {
        crate::load(DOMAIN)
    }

    pub fn modifiers_of(&self, keyboard: Option<&str>) -> [ModifierKey; 5] {
        let global = [
            self.caps_lock,
            self.control,
            self.option,
            self.command,
            self.globe,
        ];
        let own = keyboard.and_then(|id| self.keyboard_modifier_keys.get(id));
        std::array::from_fn(|index| {
            own.and_then(|own| own.get(MODIFIER_KEYS[index]))
                .copied()
                .unwrap_or(global[index])
        })
    }

    pub fn store_keyboard_navigation(on: bool) -> io::Result<()> {
        crate::store(DOMAIN, "keyboard-navigation", on)
    }

    pub fn store_keyboard_access(on: bool) -> io::Result<()> {
        crate::store(DOMAIN, "keyboard-access", on)
    }

    pub fn store_modifier_key(
        keyboard: Option<&str>,
        key: &str,
        action: ModifierKey,
    ) -> io::Result<()> {
        let action = toml::Value::try_from(action).map_err(io::Error::other)?;
        match keyboard {
            Some(id) => crate::store_at(DOMAIN, &[KEYBOARD_MODIFIER_KEYS, id, key], action),
            None => crate::store(DOMAIN, key, action),
        }
    }

    pub fn restore_modifier_keys(keyboard: Option<&str>) -> io::Result<()> {
        crate::edit(DOMAIN, |table| match keyboard {
            Some(id) => {
                let defaults = MODIFIER_KEYS
                    .iter()
                    .zip(Keyboard::default().modifiers_of(None))
                    .filter_map(|(key, action)| {
                        Some(((*key).to_owned(), toml::Value::try_from(action).ok()?))
                    });
                crate::set(
                    table,
                    &[KEYBOARD_MODIFIER_KEYS, id],
                    toml::Table::from_iter(defaults).into(),
                );
            }
            None => MODIFIER_KEYS.iter().for_each(|key| {
                table.remove(*key);
            }),
        })
    }

    pub fn shows_mac_keys(&self, apple_keyboard: bool) -> bool {
        match self.key_labels {
            KeyLabels::Automatic => apple_keyboard,
            KeyLabels::Mac => true,
            KeyLabels::Generic => false,
        }
    }
}

pub(crate) const DOMAIN: &str = "keyboard";
const KEYBOARD_MODIFIER_KEYS: &str = "keyboard-modifier-keys";
const INPUT_DEVICES: &str = "/proc/bus/input/devices";
const FUNCTION_KEY_MODE: &str = "/sys/module/hid_apple/parameters/fnmode";
const KEYS_OF_A_KEYBOARD: u64 = 0xFFFF_FFFE;
const APPLE_OVER_BLUETOOTH: &str = "004c";
const APPLE_OVER_USB: &str = "05ac";
const BLUETOOTH: &str = "0005";

pub fn input_devices() -> String {
    std::fs::read_to_string(INPUT_DEVICES).unwrap_or_default()
}

struct Listed<'a> {
    bus: &'a str,
    vendor: &'a str,
    product: &'a str,
    name: &'a str,
}

impl Listed<'_> {
    fn apple(&self) -> bool {
        self.vendor == APPLE_OVER_BLUETOOTH
            || self.vendor == APPLE_OVER_USB && self.bus == BLUETOOTH
            || self.name.starts_with("Apple")
    }

    fn id(&self) -> Option<String> {
        (!self.vendor.is_empty() && !self.product.is_empty())
            .then(|| format!("{}:{}", self.vendor, self.product))
    }
}

fn listed_keyboards<'a>(
    devices: &'a str,
    handler: Option<&'a str>,
) -> impl Iterator<Item = Listed<'a>> {
    devices.split("\n\n").filter_map(move |device| {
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
        Some(Listed {
            bus: id("Bus=").unwrap_or_default(),
            vendor: id("Vendor=")?,
            product: id("Product=").unwrap_or_default(),
            name: field("N: Name=\"")
                .unwrap_or_default()
                .trim_end_matches('"'),
        })
    })
}

pub fn apple_keyboard(devices: &str, handler: Option<&str>) -> Option<bool> {
    listed_keyboards(devices, handler)
        .map(|keyboard| keyboard.apple())
        .reduce(|any, apple| any || apple)
}

pub fn keyboard_id(vendor: u32, product: u32) -> String {
    format!("{vendor:04x}:{product:04x}")
}

pub fn connected_keyboards(devices: &str) -> Vec<(String, String)> {
    let mut keyboards: Vec<(String, String)> = Vec::new();
    for keyboard in listed_keyboards(devices, None) {
        if let Some(id) = keyboard.id()
            && keyboards.iter().all(|(known, _)| *known != id)
        {
            keyboards.push((id, keyboard.name.to_owned()));
        }
    }
    keyboards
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
    fn each_keyboard_is_listed_once_by_vendor_and_product_with_its_name() {
        let devices = [POWER_BUTTON, PC, MAGIC, MAGIC_MOUSE, MAGIC].join("\n");
        let named = |id: &str, name: &str| (id.to_owned(), name.to_owned());
        assert_eq!(
            connected_keyboards(&devices),
            [
                named("0001:0001", "AT Translated Set 2 keyboard"),
                named("004c:0267", "Teclado de Ana"),
            ]
        );
        assert_eq!(keyboard_id(0x5ac, 0x24f), "05ac:024f");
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
    fn one_bad_entry_leaves_the_other_replacements_and_keys() {
        let stored = "[text-substitutions]\nomw = \"On my way!\"\nbad = 3\n[keyboard-modifier-keys.\"004c:0267\"]\ncaps-lock-key = \"escape\"\n[keyboard-modifier-keys.\"0001:0001\"]\ncaps-lock-key = 3";
        let keyboard: Keyboard = toml::from_str(stored).unwrap();
        assert_eq!(keyboard.text_substitutions.len(), 1);
        assert_eq!(
            keyboard.modifiers_of(Some("004c:0267"))[0],
            ModifierKey::Escape
        );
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
