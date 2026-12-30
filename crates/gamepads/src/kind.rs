use crate::codes::*;
use crate::evdev::Id;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Kind {
    Xbox360,
    XboxOne,
    Elite,
    DualShock4,
    DualSense,
    SwitchPro,
    Switch2Pro,
    Steam2026,
    Steam2015,
    Generic,
    Wheel,
    Pedals,
    Shifter,
    Handbrake,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Family {
    Xbox,
    PlayStation,
    Nintendo,
    Steam,
    Numbered,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Part {
    South,
    East,
    West,
    North,
    LeftShoulder,
    RightShoulder,
    LeftTrigger,
    RightTrigger,
    LeftStick,
    RightStick,
    Dpad,
    Select,
    Start,
    Home,
    Share,
    Capture,
    Mute,
    C,
    Touchpad,
    LeftPad,
    RightPad,
    QuickAccess,
    Paddle(u8),
    Grip(u8),
    Number(u8),
}

impl Part {
    pub fn key(self) -> String {
        let name = match self {
            Part::South => "south",
            Part::East => "east",
            Part::West => "west",
            Part::North => "north",
            Part::LeftShoulder => "left-shoulder",
            Part::RightShoulder => "right-shoulder",
            Part::LeftTrigger => "left-trigger",
            Part::RightTrigger => "right-trigger",
            Part::LeftStick => "left-stick",
            Part::RightStick => "right-stick",
            Part::Dpad => "dpad",
            Part::Select => "select",
            Part::Start => "start",
            Part::Home => "home",
            Part::Share => "share",
            Part::Capture => "capture",
            Part::Mute => "mute",
            Part::C => "c",
            Part::Touchpad => "touchpad",
            Part::LeftPad => "left-pad",
            Part::RightPad => "right-pad",
            Part::QuickAccess => "quick-access",
            Part::Paddle(number) => return format!("paddle-{number}"),
            Part::Grip(number) => return format!("grip-{number}"),
            Part::Number(number) => return format!("button-{number}"),
        };
        name.to_owned()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Motor {
    Strong,
    Weak,
    Triggers,
    LeftPadPulse,
    RightPadPulse,
}

pub type Parts = &'static [(Part, &'static [u16])];

const FACE_XBOX: [(Part, &[u16]); 4] = [
    (Part::South, &[BTN_SOUTH]),
    (Part::East, &[BTN_EAST]),
    (Part::West, &[BTN_NORTH]),
    (Part::North, &[BTN_WEST]),
];
const FACE_POSITIONAL: [(Part, &[u16]); 4] = [
    (Part::South, &[BTN_SOUTH]),
    (Part::East, &[BTN_EAST]),
    (Part::West, &[BTN_WEST]),
    (Part::North, &[BTN_NORTH]),
];
const TOP: [(Part, &[u16]); 4] = [
    (Part::LeftShoulder, &[BTN_TL]),
    (Part::RightShoulder, &[BTN_TR]),
    (Part::LeftTrigger, &[BTN_TL2]),
    (Part::RightTrigger, &[BTN_TR2]),
];
const STICKS: [(Part, &[u16]); 3] = [
    (Part::LeftStick, &[BTN_THUMBL]),
    (Part::RightStick, &[BTN_THUMBR]),
    (Part::Dpad, &DPAD),
];

macro_rules! parts {
    ($face:expr; $($rest:expr),* $(,)?) => {{
        const FACE: [(Part, &[u16]); 4] = $face;
        const REST: &[(Part, &[u16])] = &[$($rest),*];
        const ALL: [(Part, &[u16]); 11 + REST.len()] = {
            let mut all = [(Part::South, &[] as &[u16]); 11 + REST.len()];
            let mut index = 0;
            while index < 4 { all[index] = FACE[index]; all[index + 4] = TOP[index]; index += 1; }
            index = 0;
            while index < 3 { all[index + 8] = STICKS[index]; index += 1; }
            index = 0;
            while index < REST.len() { all[index + 11] = REST[index]; index += 1; }
            all
        };
        &ALL
    }};
}

const XBOX_360: Parts = parts!(FACE_XBOX;
    (Part::Select, &[BTN_SELECT]), (Part::Start, &[BTN_START]), (Part::Home, &[BTN_MODE]));
const XBOX_ONE: Parts = parts!(FACE_XBOX;
    (Part::Select, &[BTN_SELECT]), (Part::Start, &[BTN_START]), (Part::Share, &[KEY_RECORD]), (Part::Home, &[BTN_MODE]));
const ELITE: Parts = parts!(FACE_XBOX;
    (Part::Select, &[BTN_SELECT]), (Part::Start, &[BTN_START]), (Part::Home, &[BTN_MODE]),
    (Part::Paddle(1), &[BTN_TRIGGER_HAPPY1 + 4, BTN_GRIPR]), (Part::Paddle(2), &[BTN_TRIGGER_HAPPY1 + 5, BTN_GRIPR2]),
    (Part::Paddle(3), &[BTN_TRIGGER_HAPPY1 + 6, BTN_GRIPL]), (Part::Paddle(4), &[BTN_TRIGGER_HAPPY1 + 7, BTN_GRIPL2]));
const DUALSHOCK_4: Parts = parts!(FACE_POSITIONAL;
    (Part::Touchpad, &[BTN_LEFT]), (Part::Select, &[BTN_SELECT]), (Part::Start, &[BTN_START]), (Part::Home, &[BTN_MODE]));
const DUALSENSE: Parts = parts!(FACE_POSITIONAL;
    (Part::Touchpad, &[BTN_LEFT]), (Part::Select, &[BTN_SELECT]), (Part::Start, &[BTN_START]), (Part::Home, &[BTN_MODE]),
    (Part::Mute, &[]));
const SWITCH_PRO: Parts = parts!(FACE_POSITIONAL;
    (Part::Select, &[BTN_SELECT]), (Part::Start, &[BTN_START]), (Part::Capture, &[BTN_Z]), (Part::Home, &[BTN_MODE]));
const SWITCH_2_PRO: Parts = parts!(FACE_POSITIONAL;
    (Part::Select, &[BTN_SELECT]), (Part::Start, &[BTN_START]), (Part::Capture, &[KEY_RECORD, BTN_Z]), (Part::Home, &[BTN_MODE]),
    (Part::C, &[BTN_C]), (Part::Grip(1), &[BTN_GRIPL]), (Part::Grip(2), &[BTN_GRIPR]));
const STEAM_2026: Parts = parts!(FACE_XBOX;
    (Part::Select, &[BTN_SELECT]), (Part::Start, &[BTN_START]), (Part::Home, &[BTN_MODE]), (Part::QuickAccess, &[BTN_JOYSTICK + 6]),
    (Part::Grip(1), &[BTN_GRIPL]), (Part::Grip(2), &[BTN_GRIPL2]), (Part::Grip(3), &[BTN_GRIPR]), (Part::Grip(4), &[BTN_GRIPR2]),
    (Part::LeftPad, &[BTN_THUMB]), (Part::RightPad, &[BTN_THUMB + 1]));
const STEAM_2015: Parts = &[
    (Part::South, &[BTN_SOUTH]),
    (Part::East, &[BTN_EAST]),
    (Part::West, &[BTN_NORTH]),
    (Part::North, &[BTN_WEST]),
    (Part::LeftShoulder, &[BTN_TL]),
    (Part::RightShoulder, &[BTN_TR]),
    (Part::LeftTrigger, &[BTN_TL2]),
    (Part::RightTrigger, &[BTN_TR2]),
    (Part::LeftStick, &[BTN_THUMBL]),
    (Part::LeftPad, &[BTN_THUMB]),
    (Part::RightPad, &[BTN_THUMBR]),
    (Part::Select, &[BTN_SELECT]),
    (Part::Start, &[BTN_START]),
    (Part::Home, &[BTN_MODE]),
    (Part::Grip(1), &[BTN_GEAR_DOWN]),
    (Part::Grip(2), &[BTN_GEAR_UP]),
];

const WHEEL: Parts = &[
    (Part::Paddle(1), &[BTN_GEAR_DOWN]),
    (Part::Paddle(2), &[BTN_GEAR_UP]),
];

const KNOWN: &[(u16, &[u16], Kind)] = &[
    (
        0x045e,
        &[0x028e, 0x028f, 0x0719, 0x02a1, 0x0291, 0x02a9],
        Kind::Xbox360,
    ),
    (0x045e, &[0x02e3, 0x0b00, 0x0b05, 0x0b22], Kind::Elite),
    (
        0x045e,
        &[
            0x02d1, 0x02dd, 0x02e0, 0x02ea, 0x02fd, 0x0b12, 0x0b13, 0x0b20, 0x0b21,
        ],
        Kind::XboxOne,
    ),
    (0x054c, &[0x05c4, 0x09cc, 0x0ba0], Kind::DualShock4),
    (0x054c, &[0x0ce6, 0x0df2], Kind::DualSense),
    (0x057e, &[0x2009], Kind::SwitchPro),
    (0x057e, &[0x2069], Kind::Switch2Pro),
    (0x28de, &[0x1102, 0x1142], Kind::Steam2015),
    (0x28de, &[0x1302, 0x1303, 0x1304, 0x1305], Kind::Steam2026),
];

pub fn recognise(id: Id, name: &str, keys: &[u16], axes: &[u16]) -> Option<Kind> {
    let known = KNOWN
        .iter()
        .find(|(vendor, products, _)| *vendor == id.vendor && products.contains(&id.product))
        .map(|(.., kind)| *kind);
    let has_key = |code| keys.contains(&code);
    let has_axis = |code| axes.contains(&code);
    let lower = name.to_lowercase();
    known.or_else(|| match () {
        _ if crate::wheels::style(id).is_some()
            || lower.contains("wheel")
            || has_axis(ABS_WHEEL) =>
        {
            Some(Kind::Wheel)
        }
        _ if lower.contains("pedal")
            || (has_axis(ABS_GAS) || has_axis(ABS_BRAKE) || has_axis(ABS_THROTTLE))
                && !has_key(BTN_SOUTH)
                && !has_axis(ABS_X) =>
        {
            Some(Kind::Pedals)
        }
        _ if lower.contains("shifter") => Some(Kind::Shifter),
        _ if lower.contains("handbrake") => Some(Kind::Handbrake),
        _ if has_key(BTN_SOUTH) || has_key(BTN_JOYSTICK) && has_axis(ABS_X) => Some(Kind::Generic),
        _ => None,
    })
}

impl Kind {
    pub const PADS: [Kind; 10] = [
        Kind::Xbox360,
        Kind::XboxOne,
        Kind::Elite,
        Kind::DualShock4,
        Kind::DualSense,
        Kind::SwitchPro,
        Kind::Switch2Pro,
        Kind::Steam2026,
        Kind::Steam2015,
        Kind::Generic,
    ];

    pub fn family(self) -> Family {
        match self {
            Kind::Xbox360 | Kind::XboxOne | Kind::Elite => Family::Xbox,
            Kind::DualShock4 | Kind::DualSense => Family::PlayStation,
            Kind::SwitchPro | Kind::Switch2Pro => Family::Nintendo,
            Kind::Steam2026 | Kind::Steam2015 => Family::Steam,
            _ => Family::Numbered,
        }
    }

    pub fn is_rig(self) -> bool {
        matches!(
            self,
            Kind::Wheel | Kind::Pedals | Kind::Shifter | Kind::Handbrake
        )
    }

    pub fn parts(self) -> Parts {
        match self {
            Kind::Xbox360 => XBOX_360,
            Kind::XboxOne => XBOX_ONE,
            Kind::Elite => ELITE,
            Kind::DualShock4 => DUALSHOCK_4,
            Kind::DualSense => DUALSENSE,
            Kind::SwitchPro => SWITCH_PRO,
            Kind::Switch2Pro => SWITCH_2_PRO,
            Kind::Steam2026 => STEAM_2026,
            Kind::Steam2015 => STEAM_2015,
            Kind::Wheel => WHEEL,
            _ => &[],
        }
    }

    pub fn analog_triggers(self) -> bool {
        !matches!(self, Kind::SwitchPro | Kind::Switch2Pro)
    }

    pub fn sticks(self) -> usize {
        match self {
            Kind::Steam2015 => 1,
            kind if kind.is_rig() => 0,
            _ => 2,
        }
    }

    pub fn touchpads(self) -> usize {
        match self {
            Kind::Steam2026 | Kind::Steam2015 => 2,
            Kind::DualShock4 | Kind::DualSense => 1,
            _ => 0,
        }
    }

    pub fn has_motion(self) -> bool {
        matches!(
            self,
            Kind::DualShock4
                | Kind::DualSense
                | Kind::SwitchPro
                | Kind::Switch2Pro
                | Kind::Steam2026
                | Kind::Steam2015
        )
    }

    pub fn motors(self) -> &'static [Motor] {
        match self {
            Kind::XboxOne | Kind::Elite => &[Motor::Strong, Motor::Weak, Motor::Triggers],
            Kind::DualSense => &[Motor::Strong, Motor::Weak, Motor::Triggers],
            Kind::Steam2026 => &[
                Motor::Strong,
                Motor::Weak,
                Motor::LeftPadPulse,
                Motor::RightPadPulse,
            ],
            Kind::Steam2015 => &[Motor::LeftPadPulse, Motor::RightPadPulse],
            Kind::Generic => &[Motor::Strong, Motor::Weak],
            kind if kind.is_rig() => &[],
            _ => &[Motor::Strong, Motor::Weak],
        }
    }

    pub fn positional(self) -> bool {
        matches!(self.family(), Family::PlayStation | Family::Nintendo)
    }

    pub fn code_of(self, part: Part) -> Option<u16> {
        self.parts()
            .iter()
            .find(|(own, _)| *own == part)
            .and_then(|(_, codes)| codes.first().copied())
    }

    pub fn part_of(self, code: u16) -> Option<Part> {
        self.parts()
            .iter()
            .find(|(_, codes)| codes.contains(&code))
            .map(|(part, _)| *part)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(vendor: u16, product: u16) -> Id {
        Id {
            bus: 3,
            vendor,
            product,
            version: 0,
        }
    }

    #[test]
    fn every_controller_is_known_by_its_usb_ids_and_the_rest_by_what_it_reports() {
        let pad = [BTN_SOUTH, BTN_EAST];
        let stick = [ABS_X, ABS_Y];
        assert_eq!(
            recognise(id(0x045e, 0x028e), "", &pad, &stick),
            Some(Kind::Xbox360)
        );
        assert_eq!(
            recognise(id(0x045e, 0x0b00), "", &pad, &stick),
            Some(Kind::Elite)
        );
        assert_eq!(
            recognise(id(0x054c, 0x0ce6), "", &pad, &stick),
            Some(Kind::DualSense)
        );
        assert_eq!(
            recognise(id(0x057e, 0x2009), "", &pad, &stick),
            Some(Kind::SwitchPro)
        );
        assert_eq!(
            recognise(id(0x28de, 0x1142), "", &pad, &stick),
            Some(Kind::Steam2015)
        );
        assert_eq!(
            recognise(id(0x1234, 0x0001), "USB Gamepad", &pad, &stick),
            Some(Kind::Generic)
        );
        assert_eq!(
            recognise(id(0x1234, 0x0002), "Racing Wheel", &[], &[ABS_X]),
            Some(Kind::Wheel)
        );
        assert_eq!(
            recognise(id(0x1234, 0x0003), "Pedals", &[], &[ABS_Y, ABS_Z]),
            Some(Kind::Pedals)
        );
        assert_eq!(recognise(id(0x1234, 0x0004), "Keyboard", &[30], &[]), None);
    }

    #[test]
    fn the_left_and_top_buttons_of_xbox_style_pads_come_swapped_and_positional_ones_do_not() {
        assert_eq!(Kind::Xbox360.part_of(BTN_NORTH), Some(Part::West));
        assert_eq!(Kind::DualSense.part_of(BTN_NORTH), Some(Part::North));
        assert_eq!(Kind::SwitchPro.code_of(Part::Capture), Some(BTN_Z));
        assert_eq!(Kind::Elite.part_of(BTN_GRIPR), Some(Part::Paddle(1)));
    }

    #[test]
    fn every_pad_lists_each_part_once() {
        for kind in Kind::PADS {
            let parts = kind.parts();
            for (index, (part, _)) in parts.iter().enumerate() {
                assert!(
                    !parts[..index].iter().any(|(other, _)| other == part),
                    "{kind:?} {part:?}"
                );
            }
        }
    }
}
