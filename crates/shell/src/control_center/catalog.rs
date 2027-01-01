use config::ModuleSize::{self, Large, Medium, Small, Wide};

use crate::localize::tr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Category {
    NowPlaying,
    Shortcuts,
    LockScreen,
    FastUser,
    ScreenCapture,
    Home,
    Connectivity,
    Focus,
    DesktopFushi,
    Energy,
    Notes,
    VoiceMemos,
    DisplayBrightness,
    Clock,
    Sounds,
    Utilities,
    Accessibility,
}

impl Category {
    pub(super) const ALL: [Category; 17] = [
        Category::NowPlaying,
        Category::Shortcuts,
        Category::LockScreen,
        Category::FastUser,
        Category::ScreenCapture,
        Category::Home,
        Category::Connectivity,
        Category::Focus,
        Category::DesktopFushi,
        Category::Energy,
        Category::Notes,
        Category::VoiceMemos,
        Category::DisplayBrightness,
        Category::Clock,
        Category::Sounds,
        Category::Utilities,
        Category::Accessibility,
    ];

    pub(super) fn title(self) -> &'static str {
        match self {
            Category::NowPlaying => tr!("cc-category-now-playing"),
            Category::Shortcuts => tr!("cc-category-shortcuts"),
            Category::LockScreen => tr!("cc-category-lock-screen"),
            Category::FastUser => tr!("cc-category-fast-user"),
            Category::ScreenCapture => tr!("cc-category-screen-capture"),
            Category::Home => tr!("cc-category-home"),
            Category::Connectivity => tr!("cc-category-connectivity"),
            Category::Focus => tr!("cc-category-focus"),
            Category::DesktopFushi => tr!("cc-category-desktop-fushi"),
            Category::Energy => tr!("cc-category-energy"),
            Category::Notes => tr!("cc-category-notes"),
            Category::VoiceMemos => tr!("cc-category-voice-memos"),
            Category::DisplayBrightness => tr!("cc-category-display-brightness"),
            Category::Clock => tr!("cc-category-clock"),
            Category::Sounds => tr!("cc-category-sounds"),
            Category::Utilities => tr!("cc-category-utilities"),
            Category::Accessibility => tr!("cc-category-accessibility"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Control {
    NowPlaying,
    OpenApp,
    LockScreen,
    FastUserSwitching,
    Screenshot,
    ScreenRecording,
    Home,
    Wifi,
    Bluetooth,
    AirDrop,
    ScreenMirroring,
    Vpn,
    Focus,
    StageManager,
    DockHiding,
    Tiling,
    LowPowerMode,
    Battery,
    QuickNote,
    VoiceMemo,
    Display,
    DarkMode,
    NightShift,
    KeyboardBrightness,
    Timer,
    Stopwatch,
    Alarm,
    Sound,
    MusicRecognition,
    Calculator,
    Camera,
    AccessibilityShortcuts,
    Hearing,
    TextSize,
    SpokenCommands,
}

pub(super) struct Entry {
    pub(super) control: Control,
    pub(super) id: &'static str,
    pub(super) category: Category,
    pub(super) sizes: &'static [ModuleSize],
}

const TOGGLE: &[ModuleSize] = &[Small, Medium, Large];
const BUTTON: &[ModuleSize] = &[Small, Medium];
const SLIDER: &[ModuleSize] = &[Small, Medium, Wide];

pub(super) const CATALOG: [Entry; 35] = [
    entry(
        Control::NowPlaying,
        "now-playing",
        Category::NowPlaying,
        &[Large, Medium],
    ),
    entry(Control::OpenApp, "open-app", Category::Shortcuts, BUTTON),
    entry(
        Control::LockScreen,
        "lock-screen",
        Category::LockScreen,
        BUTTON,
    ),
    entry(
        Control::FastUserSwitching,
        "fast-user-switching",
        Category::FastUser,
        BUTTON,
    ),
    entry(
        Control::Screenshot,
        "screenshot",
        Category::ScreenCapture,
        BUTTON,
    ),
    entry(
        Control::ScreenRecording,
        "screen-recording",
        Category::ScreenCapture,
        BUTTON,
    ),
    entry(Control::Home, "home", Category::Home, TOGGLE),
    entry(Control::Wifi, "wifi", Category::Connectivity, TOGGLE),
    entry(
        Control::Bluetooth,
        "bluetooth",
        Category::Connectivity,
        TOGGLE,
    ),
    entry(Control::AirDrop, "airdrop", Category::Connectivity, TOGGLE),
    entry(
        Control::ScreenMirroring,
        "screen-mirroring",
        Category::Connectivity,
        BUTTON,
    ),
    entry(Control::Vpn, "vpn", Category::Connectivity, TOGGLE),
    entry(Control::Focus, "focus", Category::Focus, TOGGLE),
    entry(
        Control::StageManager,
        "stage-manager",
        Category::DesktopFushi,
        BUTTON,
    ),
    entry(
        Control::DockHiding,
        "dock-hiding",
        Category::DesktopFushi,
        BUTTON,
    ),
    entry(Control::Tiling, "tiling", Category::DesktopFushi, TOGGLE),
    entry(
        Control::LowPowerMode,
        "low-power-mode",
        Category::Energy,
        TOGGLE,
    ),
    entry(Control::Battery, "battery", Category::Energy, TOGGLE),
    entry(Control::QuickNote, "quick-note", Category::Notes, BUTTON),
    entry(
        Control::VoiceMemo,
        "voice-memo",
        Category::VoiceMemos,
        BUTTON,
    ),
    entry(
        Control::Display,
        "display",
        Category::DisplayBrightness,
        SLIDER,
    ),
    entry(
        Control::DarkMode,
        "dark-mode",
        Category::DisplayBrightness,
        TOGGLE,
    ),
    entry(
        Control::NightShift,
        "night-shift",
        Category::DisplayBrightness,
        TOGGLE,
    ),
    entry(
        Control::KeyboardBrightness,
        "keyboard-brightness",
        Category::DisplayBrightness,
        SLIDER,
    ),
    entry(Control::Timer, "timer", Category::Clock, &[Medium]),
    entry(Control::Stopwatch, "stopwatch", Category::Clock, BUTTON),
    entry(Control::Alarm, "alarm", Category::Clock, BUTTON),
    entry(Control::Sound, "sound", Category::Sounds, SLIDER),
    entry(
        Control::MusicRecognition,
        "music-recognition",
        Category::Sounds,
        BUTTON,
    ),
    entry(
        Control::Calculator,
        "calculator",
        Category::Utilities,
        BUTTON,
    ),
    entry(Control::Camera, "camera", Category::Utilities, BUTTON),
    entry(
        Control::AccessibilityShortcuts,
        "accessibility-shortcuts",
        Category::Accessibility,
        BUTTON,
    ),
    entry(Control::Hearing, "hearing", Category::Accessibility, BUTTON),
    entry(
        Control::TextSize,
        "text-size",
        Category::Accessibility,
        SLIDER,
    ),
    entry(
        Control::SpokenCommands,
        "voice-control",
        Category::Accessibility,
        TOGGLE,
    ),
];

const fn entry(
    control: Control,
    id: &'static str,
    category: Category,
    sizes: &'static [ModuleSize],
) -> Entry {
    Entry {
        control,
        id,
        category,
        sizes,
    }
}

impl Control {
    pub(super) fn entry(self) -> &'static Entry {
        CATALOG
            .iter()
            .find(|entry| entry.control == self)
            .expect("every control is in the catalog")
    }

    pub(super) fn from_id(id: &str) -> Option<Control> {
        CATALOG
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| entry.control)
    }

    pub(super) fn title(self) -> &'static str {
        match self {
            Control::NowPlaying => tr!("now-playing"),
            Control::OpenApp => tr!("cc-open-app"),
            Control::LockScreen => tr!("cc-lock-screen"),
            Control::FastUserSwitching => tr!("fast-user-switching"),
            Control::Screenshot => tr!("cc-screenshot"),
            Control::ScreenRecording => tr!("cc-screen-recording"),
            Control::Home => tr!("cc-home"),
            Control::Wifi => tr!("wifi"),
            Control::Bluetooth => tr!("bluetooth"),
            Control::AirDrop => tr!("cc-airdrop"),
            Control::ScreenMirroring => tr!("cc-screen-mirroring"),
            Control::Vpn => tr!("vpn"),
            Control::Focus => tr!("focus"),
            Control::StageManager => tr!("cc-stage-manager"),
            Control::DockHiding => tr!("cc-dock-hiding"),
            Control::Tiling => tr!("tiling"),
            Control::LowPowerMode => tr!("low-power-mode"),
            Control::Battery => tr!("battery"),
            Control::QuickNote => tr!("cc-quick-note"),
            Control::VoiceMemo => tr!("cc-voice-memo"),
            Control::Display => tr!("display"),
            Control::DarkMode => tr!("dark-mode"),
            Control::NightShift => tr!("cc-night-shift"),
            Control::KeyboardBrightness => tr!("keyboard-brightness"),
            Control::Timer => tr!("cc-timer"),
            Control::Stopwatch => tr!("cc-stopwatch"),
            Control::Alarm => tr!("cc-alarm"),
            Control::Sound => tr!("sound"),
            Control::MusicRecognition => tr!("cc-music-recognition"),
            Control::Calculator => tr!("cc-calculator"),
            Control::Camera => tr!("cc-camera"),
            Control::AccessibilityShortcuts => tr!("cc-accessibility-shortcuts"),
            Control::Hearing => tr!("cc-hearing"),
            Control::TextSize => tr!("cc-text-size"),
            Control::SpokenCommands => tr!("cc-voice-control"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gallery_lists_each_category_and_each_control_once() {
        for (index, category) in Category::ALL.iter().enumerate() {
            assert!(!Category::ALL[..index].contains(category));
        }
        for (index, entry) in CATALOG.iter().enumerate() {
            assert!(
                CATALOG[..index]
                    .iter()
                    .all(|seen| seen.control != entry.control && seen.id != entry.id),
                "{}",
                entry.id
            );
            assert!(Category::ALL.contains(&entry.category), "{}", entry.id);
        }
    }

    #[test]
    fn every_stored_default_module_names_a_catalog_control_in_a_size_it_offers() {
        for module in config::ControlCenter::default().modules {
            let control = Control::from_id(&module.control).expect(&module.control);
            assert!(
                control.entry().sizes.contains(&module.size),
                "{}",
                module.control
            );
        }
    }
}
