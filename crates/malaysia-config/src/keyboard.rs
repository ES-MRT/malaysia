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
}

pub const INPUT_SOURCES: usize = 4;

pub fn input_source_parts(source: &str) -> (&str, &str) {
    match source.split_once('(') {
        Some((layout, variant)) => (layout, variant.trim_end_matches(')')),
        None => (source, ""),
    }
}
