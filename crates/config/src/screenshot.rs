use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Screenshot {
    pub location: String,
    pub timer: u8,
    pub floating_thumbnail: bool,
    pub remember_selection: bool,
    pub show_pointer: bool,
    pub microphone: bool,
    pub mode: String,
    pub selection: Option<[i32; 4]>,
}

impl Screenshot {
    pub const DOMAIN: &str = "screenshot";
    pub const DESKTOP: &str = "desktop";
    pub const DOCUMENTS: &str = "documents";
    pub const CLIPBOARD: &str = "clipboard";
    pub const TIMERS: [u8; 3] = [0, 5, 10];
    pub const MODES: [&str; 6] = [
        "screen",
        "window",
        "portion",
        "record-screen",
        "record-window",
        "record-portion",
    ];

    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "location",
            ValueKind::Choice(&[Self::DESKTOP, Self::DOCUMENTS, Self::CLIPBOARD]),
            "Where screenshots and screen recordings are saved: desktop, documents or clipboard (screenshots only). A folder chosen in the Screenshot toolbar is kept as its absolute path, which a tool cannot set.",
        ),
        Setting::new(
            "timer",
            ValueKind::Integer(0, 10),
            "Seconds the Screenshot toolbar waits before it captures or starts to record: 0, 5 or 10.",
        ),
        Setting::new(
            "floating-thumbnail",
            ValueKind::Switch,
            "A thumbnail of each screenshot and recording floats at the corner of the screen for a few seconds.",
        ),
        Setting::new(
            "remember-selection",
            ValueKind::Switch,
            "The Screenshot toolbar starts with the portion of the screen selected last time.",
        ),
        Setting::new(
            "show-pointer",
            ValueKind::Switch,
            "Screenshots and screen recordings show the pointer.",
        ),
        Setting::new(
            "microphone",
            ValueKind::Switch,
            "Screen recordings record the selected sound input; the Screenshot toolbar changes it.",
        )
        .read_only(),
        Setting::new(
            "mode",
            ValueKind::Choice(&Self::MODES),
            "What the Screenshot toolbar did last time, which it starts with; the toolbar changes it.",
        )
        .read_only(),
        Setting::new(
            "selection",
            ValueKind::List,
            "The portion of the screen selected last time, as [x, y, width, height] in points; the Screenshot toolbar changes it.",
        )
        .read_only(),
    ];

    pub fn load() -> Screenshot {
        crate::load(Self::DOMAIN)
    }

    pub fn copies(&self) -> bool {
        self.location == Self::CLIPBOARD
    }
}

impl Default for Screenshot {
    fn default() -> Screenshot {
        Screenshot {
            location: Self::DESKTOP.to_owned(),
            timer: 0,
            floating_thumbnail: true,
            remember_selection: true,
            show_pointer: false,
            microphone: false,
            mode: Self::MODES[0].to_owned(),
            selection: None,
        }
    }
}
