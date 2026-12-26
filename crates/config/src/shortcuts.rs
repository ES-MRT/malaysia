use std::collections::BTreeMap;
use std::{fmt, io};

use crate::Keyboard;

const DOMAIN: &str = "keyboard";
const ZOOM_KEYS: [(&str, &str); 3] = [
    ("toggle-zoom", "Alt+Super+8"),
    ("zoom-out", "Alt+Super+-"),
    ("zoom-in", "Alt+Super+="),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutGroup {
    Dock,
    MissionControl,
    Windows,
    Keyboard,
    Screenshots,
    Haibara,
    Accessibility,
    Apps,
}

impl ShortcutGroup {
    pub const ALL: [ShortcutGroup; 8] = [
        Self::Dock,
        Self::MissionControl,
        Self::Windows,
        Self::Keyboard,
        Self::Screenshots,
        Self::Haibara,
        Self::Accessibility,
        Self::Apps,
    ];

    pub fn restore_defaults(self) -> io::Result<()> {
        let kept = |id: &str| Shortcut::named(id).is_some_and(|shortcut| shortcut.group != self);
        store_changed(|changed, off| {
            changed.retain(|id, _| kept(id));
            off.retain(|id| kept(id));
        })
    }
}

fn store_changed(
    change: impl FnOnce(&mut BTreeMap<String, String>, &mut Vec<String>),
) -> io::Result<()> {
    let mut keyboard = Keyboard::load();
    change(&mut keyboard.shortcuts, &mut keyboard.shortcuts_off);
    crate::edit(DOMAIN, |table| {
        table.insert("shortcuts".to_owned(), keyboard.shortcuts.into());
        table.insert("shortcuts-off".to_owned(), keyboard.shortcuts_off.into());
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    ToggleDockHiding,
    ShowApps,
    MissionControl,
    AppWindows,
    ShowDesktop,
    PreviousSpace,
    NextSpace,
    NotificationCenter,
    DoNotDisturb,
    Minimize,
    Zoom,
    Fill,
    Center,
    RestoreSize,
    TileLeft,
    TileRight,
    TileTop,
    TileBottom,
    TileTopLeft,
    TileTopRight,
    TileBottomLeft,
    TileBottomRight,
    TileLeftRight,
    TileRightLeft,
    TileTopBottom,
    TileBottomTop,
    TileQuarters,
    FullScreen,
    SplitLeft,
    SplitRight,
    FocusDock,
    NextWindow,
    SwitchApps,
    SaveScreen,
    CopyScreen,
    SaveSelection,
    CopySelection,
    SaveWindow,
    CopyWindow,
    CaptureTool,
    SaveReplay,
    Search,
    AccessibilityShortcuts,
    ToggleScreenZoom,
    ScreenZoomOut,
    ScreenZoomIn,
    Help,
    HideApp,
    HideOthers,
    QuitApp,
    ForceQuit,
    LockScreen,
    LogOut,
    LogOutNow,
    BrightnessDown,
    BrightnessUp,
    KeyboardBrightnessDown,
    KeyboardBrightnessUp,
    PreviousTrack,
    PlayPause,
    NextTrack,
    Mute,
    VolumeDown,
    VolumeUp,
    Sleep,
}

impl Action {
    pub fn goes_back_with_shift(self) -> bool {
        matches!(self, Action::SwitchApps | Action::NextWindow)
    }

    pub fn works_while_locked(self) -> bool {
        matches!(
            self,
            Action::BrightnessDown
                | Action::BrightnessUp
                | Action::KeyboardBrightnessDown
                | Action::KeyboardBrightnessUp
                | Action::PreviousTrack
                | Action::PlayPause
                | Action::NextTrack
                | Action::Mute
                | Action::VolumeDown
                | Action::VolumeUp
                | Action::Sleep
                | Action::ToggleScreenZoom
                | Action::ScreenZoomOut
                | Action::ScreenZoomIn
        )
    }
}

#[derive(Debug, PartialEq)]
pub struct Shortcut {
    pub action: Action,
    pub id: &'static str,
    pub group: ShortcutGroup,
    pub keys: &'static str,
}

const fn shortcut(
    action: Action,
    id: &'static str,
    group: ShortcutGroup,
    keys: &'static str,
) -> Shortcut {
    Shortcut {
        action,
        id,
        group,
        keys,
    }
}

pub const SHORTCUTS: [Shortcut; 52] = {
    use Action::*;
    use ShortcutGroup::{Accessibility, Apps, Dock, Haibara, Keyboard, Screenshots, Windows};
    const SPACES: ShortcutGroup = ShortcutGroup::MissionControl;
    [
        shortcut(ToggleDockHiding, "toggle-dock-hiding", Dock, "Alt+Super+d"),
        shortcut(ShowApps, "show-apps", Dock, ""),
        shortcut(MissionControl, "mission-control", SPACES, "Control+Up"),
        shortcut(AppWindows, "app-windows", SPACES, "Control+Down"),
        shortcut(ShowDesktop, "show-desktop", SPACES, "Super+F11"),
        shortcut(PreviousSpace, "previous-space", SPACES, "Control+Left"),
        shortcut(NextSpace, "next-space", SPACES, "Control+Right"),
        shortcut(NotificationCenter, "notification-center", SPACES, ""),
        shortcut(DoNotDisturb, "do-not-disturb", SPACES, ""),
        shortcut(Minimize, "minimize", Windows, "Super+m"),
        shortcut(Zoom, "zoom", Windows, ""),
        shortcut(Fill, "fill", Windows, "Control+Super+f"),
        shortcut(Center, "center", Windows, "Control+Super+c"),
        shortcut(RestoreSize, "restore-size", Windows, "Control+Super+r"),
        shortcut(TileLeft, "tile-left", Windows, "Control+Super+Left"),
        shortcut(TileRight, "tile-right", Windows, "Control+Super+Right"),
        shortcut(TileTop, "tile-top", Windows, "Control+Super+Up"),
        shortcut(TileBottom, "tile-bottom", Windows, "Control+Super+Down"),
        shortcut(TileTopLeft, "tile-top-left", Windows, ""),
        shortcut(TileTopRight, "tile-top-right", Windows, ""),
        shortcut(TileBottomLeft, "tile-bottom-left", Windows, ""),
        shortcut(TileBottomRight, "tile-bottom-right", Windows, ""),
        shortcut(
            TileLeftRight,
            "tile-left-right",
            Windows,
            "Control+Shift+Super+Left",
        ),
        shortcut(
            TileRightLeft,
            "tile-right-left",
            Windows,
            "Control+Shift+Super+Right",
        ),
        shortcut(
            TileTopBottom,
            "tile-top-bottom",
            Windows,
            "Control+Shift+Super+Up",
        ),
        shortcut(
            TileBottomTop,
            "tile-bottom-top",
            Windows,
            "Control+Shift+Super+Down",
        ),
        shortcut(TileQuarters, "tile-quarters", Windows, ""),
        shortcut(FullScreen, "full-screen", Windows, "Control+Alt+f"),
        shortcut(SplitLeft, "split-left", Windows, "Control+Alt+Left"),
        shortcut(SplitRight, "split-right", Windows, "Control+Alt+Right"),
        shortcut(FocusDock, "focus-dock", Keyboard, "Control+F3"),
        shortcut(NextWindow, "next-window", Keyboard, "Super+`"),
        shortcut(SwitchApps, "switch-apps", Keyboard, "Super+Tab"),
        shortcut(SaveScreen, "save-screen", Screenshots, "Shift+Super+3"),
        shortcut(
            CopyScreen,
            "copy-screen",
            Screenshots,
            "Control+Shift+Super+3",
        ),
        shortcut(
            SaveSelection,
            "save-selection",
            Screenshots,
            "Shift+Super+4",
        ),
        shortcut(
            CopySelection,
            "copy-selection",
            Screenshots,
            "Control+Shift+Super+4",
        ),
        shortcut(CaptureTool, "capture-tool", Screenshots, "Shift+Super+5"),
        shortcut(SaveReplay, "save-replay", Screenshots, "Shift+Super+6"),
        shortcut(Search, "search", Haibara, "Super+space"),
        shortcut(
            AccessibilityShortcuts,
            "accessibility-shortcuts",
            Accessibility,
            "Alt+Super+F5",
        ),
        shortcut(ToggleScreenZoom, "toggle-zoom", Accessibility, ""),
        shortcut(ScreenZoomOut, "zoom-out", Accessibility, ""),
        shortcut(ScreenZoomIn, "zoom-in", Accessibility, ""),
        shortcut(Help, "help", Apps, "Shift+Super+?"),
        shortcut(HideApp, "hide-app", Apps, "Super+h"),
        shortcut(HideOthers, "hide-others", Apps, "Alt+Super+h"),
        shortcut(QuitApp, "quit-app", Apps, "Super+q"),
        shortcut(ForceQuit, "force-quit", Apps, "Alt+Super+Escape"),
        shortcut(LockScreen, "lock-screen", Apps, "Control+Super+q"),
        shortcut(LogOut, "log-out", Apps, "Shift+Super+q"),
        shortcut(LogOutNow, "log-out-now", Apps, "Alt+Shift+Super+q"),
    ]
};

pub const SPECIAL_KEYS: [(&str, Action); 22] = {
    use Action::*;
    [
        ("XF86LaunchA", MissionControl),
        ("Control+XF86LaunchA", AppWindows),
        ("Alt+XF86LaunchA", ShowDesktop),
        ("XF86Search", Search),
        ("XF86LaunchB", Search),
        ("XF86MonBrightnessDown", BrightnessDown),
        ("XF86MonBrightnessUp", BrightnessUp),
        ("XF86KbdBrightnessDown", KeyboardBrightnessDown),
        ("XF86KbdBrightnessUp", KeyboardBrightnessUp),
        ("XF86AudioPrev", PreviousTrack),
        ("XF86AudioPlay", PlayPause),
        ("XF86AudioPause", PlayPause),
        ("XF86AudioNext", NextTrack),
        ("XF86AudioMute", Mute),
        ("XF86AudioLowerVolume", VolumeDown),
        ("XF86AudioRaiseVolume", VolumeUp),
        ("XF86Sleep", Sleep),
        ("Print", CaptureTool),
        ("Shift+Print", SaveScreen),
        ("Control+Shift+Print", CopyScreen),
        ("Alt+Print", SaveWindow),
        ("Control+Alt+Print", CopyWindow),
    ]
};

const MODIFIER_NAMES: [&[&str]; 4] = [
    &["control", "ctrl", "primary"],
    &["alt", "option", "opt", "mod1"],
    &["shift"],
    &["super", "meta", "cmd", "command"],
];
const MODIFIERS: [&str; 4] = ["Control", "Alt", "Shift", "Super"];
const POSITIONAL_KEYS: [&str; 11] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "`"];
const NAMED_KEYS: [(&str, &str); 14] = [
    ("ArrowLeft", "Left"),
    ("ArrowRight", "Right"),
    ("ArrowUp", "Up"),
    ("ArrowDown", "Down"),
    ("Enter", "Return"),
    ("Backspace", "BackSpace"),
    ("Delete", "Delete"),
    ("Escape", "Escape"),
    ("Tab", "Tab"),
    ("Home", "Home"),
    ("End", "End"),
    ("PageUp", "Page_Up"),
    ("PageDown", "Page_Down"),
    ("PrintScreen", "Print"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub control: bool,
    pub option: bool,
    pub shift: bool,
    pub command: bool,
}

impl Held {
    fn flags(self) -> [bool; 4] {
        [self.control, self.option, self.shift, self.command]
    }

    fn any_but_shift(self) -> bool {
        self.control || self.option || self.command
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Chord<'a> {
    pub held: Held,
    pub key: &'a str,
}

impl PartialEq for Chord<'_> {
    fn eq(&self, other: &Chord) -> bool {
        self.held == other.held && self.key.to_lowercase() == other.key.to_lowercase()
    }
}

impl fmt::Display for Chord<'_> {
    fn fmt(&self, text: &mut fmt::Formatter) -> fmt::Result {
        for (name, held) in MODIFIERS.iter().zip(self.held.flags()) {
            if held {
                write!(text, "{name}+")?;
            }
        }
        text.write_str(self.key)
    }
}

impl<'a> Chord<'a> {
    pub fn parse(keys: &'a str) -> Option<Chord<'a>> {
        let mut held = [false; 4];
        let mut key = None;
        for token in keys.split('+').map(str::trim) {
            let modifier = MODIFIER_NAMES
                .iter()
                .position(|names| names.iter().any(|name| name.eq_ignore_ascii_case(token)));
            match modifier {
                Some(modifier) => held[modifier] = true,
                None if !token.is_empty() => key = Some(token),
                None => {}
            }
        }
        let [control, option, shift, command] = held;
        Some(Chord {
            held: Held {
                control,
                option,
                shift,
                command,
            },
            key: key?,
        })
    }

    pub fn position(&self) -> Option<usize> {
        POSITIONAL_KEYS.iter().position(|key| *key == self.key)
    }

    fn is_a_shortcut(&self) -> bool {
        function_key(self.key) || self.key == "Print" || self.held.any_but_shift()
    }

    fn with_shift(self) -> Chord<'a> {
        Chord {
            held: Held {
                shift: true,
                ..self.held
            },
            ..self
        }
    }
}

fn function_key(name: &str) -> bool {
    name.strip_prefix('F')
        .is_some_and(|number| number.parse::<u8>().is_ok())
}

pub fn pressed_keys(held: Held, key: &str, code: &str) -> Option<String> {
    let digit = code.strip_prefix("Digit").filter(|digit| digit.len() == 1);
    let mut characters = key.chars();
    let key = match (digit, characters.next(), characters.next()) {
        (Some(digit), ..) => digit.to_owned(),
        _ if code == "Backquote" => "`".to_owned(),
        (_, Some(' '), None) => "space".to_owned(),
        (_, Some('+'), None) => "plus".to_owned(),
        (_, Some(character), None) => character.to_lowercase().collect(),
        _ if function_key(key) => key.to_owned(),
        _ => NAMED_KEYS
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, keysym)| (*keysym).to_owned())?,
    };
    let chord = Chord { held, key: &key };
    chord.is_a_shortcut().then(|| chord.to_string())
}

