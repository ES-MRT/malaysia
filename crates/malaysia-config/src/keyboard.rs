use serde::Deserialize;

#[derive(Debug, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Keyboard {
    pub repeat_delay: u16,
    pub repeat_rate: u16,
}

impl Default for Keyboard {
    fn default() -> Keyboard {
        Keyboard {
            repeat_delay: 200,
            repeat_rate: 25,
        }
    }
}

impl Keyboard {
    pub fn load() -> Keyboard {
        ctappearance::load_domain("keyboard")
    }
}
