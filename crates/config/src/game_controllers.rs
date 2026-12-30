use std::collections::BTreeMap;
use std::io;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Serialize};

pub const DOMAIN: &str = "game-controllers";
pub const DEFAULT_PROFILE: &str = "default";
pub const GAMEPAD_LAYER_PHYS: &str = "malaysia-gamepads";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct GameControllers {
    pub vibration: bool,
    pub home_opens: HomeOpens,
    pub home_app: String,
    pub navigate_system: bool,
    pub turn_off_minutes: u32,
    pub battery_in_menu_bar: bool,
    pub share_press: ShareAction,
    pub share_hold: ShareAction,
    pub share_double: ShareAction,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub profiles: BTreeMap<String, Profile>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub controllers: BTreeMap<String, Assigned>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub apps: BTreeMap<String, AppControls>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum HomeOpens {
    #[default]
    GameMode,
    Haibara,
    App,
    Nothing,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum ShareAction {
    Nothing,
    #[default]
    Screenshot,
    Recording,
    SaveReplay,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Assigned {
    pub name: String,
    pub profile: String,
    pub identified: BTreeMap<String, u16>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct AppControls {
    pub name: String,
    pub profile: String,
    pub changes: toml::Table,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Profile {
    pub name: String,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub buttons: BTreeMap<String, PadAction>,
    pub layout: PadLayout,
    pub left_stick: Stick,
    pub right_stick: Stick,
    pub triggers: Triggers,
    pub pads: Pads,
    pub rumble: Rumble,
    pub device: Device,
    pub wheel: Wheel,
    pub pedals: Pedals,
    pub shifter: Shifter,
    pub force: Force,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case", tag = "do", content = "with")]
pub enum PadAction {
    #[default]
    Default,
    Button(u16),
    Key(u16),
    Click(u16),
    Screenshot,
    Recording,
    SaveReplay,
    GameMode,
    Haibara,
    VolumeUp,
    VolumeDown,
    ShiftDown,
    ShiftUp,
    Handbrake,
    Nothing,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum PadLayout {
    #[default]
    Own,
    SouthIsA,
    SouthIsB,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Curve {
    #[default]
    Linear,
    Smooth,
    Aggressive,
    Progressive,
    Custom,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Stick {
    pub dead_zone: f32,
    pub outer: f32,
    pub curve: Curve,
    pub custom: f32,
    pub invert_x: bool,
    pub invert_y: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Triggers {
    pub start: f32,
    pub end: f32,
    pub curve: Curve,
    pub custom: f32,
    pub as_buttons: bool,
    pub adaptive: Adaptive,
    pub travel: Travel,
    pub two_stage: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Adaptive {
    #[default]
    ByGame,
    Soft,
    Off,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Travel {
    #[default]
    Full,
    Short,
    Shortest,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Pads {
    pub left: PadMode,
    pub right: PadMode,
    pub sensitivity: f32,
    pub dead_zone: f32,
    pub haptic_steps: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum PadMode {
    #[default]
    Mouse,
    Dpad,
    Stick,
    Scroll,
    Nothing,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Rumble {
    pub on: bool,
    pub intensity: f32,
    pub on_connect: bool,
    pub with_notices: bool,
    pub trigger_motors: bool,
    pub haptics: f32,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Device {
    pub player: PlayerLight,
    pub home_light: HomeLight,
    pub light_bar: LightBar,
    pub touchpad_mouse: bool,
    pub motion: Motion,
    pub speaker: f32,
    pub microphone: bool,
    pub onboard_profile: u8,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum PlayerLight {
    #[default]
    Automatic,
    One,
    Two,
    Three,
    Four,
    Off,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum HomeLight {
    #[default]
    On,
    Dim,
    Off,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum LightBar {
    #[default]
    Blue,
    Red,
    Green,
    Pink,
    White,
    Off,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Motion {
    #[default]
    Always,
    TouchingRightStick,
    TouchingRightPad,
    Off,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Wheel {
    pub rotation: u16,
    pub center: f32,
    pub game_chooses: bool,
    pub dead_zone: f32,
    pub curve: Curve,
    pub custom: f32,
    pub soft_stop: bool,
    pub invert: bool,
    pub joined: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Pedal {
    pub start: f32,
    pub end: f32,
    pub curve: Curve,
    pub custom: f32,
    pub invert: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Pedals {
    pub throttle: Pedal,
    pub brake: Pedal,
    pub clutch: Pedal,
    pub brake_force: f32,
    pub bite_point: f32,
    pub combined: bool,
    pub automatic_clutch: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Shift {
    Paddles,
    Sequential,
    #[default]
    Pattern,
    Automatic,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Reverse {
    #[default]
    #[serde(alias = "left-up", alias = "left-down", alias = "right-down")]
    OwnPosition,
    PushAndFirst,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Positions {
    #[default]
    Prnd,
    Prndl,
    Prnds,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum HandbrakeKind {
    #[default]
    Axis,
    Button,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Shifter {
    pub shift: Shift,
    pub gears: u8,
    pub gear_buttons: [u8; 8],
    pub gears_on_wheel: bool,
    pub reverse: Reverse,
    pub clutch_required: bool,
    pub neutral_on_release: bool,
    pub paddles_too: bool,
    pub positions: Positions,
    pub manual_mode: bool,
    pub brake_to_leave_park: bool,
    pub creep: bool,
    pub handbrake_button: u16,
    pub handbrake_kind: HandbrakeKind,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Force {
    pub on: bool,
    pub total: f32,
    pub centering: f32,
    pub damping: f32,
    pub friction: f32,
    pub minimum: f32,
    pub road: f32,
    pub invert: bool,
}

impl Default for GameControllers {
    fn default() -> GameControllers {
        GameControllers {
            vibration: true,
            home_opens: HomeOpens::GameMode,
            home_app: String::new(),
            navigate_system: true,
            turn_off_minutes: 15,
            battery_in_menu_bar: true,
            share_press: ShareAction::Screenshot,
            share_hold: ShareAction::Recording,
            share_double: ShareAction::SaveReplay,
            profiles: BTreeMap::new(),
            controllers: BTreeMap::new(),
            apps: BTreeMap::new(),
        }
    }
}

impl Default for Profile {
    fn default() -> Profile {
        Profile {
            name: String::new(),
            buttons: BTreeMap::new(),
            layout: PadLayout::Own,
            left_stick: Stick::default(),
            right_stick: Stick::default(),
            triggers: Triggers::default(),
            pads: Pads::default(),
            rumble: Rumble::default(),
            device: Device::default(),
            wheel: Wheel::default(),
            pedals: Pedals::default(),
            shifter: Shifter::default(),
            force: Force::default(),
        }
    }
}

impl Default for Stick {
    fn default() -> Stick {
        Stick {
            dead_zone: 0.08,
            outer: 0.95,
            curve: Curve::Linear,
            custom: 1.0,
            invert_x: false,
            invert_y: false,
        }
    }
}

impl Default for Triggers {
    fn default() -> Triggers {
        Triggers {
            start: 0.05,
            end: 0.95,
            curve: Curve::Linear,
            custom: 1.0,
            as_buttons: false,
            adaptive: Adaptive::ByGame,
            travel: Travel::Full,
            two_stage: true,
        }
    }
}

impl Default for Pads {
    fn default() -> Pads {
        Pads {
            left: PadMode::Dpad,
            right: PadMode::Mouse,
            sensitivity: 0.6,
            dead_zone: 0.06,
            haptic_steps: true,
        }
    }
}

impl Default for Rumble {
    fn default() -> Rumble {
        Rumble {
            on: true,
            intensity: 0.8,
            on_connect: true,
            with_notices: false,
            trigger_motors: true,
            haptics: 0.7,
        }
    }
}

impl Default for Device {
    fn default() -> Device {
        Device {
            player: PlayerLight::Automatic,
            home_light: HomeLight::On,
            light_bar: LightBar::Blue,
            touchpad_mouse: false,
            motion: Motion::Always,
            speaker: 0.5,
            microphone: true,
            onboard_profile: 1,
        }
    }
}

impl Default for Wheel {
    fn default() -> Wheel {
        Wheel {
            rotation: 900,
            center: 0.0,
            game_chooses: true,
            dead_zone: 0.0,
            curve: Curve::Linear,
            custom: 1.0,
            soft_stop: false,
            invert: false,
            joined: true,
        }
    }
}

impl Default for Pedal {
    fn default() -> Pedal {
        Pedal {
            start: 0.05,
            end: 0.95,
            curve: Curve::Linear,
            custom: 1.0,
            invert: false,
        }
    }
}

impl Default for Pedals {
    fn default() -> Pedals {
        Pedals {
            throttle: Pedal::default(),
            brake: Pedal {
                start: 0.08,
                end: 0.85,
                curve: Curve::Progressive,
                ..Pedal::default()
            },
            clutch: Pedal {
                start: 0.1,
                end: 0.9,
                ..Pedal::default()
            },
            brake_force: 1.0,
            bite_point: 0.5,
            combined: false,
            automatic_clutch: false,
        }
    }
}

impl Default for Shifter {
    fn default() -> Shifter {
        Shifter {
            shift: Shift::Pattern,
            gears: 6,
            gear_buttons: [7, 1, 2, 3, 4, 5, 6, 0],
            gears_on_wheel: false,
            reverse: Reverse::OwnPosition,
            clutch_required: false,
            neutral_on_release: true,
            paddles_too: false,
            positions: Positions::Prnd,
            manual_mode: true,
            brake_to_leave_park: true,
            creep: true,
            handbrake_button: 6,
            handbrake_kind: HandbrakeKind::Axis,
        }
    }
}

impl Default for Force {
    fn default() -> Force {
        Force {
            on: true,
            total: 0.7,
            centering: 0.0,
            damping: 0.0,
            friction: 0.0,
            minimum: 0.0,
            road: 1.0,
            invert: false,
        }
    }
}

impl Curve {
    pub const SMOOTH: f32 = 1.7;
    pub const AGGRESSIVE: f32 = 0.6;
    pub const PROGRESSIVE: f32 = 2.2;

    pub fn power(self, custom: f32) -> f32 {
        match self {
            Curve::Linear => 1.0,
            Curve::Smooth => Curve::SMOOTH,
            Curve::Aggressive => Curve::AGGRESSIVE,
            Curve::Progressive => Curve::PROGRESSIVE,
            Curve::Custom => custom.clamp(0.3, 3.0),
        }
    }
}

impl GameControllers {
    pub const TURN_OFF_MINUTES: [u32; 5] = [0, 5, 15, 30, 60];
    pub const ROTATIONS: (u16, u16) = (180, 1080);
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "vibration",
            ValueKind::Switch,
            "Whether any controller may vibrate.",
        ),
        Setting::new(
            "home-opens",
            ValueKind::Choice(&["game-mode", "haibara", "app", "nothing"]),
            "What the controller's home button opens; app opens home-app.",
        ),
        Setting::new(
            "home-app",
            ValueKind::Text,
            "The app id the home button opens when home-opens is app.",
        ),
        Setting::new(
            "navigate-system",
            ValueKind::Switch,
            "The D-pad moves between items of the desktop, A chooses and B goes back.",
        ),
        Setting::new(
            "turn-off-minutes",
            ValueKind::Integer(0, 1440),
            "Minutes without use before a wireless controller is turned off; 0 is never.",
        ),
        Setting::new(
            "battery-in-menu-bar",
            ValueKind::Switch,
            "The menu bar shows the battery of connected controllers.",
        ),
        Setting::new(
            "share-press",
            ValueKind::Choice(&["nothing", "screenshot", "recording", "save-replay"]),
            "What a press of the controller's Share, Capture or Create button does.",
        ),
        Setting::new(
            "share-hold",
            ValueKind::Choice(&["nothing", "screenshot", "recording", "save-replay"]),
            "What holding the Share, Capture or Create button does.",
        ),
        Setting::new(
            "share-double",
            ValueKind::Choice(&["nothing", "screenshot", "recording", "save-replay"]),
            "What two presses of the Share, Capture or Create button do.",
        ),
        Setting::new(
            "profiles",
            ValueKind::Table,
            "Named profiles by key: buttons, layout, sticks, triggers, touchpads, rumble, device lights, wheel, pedals, shifter and force feedback.",
        ),
        Setting::new(
            "controllers",
            ValueKind::Table,
            "Each controller seen, by its key: its name and the profile it uses in every app.",
        ),
        Setting::new(
            "apps",
            ValueKind::Table,
            "Apps with their own controller settings, by app id: name, profile and changes over that profile.",
        ),
    ];

    pub fn load() -> GameControllers {
        crate::load(DOMAIN)
    }

    pub fn profile_key<'a>(&'a self, controller: &str, app: &str) -> &'a str {
        match self.apps.get(app) {
            Some(own) if !own.profile.is_empty() => &own.profile,
            _ => self
                .controllers
                .get(controller)
                .map(|assigned| assigned.profile.as_str())
                .filter(|key| !key.is_empty())
                .unwrap_or(DEFAULT_PROFILE),
        }
    }

    pub fn effective(&self, controller: &str, app: &str) -> Profile {
        let profile = self
            .profiles
            .get(self.profile_key(controller, app))
            .cloned()
            .unwrap_or_default();
        let Some(own) = self.apps.get(app).filter(|own| !own.changes.is_empty()) else {
            return profile;
        };
        let mut table = toml::Table::try_from(profile).unwrap_or_default();
        merged(&mut table, &own.changes);
        crate::tolerant(table)
    }

    pub fn profile_name<'a>(&'a self, key: &'a str) -> &'a str {
        self.profiles
            .get(key)
            .map(|profile| profile.name.as_str())
            .filter(|name| !name.is_empty())
            .unwrap_or(key)
    }
}

pub fn merged(table: &mut toml::Table, changes: &toml::Table) {
    for (key, change) in changes {
        match (table.get_mut(key), change) {
            (Some(toml::Value::Table(inner)), toml::Value::Table(change)) => merged(inner, change),
            _ => {
                table.insert(key.clone(), change.clone());
            }
        }
    }
}

pub fn store_controllers(path: &[&str], value: impl Into<toml::Value>) -> io::Result<()> {
    crate::store_at(DOMAIN, path, value.into())
}

pub fn unset_controllers(path: &[&str]) -> io::Result<()> {
    crate::edit(DOMAIN, |table| {
        let Some((key, parents)) = path.split_last() else {
            return;
        };
        let mut table = Some(table);
        for parent in parents {
            table = table
                .and_then(|inner| inner.get_mut(*parent))
                .and_then(toml::Value::as_table_mut);
        }
        if let Some(table) = table {
            table.remove(*key);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_given_a_key_or_another_button_in_the_file_is_read_as_such() {
        let settings: GameControllers = crate::tolerant(
            "[profiles.default]\nbuttons = { south = { do = \"key\", with = 30 }, east = { do = \"button\", with = 308 } }\nleft-stick = { dead-zone = 0.2 }\n"
                .parse::<toml::Table>()
                .unwrap(),
        );
        let profile = settings.effective("045e:028e:pad", "");
        assert_eq!(profile.buttons.get("south"), Some(&PadAction::Key(30)));
        assert_eq!(profile.buttons.get("east"), Some(&PadAction::Button(308)));
        assert_eq!(profile.left_stick.dead_zone, 0.2);
    }

    #[test]
    fn a_profile_saved_with_a_reverse_place_of_before_is_kept_whole() {
        for place in ["left-up", "left-down", "right-down"] {
            let settings: GameControllers = crate::tolerant(
                format!("[profiles.default.wheel]\nrotation = 540\n[profiles.default.shifter]\nreverse = \"{place}\"")
                    .parse()
                    .unwrap(),
            );
            let profile = settings.effective("wheel", "");
            assert_eq!(profile.wheel.rotation, 540);
            assert_eq!(profile.shifter.reverse, Reverse::OwnPosition);
        }
    }

    #[test]
    fn an_app_follows_the_profile_of_all_apps_except_where_it_changed_something() {
        let settings: GameControllers = crate::tolerant(
            "[profiles.default.left-stick]\ndead-zone = 0.1\ncurve = \"smooth\"\n\
             [apps.racing]\nname = \"Racing\"\n[apps.racing.changes.left-stick]\ndead-zone = 0.2"
                .parse()
                .unwrap(),
        );
        let racing = settings.effective("pad", "racing");
        assert_eq!(
            (racing.left_stick.dead_zone, racing.left_stick.curve),
            (0.2, Curve::Smooth)
        );
        let other = settings.effective("pad", "other");
        assert_eq!(
            (other.left_stick.dead_zone, other.left_stick.curve),
            (0.1, Curve::Smooth)
        );
        assert_eq!(settings.profile_key("pad", "racing"), DEFAULT_PROFILE);
    }

    #[test]
    fn a_player_light_nobody_chose_is_automatic_and_a_chosen_one_stays() {
        let player = |stored: &str| {
            let settings: GameControllers = crate::tolerant(stored.parse().unwrap());
            settings.effective("pad", "").device.player
        };
        assert_eq!(player(""), PlayerLight::Automatic);
        assert_eq!(
            player("[profiles.default.device]\nlight-bar = \"red\""),
            PlayerLight::Automatic
        );
        assert_eq!(
            player("[profiles.default.device]\nplayer = \"one\""),
            PlayerLight::One
        );
    }

    #[test]
    fn a_button_action_names_what_it_does_and_with_what() {
        let profile: Profile = crate::tolerant(
            "[buttons]\nsouth = { do = \"button\", with = 305 }\nnorth = { do = \"screenshot\" }"
                .parse()
                .unwrap(),
        );
        assert_eq!(profile.buttons["south"], PadAction::Button(305));
        assert_eq!(profile.buttons["north"], PadAction::Screenshot);
    }
}