impl Shortcut {
    pub fn named(id: &str) -> Option<&'static Shortcut> {
        SHORTCUTS.iter().find(|shortcut| shortcut.id == id)
    }

    pub fn keys<'a>(&self, keyboard: &'a Keyboard) -> &'a str {
        keyboard
            .shortcuts
            .get(self.id)
            .map_or(self.keys, String::as_str)
    }

    pub fn on(&self, keyboard: &Keyboard) -> bool {
        !keyboard.shortcuts_off.iter().any(|id| id == self.id) && self.has_chord(keyboard)
    }

    fn has_chord(&self, keyboard: &Keyboard) -> bool {
        Chord::parse(self.keys(keyboard)).is_some_and(|chord| chord.is_a_shortcut())
    }

    pub fn store_keys(&self, keys: &str) -> io::Result<()> {
        store_changed(|changed, _| {
            if keys == self.keys {
                changed.remove(self.id);
            } else {
                changed.insert(self.id.to_owned(), keys.to_owned());
            }
        })
    }

    pub fn store_on(&self, on: bool) -> io::Result<()> {
        if on && !self.has_chord(&Keyboard::load()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "it has no keys yet",
            ));
        }
        store_changed(|_, off| {
            off.retain(|id| id != self.id);
            if !on {
                off.push(self.id.to_owned());
            }
        })
    }

    fn chords<'a>(&self, keyboard: &'a Keyboard) -> impl Iterator<Item = Chord<'a>> {
        let chord = Chord::parse(self.keys(keyboard)).filter(|_| self.on(keyboard));
        let back = chord
            .filter(|chord| self.action.goes_back_with_shift() && !chord.held.shift)
            .map(Chord::with_shift);
        chord.into_iter().chain(back)
    }
}

