use std::collections::BTreeMap;
use std::io;
use std::ops::RangeInclusive;
use std::process::{Child, Command, Stdio};

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Deserializer, Serialize};

use crate::{Action, GAMEPAD_LAYER_PHYS, MouseMemory};

pub const TRACKING_SPEEDS: RangeInclusive<f32> = -1.0..=1.0;
pub const SCROLL_SPEEDS: RangeInclusive<f32> = 0.25..=1.75;
pub const HOLD_DISTANCES: RangeInclusive<f32> = 10.0..=200.0;
pub const SIDE_KEYS: RangeInclusive<u16> = 2..=13;
pub const BTN_LEFT: u16 = 0x110;
pub const BTN_RIGHT: u16 = 0x111;
pub const BTN_MIDDLE: u16 = 0x112;
pub const BTN_SIDE: u16 = 0x113;
pub const BTN_EXTRA: u16 = 0x114;
pub const BTN_FORWARD: u16 = 0x115;
pub const BTN_BACK: u16 = 0x116;
pub const BTN_TASK: u16 = 0x117;
pub const WHEEL_CODES: [u16; 2] = [0, 1];
const MOUSE_BUTTONS: RangeInclusive<u16> = 0x100..=0x11f;
const REL_X: u16 = 0x00;
const REL_HWHEEL: u16 = 0x06;
const REL_WHEEL_HI_RES: u16 = 0x0b;
const DOMAIN: &str = "mouse";
static PLAIN: ButtonAction = ButtonAction::Default;
const ERGONOMIC_NAMES: [&str; 1] = ["MX Master"];
const TRACKBALL_NAME: &str = "trackball";
const VERTICAL_NAME: &str = "vertical";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Mouse {
    #[serde(deserialize_with = "tracking_speed")]
    pub tracking_speed: f32,
    pub acceleration: bool,
    pub natural_scrolling: bool,
    pub secondary_click: SecondaryButton,
    #[serde(deserialize_with = "scroll_speed")]
    pub scroll_speed: f32,
    #[serde(deserialize_with = "crate::tolerant_entries")]
    pub models: BTreeMap<String, MouseModel>,
    #[serde(deserialize_with = "crate::tolerant_entries")]
    pub apps: BTreeMap<String, AppButtons>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum SecondaryButton {
    #[default]
    Right,
    Left,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct MouseModel {
    pub seen: Vec<u16>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub names: BTreeMap<String, String>,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub buttons: BTreeMap<String, ButtonAction>,
    pub repeat: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll_speed: Option<f32>,
    pub natural: Natural,
    pub smooth_scrolling: bool,
    pub sideways: Sideways,
    pub invert_sideways: bool,
    pub free_spin: FreeSpin,
    pub speed_levels: Vec<u32>,
    pub speed_level: u32,
    pub light_color: LightColor,
    pub light_effect: LightEffect,
    pub light_brightness: f32,
    pub lights_off_with_display: bool,
    pub report_rate: u32,
    pub save_on_mouse: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct AppButtons {
    #[serde(deserialize_with = "crate::valid_entries")]
    pub buttons: BTreeMap<String, ButtonAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sideways: Option<Sideways>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case", tag = "do", content = "with")]
pub enum ButtonAction {
    #[default]
    Default,
    Click,
    SecondaryClick,
    MiddleClick,
    Back,
    Forward,
    MissionControl,
    AppWindows,
    ShowDesktop,
    PreviousSpace,
    NextSpace,
    BrightnessUp,
    BrightnessDown,
    VolumeUp,
    VolumeDown,
    Mute,
    PlayPause,
    NextTrack,
    PreviousTrack,
    Haibara,
    Fushi,
    Screenshot,
    App(String),
    Keys(String),
    Command(OwnCommand),
    HoldAndMove(Box<HoldAndMove>),
    Nothing,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct OwnCommand {
    pub name: String,
    pub line: String,
    pub when_done: WhenDone,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum WhenDone {
    Nothing,
    #[default]
    Notice,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct HoldAndMove {
    pub press: ButtonAction,
    pub up: ButtonAction,
    pub down: ButtonAction,
    pub left: ButtonAction,
    pub right: ButtonAction,
    pub distance: f32,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Natural {
    #[default]
    AsMouse,
    Natural,
    Reversed,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Sideways {
    #[default]
    Scroll,
    Volume,
    Brightness,
    Tabs,
    Spaces,
    Zoom,
    Nothing,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum FreeSpin {
    #[default]
    Fast,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum LightColor {
    #[default]
    Accent,
    Multicolor,
    Off,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum LightEffect {
    #[default]
    Steady,
    Breathe,
    Wave,
    OnPress,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseKind {
    Basic,
    Sides,
    Ergonomic,
    Gaming,
    Mmo,
    Vertical,
    Trackball,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FoundMouse {
    pub name: String,
    pub bus: u16,
    pub vendor: u16,
    pub product: u16,
    pub event: String,
    pub sysfs: String,
    pub buttons: Vec<u16>,
    pub sideways: bool,
    pub hi_res: bool,
    pub side_keys: Option<String>,
    pub abilities: MouseAbilities,
    pub paired: bool,
    pub told: Option<Told>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Told {
    pub trackball: bool,
    pub thumb_wheel: bool,
    pub speed_switch: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MouseAbilities {
    pub levels: usize,
    pub report_rates: Vec<u32>,
    pub free_spin: bool,
    pub lights: bool,
    pub memory: MouseMemory,
}

impl MouseAbilities {
    pub fn speed_or_lights(&self) -> bool {
        self.levels > 0
            || self.lights
            || !self.report_rates.is_empty()
            || self.memory == MouseMemory::NeedsRatbag
    }
}

pub fn tracking_speed<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, TRACKING_SPEEDS)
}

pub fn scroll_speed<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, SCROLL_SPEEDS)
}

impl Mouse {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "tracking-speed",
            ValueKind::Number(
                *TRACKING_SPEEDS.start() as f64,
                *TRACKING_SPEEDS.end() as f64,
            ),
            "How fast the pointer follows the mouse: -1 is slowest, 0 is the usual speed, 1 is fastest.",
        ),
        Setting::new(
            "acceleration",
            ValueKind::Switch,
            "The pointer goes farther when the mouse moves faster.",
        ),
        Setting::new(
            "natural-scrolling",
            ValueKind::Switch,
            "Content follows the finger on the mouse wheel (natural scrolling).",
        ),
        Setting::new(
            "secondary-click",
            ValueKind::Choice(&["right", "left"]),
            "The mouse button that right-clicks; the other one clicks.",
        ),
        Setting::new(
            "scroll-speed",
            ValueKind::Number(*SCROLL_SPEEDS.start() as f64, *SCROLL_SPEEDS.end() as f64),
            "How far the mouse wheel scrolls: 1 is the usual distance, 0.5 half of it.",
        ),
        Setting::new(
            "models",
            ValueKind::Table,
            "Each mouse model, by vendor:product in hexadecimal: buttons (what each evdev button code does: a click, back, forward, a desktop action, an app, keys, a command, hold-and-move or nothing), names, seen buttons, repeat (brightness and volume repeat while held), scroll-speed, natural (as-mouse, natural, reversed), smooth-scrolling, sideways (what tilting the wheel or the thumb wheel does), invert-sideways; and, kept for the mouse itself, free-spin, speed-levels, speed-level, light-color, light-effect, light-brightness, lights-off-with-display, report-rate and save-on-mouse (writes the levels and the report rate in the mouse's memory; off unless chosen).",
        )
        .read_only(),
        Setting::new(
            "apps",
            ValueKind::Table,
            "Apps with their own button uses, by app id: buttons by evdev code and sideways; they win over the model's while the app is in front.",
        )
        .read_only(),
    ];

    pub fn load() -> Mouse {
        crate::load(DOMAIN)
    }

    pub fn model(&self, vendor: u16, product: u16) -> Option<&MouseModel> {
        self.models
            .iter()
            .find(|(key, _)| model_id(key) == Some((vendor, product)))
            .map(|(_, model)| model)
    }

    pub fn action(&self, app: Option<&str>, vendor: u16, product: u16, code: u16) -> &ButtonAction {
        app.and_then(|app| self.apps.get(app))
            .and_then(|own| coded(&own.buttons, code))
            .or_else(|| coded(&self.model(vendor, product)?.buttons, code))
            .unwrap_or(&PLAIN)
    }

    pub fn sideways(&self, app: Option<&str>, model: Sideways) -> Sideways {
        app.and_then(|app| self.apps.get(app)?.sideways)
            .unwrap_or(model)
    }

    pub fn natural_scrolling_of(&self, vendor: u16, product: u16) -> bool {
        match self.model(vendor, product).map(|model| model.natural) {
            Some(Natural::Natural) => true,
            Some(Natural::Reversed) => false,
            _ => self.natural_scrolling,
        }
    }

    pub fn scroll_speed_of(&self, model: Option<&MouseModel>) -> f32 {
        model
            .and_then(|model| model.scroll_speed)
            .map_or(self.scroll_speed, |speed| {
                speed.clamp(*SCROLL_SPEEDS.start(), *SCROLL_SPEEDS.end())
            })
    }
}

impl Default for Mouse {
    fn default() -> Mouse {
        Mouse {
            tracking_speed: 0.0,
            acceleration: true,
            natural_scrolling: false,
            secondary_click: SecondaryButton::default(),
            scroll_speed: 1.0,
            models: BTreeMap::new(),
            apps: BTreeMap::new(),
        }
    }
}

impl Default for MouseModel {
    fn default() -> MouseModel {
        MouseModel {
            seen: Vec::new(),
            names: BTreeMap::new(),
            buttons: BTreeMap::new(),
            repeat: true,
            scroll_speed: None,
            natural: Natural::default(),
            smooth_scrolling: true,
            sideways: Sideways::default(),
            invert_sideways: false,
            free_spin: FreeSpin::default(),
            speed_levels: vec![800, 1600, 3200, 6400],
            speed_level: 1,
            light_color: LightColor::default(),
            light_effect: LightEffect::default(),
            light_brightness: 0.7,
            lights_off_with_display: true,
            report_rate: 1000,
            save_on_mouse: false,
        }
    }
}

impl Default for HoldAndMove {
    fn default() -> HoldAndMove {
        HoldAndMove {
            press: ButtonAction::ShowDesktop,
            up: ButtonAction::MissionControl,
            down: ButtonAction::AppWindows,
            left: ButtonAction::PreviousSpace,
            right: ButtonAction::NextSpace,
            distance: 40.0,
        }
    }
}

impl ButtonAction {
    pub fn click(&self) -> Option<u16> {
        match self {
            ButtonAction::Click => Some(BTN_LEFT),
            ButtonAction::SecondaryClick => Some(BTN_RIGHT),
            ButtonAction::MiddleClick => Some(BTN_MIDDLE),
            ButtonAction::Back => Some(BTN_SIDE),
            ButtonAction::Forward => Some(BTN_EXTRA),
            _ => None,
        }
    }

    pub fn shortcut(&self) -> Option<Action> {
        Some(match self {
            ButtonAction::MissionControl => Action::MissionControl,
            ButtonAction::AppWindows => Action::AppWindows,
            ButtonAction::ShowDesktop => Action::ShowDesktop,
            ButtonAction::PreviousSpace => Action::PreviousSpace,
            ButtonAction::NextSpace => Action::NextSpace,
            ButtonAction::BrightnessUp => Action::BrightnessUp,
            ButtonAction::BrightnessDown => Action::BrightnessDown,
            ButtonAction::VolumeUp => Action::VolumeUp,
            ButtonAction::VolumeDown => Action::VolumeDown,
            ButtonAction::Mute => Action::Mute,
            ButtonAction::PlayPause => Action::PlayPause,
            ButtonAction::NextTrack => Action::NextTrack,
            ButtonAction::PreviousTrack => Action::PreviousTrack,
            ButtonAction::Haibara => Action::Search,
            ButtonAction::Screenshot => Action::CaptureTool,
            _ => return None,
        })
    }

    pub fn repeats(&self) -> bool {
        matches!(
            self,
            ButtonAction::BrightnessUp
                | ButtonAction::BrightnessDown
                | ButtonAction::VolumeUp
                | ButtonAction::VolumeDown
        )
    }

    pub fn natural_of(code: u16) -> ButtonAction {
        match code {
            BTN_LEFT => ButtonAction::Click,
            BTN_RIGHT => ButtonAction::SecondaryClick,
            BTN_MIDDLE => ButtonAction::MiddleClick,
            BTN_SIDE | BTN_BACK => ButtonAction::Back,
            BTN_EXTRA | BTN_FORWARD => ButtonAction::Forward,
            _ => ButtonAction::Default,
        }
    }
}

impl HoldAndMove {
    pub fn moved(&self, (x, y): (f64, f64)) -> &ButtonAction {
        let far = x.hypot(y) >= f64::from(self.distance);
        match (far, x.abs() > y.abs()) {
            (false, _) => &self.press,
            (true, true) if x > 0.0 => &self.right,
            (true, true) => &self.left,
            (true, false) if y > 0.0 => &self.down,
            (true, false) => &self.up,
        }
    }
}

impl OwnCommand {
    pub fn process(&self) -> Command {
        let home = ctappearance::xdg::home().unwrap_or_else(|| "/".into());
        let mut process = Command::new("sh");
        process
            .arg("-c")
            .arg(&self.line)
            .current_dir(home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        process
    }
}

pub fn finished(child: Child) -> Result<(), String> {
    let output = child
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    let said = String::from_utf8_lossy(&output.stderr);
    match output.status.success() {
        true => Ok(()),
        false => Err(said
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .map_or_else(|| output.status.to_string(), str::to_owned)),
    }
}

impl FoundMouse {
    pub fn model_key(&self) -> String {
        model_key(self.vendor, self.product)
    }

    pub fn kind(&self, model: Option<&MouseModel>) -> MouseKind {
        let pressed_side_key =
            model.is_some_and(|model| model.seen.iter().any(|code| SIDE_KEYS.contains(code)));
        let name = self.name.to_lowercase();
        match self.side_keys {
            _ if self.told.is_some_and(|told| told.trackball) || name.contains(TRACKBALL_NAME) => {
                MouseKind::Trackball
            }
            _ if name.contains(VERTICAL_NAME) => MouseKind::Vertical,
            Some(_) if pressed_side_key => MouseKind::Mmo,
            Some(_) => MouseKind::Gaming,
            None if self.told.map_or_else(
                || ERGONOMIC_NAMES.iter().any(|name| self.name.contains(name)),
                |told| told.thumb_wheel,
            ) =>
            {
                MouseKind::Ergonomic
            }
            None if self.buttons.contains(&BTN_SIDE) || self.buttons.contains(&BTN_EXTRA) => {
                MouseKind::Sides
            }
            None => MouseKind::Basic,
        }
    }
}

pub fn store_mouse(path: &[&str], value: impl Into<toml::Value>) -> io::Result<()> {
    crate::store_at(DOMAIN, path, value.into())
}

pub fn unset_mouse(path: &[&str]) -> io::Result<()> {
    crate::unset_at(DOMAIN, path)
}

pub fn model_key(vendor: u16, product: u16) -> String {
    format!("{vendor:04x}:{product:04x}")
}

fn model_id(key: &str) -> Option<(u16, u16)> {
    let (vendor, product) = key.split_once(':')?;
    Some((
        u16::from_str_radix(vendor, 16).ok()?,
        u16::from_str_radix(product, 16).ok()?,
    ))
}

fn coded(buttons: &BTreeMap<String, ButtonAction>, code: u16) -> Option<&ButtonAction> {
    buttons
        .iter()
        .find(|(key, action)| key.parse() == Ok(code) && **action != ButtonAction::Default)
        .map(|(_, action)| action)
}

struct Block<'a> {
    name: &'a str,
    bus: u16,
    vendor: u16,
    product: u16,
    phys: &'a str,
    group: &'a str,
    event: &'a str,
    handlers: &'a str,
    sysfs: &'a str,
    properties: &'a str,
    keys: &'a str,
    relative: &'a str,
}

fn block(device: &str) -> Option<Block<'_>> {
    let field = |name: &str| device.lines().find_map(|line| line.strip_prefix(name));
    let identity = field("I: ")?;
    let number = |name: &str| {
        identity
            .split_whitespace()
            .find_map(|part| part.strip_prefix(name))
            .and_then(|value| u16::from_str_radix(value, 16).ok())
    };
    let handlers = field("H: Handlers=")?;
    let phys = field("P: Phys=").unwrap_or("").trim();
    let group = match phys.rsplit_once('/') {
        Some((parent, _)) => parent,
        None if phys.is_empty() => field("U: Uniq=").unwrap_or("").trim(),
        None => phys,
    };
    Some(Block {
        name: field("N: Name=")?.trim().trim_matches('"'),
        bus: number("Bus=")?,
        vendor: number("Vendor=")?,
        product: number("Product=")?,
        phys,
        group,
        event: handlers
            .split_whitespace()
            .find(|handler| handler.starts_with("event"))?,
        handlers,
        sysfs: field("S: Sysfs=").unwrap_or("").trim(),
        properties: field("B: PROP=").unwrap_or("0"),
        keys: field("B: KEY=").unwrap_or(""),
        relative: field("B: REL=").unwrap_or(""),
    })
}

fn behind_receiver(sysfs: &str) -> bool {
    let hid_named = |part: &&str| {
        let part = part.as_bytes();
        part.len() == 19 && part[4] == b':' && part[9] == b':' && part[14] == b'.'
    };
    sysfs.split('/').filter(hid_named).count() > 1
}

fn has_bit(words: &str, bit: u16) -> bool {
    words
        .split_whitespace()
        .rev()
        .nth(usize::from(bit / 64))
        .and_then(|word| u64::from_str_radix(word, 16).ok())
        .is_some_and(|word| word >> (bit % 64) & 1 == 1)
}

impl Block<'_> {
    fn is_mouse(&self) -> bool {
        self.handlers
            .split_whitespace()
            .any(|handler| handler.starts_with("mouse"))
            && self.properties.trim() == "0"
            && has_bit(self.relative, REL_X)
            && !self.phys.starts_with(GAMEPAD_LAYER_PHYS)
    }

    fn sends_side_keys(&self) -> bool {
        self.handlers
            .split_whitespace()
            .any(|handler| handler == "kbd")
            && SIDE_KEYS.into_iter().all(|key| has_bit(self.keys, key))
    }

    fn beside(&self, other: &Block) -> bool {
        !self.group.is_empty()
            && self.group == other.group
            && (self.vendor, self.product) == (other.vendor, other.product)
    }
}

pub fn mice(devices: &str) -> Vec<FoundMouse> {
    let blocks: Vec<Block> = devices.split("\n\n").filter_map(block).collect();
    blocks
        .iter()
        .filter(|device| device.is_mouse())
        .map(|device| (device, behind_receiver(device.sysfs)))
        .map(|(device, paired)| FoundMouse {
            name: device.name.to_owned(),
            bus: device.bus,
            vendor: device.vendor,
            product: device.product,
            event: device.event.to_owned(),
            sysfs: device.sysfs.to_owned(),
            buttons: MOUSE_BUTTONS
                .filter(|code| !paired && has_bit(device.keys, *code))
                .collect(),
            sideways: !paired && has_bit(device.relative, REL_HWHEEL),
            hi_res: has_bit(device.relative, REL_WHEEL_HI_RES),
            side_keys: blocks
                .iter()
                .find(|other| other.sends_side_keys() && other.beside(device))
                .map(|other| other.event.to_owned()),
            abilities: MouseAbilities::default(),
            paired,
            told: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MMO_POINTER: &str = "I: Bus=0003 Vendor=1532 Product=0067 Version=0111\nN: Name=\"Lab MMO Mouse\"\nP: Phys=usb-0000:00:14.0-3/input0\nS: Sysfs=/devices/pci0000:00/0000:00:14.0/usb1/1-3/1-3:1.0/0003:1532:0067.0001/input/input7\nH: Handlers=mouse1 event7 \nB: PROP=0\nB: EV=17\nB: KEY=1f0000 0 0 0 0\nB: REL=1943\n";
    const MMO_KEYS: &str = "I: Bus=0003 Vendor=1532 Product=0067 Version=0111\nN: Name=\"Lab MMO Mouse Keyboard\"\nP: Phys=usb-0000:00:14.0-3/input1\nS: Sysfs=/devices/pci0000:00/0000:00:14.0/usb1/1-3/1-3:1.1/0003:1532:0067.0002/input/input8\nH: Handlers=sysrq kbd event8 \nB: PROP=0\nB: EV=120013\nB: KEY=3fff\n";
    const OTHER_KEYBOARD: &str = "I: Bus=0003 Vendor=046d Product=c31c Version=0110\nN: Name=\"USB Keyboard\"\nP: Phys=usb-0000:00:14.0-4/input0\nH: Handlers=sysrq kbd leds event9 \nB: PROP=0\nB: KEY=1000000000007 ff9f207ac14057ff febeffdfffefffff fffffffffffffffe\n";
    const TRACKPAD: &str = "I: Bus=0011 Vendor=0002 Product=0007 Version=01b1\nN: Name=\"SynPS/2 Synaptics TouchPad\"\nH: Handlers=mouse0 event5 \nB: PROP=5\nB: KEY=e520 10000 0 0 0 0\nB: REL=3\n";
    const FIVE_BUTTONS: &str = "I: Bus=0003 Vendor=046d Product=c08b Version=0111\nN: Name=\"Lab Five Button Mouse\"\nP: Phys=usb-0000:00:14.0-2/input0\nH: Handlers=mouse2 event10 \nB: PROP=0\nB: KEY=1f0000 0 0 0 0\nB: REL=1943\n";

    #[test]
    fn a_keyboard_interface_of_the_same_usb_device_joins_its_mouse_and_another_keyboard_does_not() {
        let devices = [
            TRACKPAD,
            MMO_POINTER,
            OTHER_KEYBOARD,
            MMO_KEYS,
            FIVE_BUTTONS,
        ]
        .join("\n");
        let found = mice(&devices);
        assert_eq!(found.len(), 2);
        let mmo = &found[0];
        assert_eq!(mmo.model_key(), "1532:0067");
        assert_eq!(mmo.side_keys.as_deref(), Some("event8"));
        assert_eq!(
            mmo.buttons,
            [BTN_LEFT, BTN_RIGHT, BTN_MIDDLE, BTN_SIDE, BTN_EXTRA]
        );
        assert!(mmo.sideways && mmo.hi_res);
        assert_eq!(found[1].side_keys, None);
        assert_eq!(found[1].kind(None), MouseKind::Sides);
        let pressed = MouseModel {
            seen: vec![4],
            ..MouseModel::default()
        };
        assert_eq!(mmo.kind(None), MouseKind::Gaming);
        assert_eq!(mmo.kind(Some(&pressed)), MouseKind::Mmo);
    }

    #[test]
    fn a_mouse_behind_a_receiver_does_not_take_the_buttons_the_receiver_declares() {
        let paired = "I: Bus=0003 Vendor=046d Product=4082 Version=0111\nN: Name=\"Logitech Wireless Mouse\"\nP: Phys=usb-0000:00:14.0-1/input2:1\nS: Sysfs=/devices/pci0000:00/0000:00:14.0/usb1/1-1/1-1:1.2/0003:046D:C52B.0003/0003:046D:4082.0004/input/input20\nH: Handlers=mouse4 event20 \nB: PROP=0\nB: KEY=ffff0000 0 0 0 0\nB: REL=1943\n";
        let found = mice(&[paired, FIVE_BUTTONS].join("\n"));
        assert!(found[0].paired && found[0].buttons.is_empty() && !found[0].sideways);
        assert_eq!(found[0].kind(None), MouseKind::Basic);
        assert!(!found[1].paired);
        let told = FoundMouse {
            name: "MX Master 3S".into(),
            told: Some(Told::default()),
            ..found[0].clone()
        };
        assert_eq!(told.kind(None), MouseKind::Basic);
        let thumb_wheel = FoundMouse {
            told: Some(Told {
                thumb_wheel: true,
                ..Told::default()
            }),
            ..found[0].clone()
        };
        assert_eq!(thumb_wheel.kind(None), MouseKind::Ergonomic);
        let named = |name: &str| FoundMouse {
            name: name.into(),
            ..found[1].clone()
        };
        assert_eq!(
            named("ELECOM TrackBall Mouse").kind(None),
            MouseKind::Trackball
        );
        assert_eq!(
            named("Logitech MX Vertical").kind(None),
            MouseKind::Vertical
        );
    }

    #[test]
    fn the_pointer_of_the_game_controller_layer_is_not_a_mouse() {
        let layer = "I: Bus=0000 Vendor=0000 Product=0000 Version=0000\nN: Name=\"Malaysia game controller keys\"\nP: Phys=malaysia-gamepads\nH: Handlers=sysrq kbd mouse3 event31 \nB: PROP=0\nB: KEY=70000 0 0 0 0\nB: REL=3\n";
        assert_eq!(mice(&[layer, FIVE_BUTTONS].join("\n")).len(), 1);
    }

    #[test]
    fn an_app_wins_over_the_model_and_the_model_over_the_plain_button() {
        let mut mouse: Mouse = crate::tolerant(
            "[models.\"046d:c08b\"]\nbuttons = { \"275\" = { do = \"volume-up\" }, \"276\" = { do = \"keys\", with = \"Control+t\" } }\n[apps.firefox]\nbuttons = { \"275\" = { do = \"back\" } }\nsideways = \"tabs\"\n"
                .parse::<toml::Table>()
                .unwrap(),
        );
        let action = |app, code| mouse.action(app, 0x046d, 0xc08b, code).clone();
        assert_eq!(action(Some("firefox"), BTN_SIDE), ButtonAction::Back);
        assert_eq!(action(Some("foot"), BTN_SIDE), ButtonAction::VolumeUp);
        assert_eq!(
            action(None, BTN_EXTRA),
            ButtonAction::Keys("Control+t".into())
        );
        assert_eq!(action(None, BTN_LEFT), ButtonAction::Default);
        assert_eq!(
            mouse.action(None, 0x1532, 0x0067, BTN_SIDE),
            &ButtonAction::Default
        );
        assert_eq!(
            mouse.sideways(Some("firefox"), Sideways::Scroll),
            Sideways::Tabs
        );
        mouse.apps.clear();
        assert_eq!(
            mouse.sideways(Some("firefox"), Sideways::Scroll),
            Sideways::Scroll
        );
    }

    #[test]
    fn holding_and_moving_picks_the_longer_direction_past_the_distance_and_else_the_press() {
        let gestures = HoldAndMove::default();
        assert_eq!(gestures.moved((10.0, 10.0)), &ButtonAction::ShowDesktop);
        assert_eq!(gestures.moved((60.0, 20.0)), &ButtonAction::NextSpace);
        assert_eq!(gestures.moved((-60.0, 20.0)), &ButtonAction::PreviousSpace);
        assert_eq!(gestures.moved((5.0, -50.0)), &ButtonAction::MissionControl);
        assert_eq!(gestures.moved((5.0, 50.0)), &ButtonAction::AppWindows);
    }
}