impl Keyboard {
    pub fn zoom_shortcuts(&self) -> impl Iterator<Item = &'static Shortcut> {
        ZOOM_KEYS.iter().filter_map(|(id, _)| Shortcut::named(id))
    }

    pub fn store_zoom_shortcuts(on: bool) -> io::Result<()> {
        store_changed(|changed, off| {
            for (id, keys) in ZOOM_KEYS {
                off.retain(|other| other != id);
                if on {
                    changed.entry(id.to_owned()).or_insert(keys.to_owned());
                } else {
                    off.push(id.to_owned());
                }
            }
        })
    }

    pub fn keys_of(&self, action: Action) -> Option<&str> {
        SHORTCUTS
            .iter()
            .find(|shortcut| shortcut.action == action && shortcut.on(self))
            .map(|shortcut| shortcut.keys(self))
    }

    pub fn bound(&self) -> impl Iterator<Item = (Chord<'_>, Action)> {
        let chosen = SHORTCUTS
            .iter()
            .filter(|shortcut| shortcut.on(self))
            .filter_map(|shortcut| Some((Chord::parse(shortcut.keys(self))?, shortcut.action)));
        let special = SPECIAL_KEYS
            .iter()
            .filter_map(|(keys, action)| Some((Chord::parse(keys)?, *action)));
        chosen.chain(special)
    }

    pub fn conflicting_shortcuts(&self) -> Vec<&'static str> {
        let taken_twice = |shortcut: &Shortcut| {
            SHORTCUTS.iter().any(|other| {
                other.id != shortcut.id
                    && other
                        .chords(self)
                        .any(|chord| shortcut.chords(self).any(|own| own == chord))
            })
        };
        SHORTCUTS
            .iter()
            .filter(|shortcut| taken_twice(shortcut))
            .map(|shortcut| shortcut.id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMAND: Held = Held {
        control: false,
        option: false,
        shift: false,
        command: true,
    };

    #[test]
    fn every_default_is_a_chord_or_empty_and_no_two_defaults_share_one() {
        for shortcut in &SHORTCUTS {
            assert!(
                shortcut.keys.is_empty() || Chord::parse(shortcut.keys).is_some(),
                "{}",
                shortcut.id
            );
            assert_eq!(Shortcut::named(shortcut.id), Some(shortcut));
        }
        for (keys, _) in SPECIAL_KEYS {
            assert!(Chord::parse(keys).is_some(), "{keys}");
        }
        assert_eq!(Keyboard::default().conflicting_shortcuts(), [""; 0]);
    }

    #[test]
    fn a_chord_reads_any_modifier_name_in_any_order_and_writes_them_in_one() {
        let chord = Chord::parse("cmd+Shift+ctrl+Q").unwrap();
        assert_eq!(chord.to_string(), "Control+Shift+Super+Q");
        assert_eq!(chord, Chord::parse("Control+Shift+Super+q").unwrap());
        assert_ne!(chord, Chord::parse("Control+Super+q").unwrap());
        assert_eq!(Chord::parse("Super+plus").unwrap().key, "plus");
        assert_eq!(Chord::parse("Shift+Super"), None);
        assert_eq!(Chord::parse("Super+3").unwrap().position(), Some(2));
        assert_eq!(Chord::parse("Super+q").unwrap().position(), None);
    }

    #[test]
    fn a_changed_shortcut_replaces_its_default_and_one_turned_off_binds_nothing() {
        let mut keyboard = Keyboard::default();
        assert_eq!(keyboard.keys_of(Action::MissionControl), Some("Control+Up"));
        assert_eq!(keyboard.keys_of(Action::DoNotDisturb), None);
        keyboard
            .shortcuts
            .insert("mission-control".into(), "Super+F9".into());
        keyboard.shortcuts_off.push("minimize".into());
        assert_eq!(keyboard.keys_of(Action::MissionControl), Some("Super+F9"));
        assert_eq!(keyboard.keys_of(Action::Minimize), None);
        let bound: Vec<_> = keyboard.bound().map(|(_, action)| action).collect();
        assert!(bound.contains(&Action::MissionControl));
        assert!(!bound.contains(&Action::Minimize));
        assert!(bound.contains(&Action::VolumeUp));
    }

    #[test]
    fn a_stored_key_without_a_modifier_binds_nothing_unless_it_is_a_function_key_or_print() {
        let mut keyboard = Keyboard::default();
        for typed in ["e", "space", "Return", "Shift+a"] {
            keyboard.shortcuts.insert("minimize".into(), typed.into());
            assert_eq!(keyboard.keys_of(Action::Minimize), None, "{typed}");
            assert!(
                keyboard
                    .bound()
                    .all(|(_, action)| action != Action::Minimize)
            );
        }
        for alone in ["F9", "Print", "Alt+e"] {
            keyboard.shortcuts.insert("minimize".into(), alone.into());
            assert_eq!(keyboard.keys_of(Action::Minimize), Some(alone));
        }
    }

    #[test]
    fn two_shortcuts_with_the_same_keys_conflict_also_through_the_shift_that_goes_back() {
        let mut keyboard = Keyboard::default();
        keyboard
            .shortcuts
            .insert("search".into(), "control+up".into());
        assert_eq!(
            keyboard.conflicting_shortcuts(),
            ["mission-control", "search"]
        );
        keyboard
            .shortcuts
            .insert("search".into(), "Shift+Super+Tab".into());
        assert_eq!(keyboard.conflicting_shortcuts(), ["switch-apps", "search"]);
        keyboard.shortcuts_off.push("switch-apps".into());
        assert_eq!(keyboard.conflicting_shortcuts(), [""; 0]);
    }

    #[test]
    fn pressed_keys_are_named_as_the_compositor_reads_them() {
        let shift_command = Held {
            shift: true,
            ..COMMAND
        };
        assert_eq!(
            pressed_keys(shift_command, "#", "Digit3").as_deref(),
            Some("Shift+Super+3")
        );
        assert_eq!(
            pressed_keys(COMMAND, "~", "Backquote").as_deref(),
            Some("Super+`")
        );
        assert_eq!(
            pressed_keys(shift_command, "Q", "KeyQ").as_deref(),
            Some("Shift+Super+q")
        );
        assert_eq!(
            pressed_keys(shift_command, "?", "Slash").as_deref(),
            Some("Shift+Super+?")
        );
        assert_eq!(
            pressed_keys(COMMAND, " ", "Space").as_deref(),
            Some("Super+space")
        );
        assert_eq!(
            pressed_keys(COMMAND, "ArrowUp", "ArrowUp").as_deref(),
            Some("Super+Up")
        );
        assert_eq!(
            pressed_keys(Held::default(), "F11", "F11").as_deref(),
            Some("F11")
        );
        assert_eq!(
            pressed_keys(Held::default(), "PrintScreen", "PrintScreen").as_deref(),
            Some("Print")
        );
        assert_eq!(pressed_keys(Held::default(), "q", "KeyQ"), None);
        assert_eq!(
            pressed_keys(
                Held {
                    shift: true,
                    ..Held::default()
                },
                "Q",
                "KeyQ"
            ),
            None
        );
        assert_eq!(pressed_keys(COMMAND, "Shift", "ShiftLeft"), None);
    }
}
