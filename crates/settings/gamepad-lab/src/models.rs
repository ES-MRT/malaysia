use gamepads::codes::*;
use gamepads::evdev::{
    AbsInfo, FF_AUTOCENTER, FF_CONSTANT, FF_DAMPER, FF_FRICTION, FF_GAIN, FF_PERIODIC, FF_RUMBLE,
    FF_SINE, FF_SPRING, Id,
};
use gamepads::uinput::Blueprint;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Model {
    Xbox360,
    XboxSeries,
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

impl Model {
    pub const ALL: [(Model, &str); 14] = [
        (Model::Xbox360, "x360"),
        (Model::XboxSeries, "xone"),
        (Model::Elite, "elite"),
        (Model::DualShock4, "ps4"),
        (Model::DualSense, "ps5"),
        (Model::SwitchPro, "swpro"),
        (Model::Switch2Pro, "sw2pro"),
        (Model::Steam2026, "steam"),
        (Model::Steam2015, "steam15"),
        (Model::Generic, "generic"),
        (Model::Wheel, "wheel"),
        (Model::Pedals, "pedals"),
        (Model::Shifter, "shifter"),
        (Model::Handbrake, "handbrake"),
    ];

    pub fn named(name: &str) -> Option<Model> {
        Model::ALL
            .iter()
            .find(|(_, own)| *own == name)
            .map(|(model, _)| *model)
    }

    pub fn name(self) -> &'static str {
        Model::ALL
            .iter()
            .find(|(model, _)| *model == self)
            .map_or("", |(_, name)| name)
    }

    pub fn blueprints(self, number: usize) -> Vec<Blueprint> {
        let phys = format!("gamepad-lab-{}-{number}/input0", std::process::id());
        let main = Blueprint {
            phys: phys.clone(),
            ..self.main()
        };
        let mut all = vec![main.clone()];
        if let Some((width, height)) = self.touchpad() {
            all.push(Blueprint {
                name: format!("{} Touchpad", main.name),
                id: main.id,
                phys: phys.clone(),
                keys: vec![BTN_LEFT, BTN_TOUCH, BTN_TOOL_FINGER],
                axes: vec![
                    (ABS_X, AbsInfo::range(0, width)),
                    (ABS_Y, AbsInfo::range(0, height)),
                    (ABS_MT_POSITION_X, AbsInfo::range(0, width)),
                    (ABS_MT_POSITION_Y, AbsInfo::range(0, height)),
                ],
                properties: vec![INPUT_PROP_POINTER, INPUT_PROP_BUTTONPAD],
                ..Blueprint::default()
            });
        }
        if let Some(suffix) = self.motion() {
            let sensor = AbsInfo::range(-32768, 32767);
            all.push(Blueprint {
                name: format!("{}{suffix}", main.name),
                id: main.id,
                phys,
                axes: [ABS_X, ABS_Y, ABS_Z, ABS_RX, ABS_RY, ABS_RZ]
                    .map(|code| (code, sensor))
                    .to_vec(),
                properties: vec![INPUT_PROP_ACCELEROMETER],
                ..Blueprint::default()
            });
        }
        all
    }

    fn touchpad(self) -> Option<(i32, i32)> {
        match self {
            Model::DualShock4 => Some((1919, 941)),
            Model::DualSense => Some((1919, 1079)),
            _ => None,
        }
    }

    fn motion(self) -> Option<&'static str> {
        match self {
            Model::DualShock4 | Model::DualSense | Model::Steam2026 => Some(" Motion Sensors"),
            Model::SwitchPro | Model::Switch2Pro => Some(" (IMU)"),
            _ => None,
        }
    }

    fn main(self) -> Blueprint {
        let stick = AbsInfo {
            fuzz: 16,
            flat: 128,
            ..AbsInfo::range(-32768, 32767)
        };
        let byte_stick = AbsInfo {
            flat: 2,
            ..AbsInfo::range(0, 255)
        };
        let nintendo_stick = AbsInfo {
            fuzz: 250,
            flat: 500,
            ..AbsInfo::range(-32767, 32767)
        };
        let pad = AbsInfo::range(-32767, 32767);
        let byte = AbsInfo::range(0, 255);
        let hat = AbsInfo::range(-1, 1);
        let action = [BTN_SOUTH, BTN_EAST, BTN_NORTH, BTN_WEST, BTN_TL, BTN_TR];
        let middle = [BTN_SELECT, BTN_START, BTN_MODE, BTN_THUMBL, BTN_THUMBR];
        let both = |extra: &[u16]| [&action[..], &middle, extra].concat();
        let sticks = |info: AbsInfo, triggers: Option<AbsInfo>| {
            let mut axes = vec![(ABS_X, info), (ABS_Y, info), (ABS_RX, info), (ABS_RY, info)];
            if let Some(trigger) = triggers {
                axes.extend([(ABS_Z, trigger), (ABS_RZ, trigger)]);
            }
            axes.extend([(ABS_HAT0X, hat), (ABS_HAT0Y, hat)]);
            axes
        };
        let id = |bus, vendor, product| Id {
            bus,
            vendor,
            product,
            version: 0x0114,
        };
        let pad_of = |name: &str, id, keys, axes, effects: &[u16]| Blueprint {
            name: name.to_owned(),
            id,
            keys,
            axes,
            effects: effects.to_vec(),
            ..Blueprint::default()
        };
        match self {
            Model::Xbox360 => pad_of(
                "Microsoft X-Box 360 pad",
                id(3, 0x045e, 0x028e),
                both(&[]),
                sticks(stick, Some(byte)),
                &[FF_RUMBLE],
            ),
            Model::XboxSeries => pad_of(
                "Microsoft Xbox Series S|X Controller",
                id(3, 0x045e, 0x0b12),
                both(&[KEY_RECORD]),
                sticks(stick, Some(AbsInfo::range(0, 1023))),
                &[FF_RUMBLE],
            ),
            Model::Elite => pad_of(
                "Microsoft X-Box One Elite 2 pad",
                id(3, 0x045e, 0x0b00),
                both(&[
                    BTN_TRIGGER_HAPPY1 + 4,
                    BTN_TRIGGER_HAPPY1 + 5,
                    BTN_TRIGGER_HAPPY1 + 6,
                    BTN_TRIGGER_HAPPY1 + 7,
                ]),
                sticks(stick, Some(AbsInfo::range(0, 1023))),
                &[FF_RUMBLE],
            ),
            Model::DualShock4 => pad_of(
                "Sony Interactive Entertainment Wireless Controller",
                id(3, 0x054c, 0x09cc),
                both(&[BTN_TL2, BTN_TR2]),
                sticks(byte_stick, Some(byte)),
                &[FF_RUMBLE],
            ),
            Model::DualSense => pad_of(
                "DualSense Wireless Controller",
                id(3, 0x054c, 0x0ce6),
                both(&[BTN_TL2, BTN_TR2]),
                sticks(byte_stick, Some(byte)),
                &[FF_RUMBLE],
            ),
            Model::SwitchPro => pad_of(
                "Nintendo Switch Pro Controller",
                id(3, 0x057e, 0x2009),
                both(&[BTN_TL2, BTN_TR2, BTN_Z]),
                sticks(nintendo_stick, None),
                &[FF_RUMBLE],
            ),
            Model::Switch2Pro => pad_of(
                "Nintendo Switch 2 Pro Controller",
                id(3, 0x057e, 0x2069),
                both(&[BTN_TL2, BTN_TR2, KEY_RECORD, BTN_C, BTN_GRIPL, BTN_GRIPR]),
                sticks(nintendo_stick, None),
                &[FF_RUMBLE],
            ),
            Model::Steam2026 => pad_of(
                "Steam Controller",
                id(3, 0x28de, 0x1302),
                both(&[
                    BTN_TL2,
                    BTN_TR2,
                    BTN_DPAD_UP,
                    BTN_DPAD_DOWN,
                    BTN_DPAD_LEFT,
                    BTN_DPAD_RIGHT,
                    BTN_GRIPL,
                    BTN_GRIPR,
                    BTN_GRIPL2,
                    BTN_GRIPR2,
                    BTN_JOYSTICK + 6,
                    BTN_THUMB,
                    BTN_THUMB + 1,
                ]),
                vec![
                    (ABS_X, pad),
                    (ABS_Y, pad),
                    (ABS_RX, pad),
                    (ABS_RY, pad),
                    (ABS_HAT0X, pad),
                    (ABS_HAT0Y, pad),
                    (ABS_HAT1X, pad),
                    (ABS_HAT1Y, pad),
                    (ABS_HAT2X, byte),
                    (ABS_HAT2Y, byte),
                ],
                &[FF_RUMBLE],
            ),
            Model::Steam2015 => pad_of(
                "Steam Controller",
                id(3, 0x28de, 0x1102),
                [
                    &action[..],
                    &[
                        BTN_TL2, BTN_TR2, BTN_SELECT, BTN_START, BTN_MODE, BTN_THUMBL, BTN_THUMBR,
                        BTN_THUMB,
                    ],
                    &[BTN_GEAR_DOWN, BTN_GEAR_UP],
                ]
                .concat(),
                vec![
                    (ABS_X, pad),
                    (ABS_Y, pad),
                    (ABS_RX, pad),
                    (ABS_RY, pad),
                    (ABS_HAT0X, pad),
                    (ABS_HAT0Y, pad),
                    (ABS_HAT2X, byte),
                    (ABS_HAT2Y, byte),
                ],
                &[],
            ),
            Model::Generic => pad_of(
                "USB Gamepad",
                id(3, 0x0079, 0x0006),
                (0..12).map(|step| BTN_JOYSTICK + step).collect(),
                vec![
                    (ABS_X, byte),
                    (ABS_Y, byte),
                    (ABS_Z, byte),
                    (ABS_RZ, byte),
                    (ABS_HAT0X, hat),
                    (ABS_HAT0Y, hat),
                ],
                &[FF_RUMBLE],
            ),
            Model::Wheel => pad_of(
                "Racing Wheel",
                id(3, 0x1209, 0xffb0),
                [
                    &[BTN_GEAR_DOWN, BTN_GEAR_UP][..],
                    &(0..10).map(|step| BTN_JOYSTICK + step).collect::<Vec<_>>(),
                ]
                .concat(),
                vec![
                    (ABS_X, AbsInfo::range(0, 65535)),
                    (ABS_HAT0X, hat),
                    (ABS_HAT0Y, hat),
                    (ABS_THROTTLE, byte),
                ],
                &[
                    FF_CONSTANT,
                    FF_SPRING,
                    FF_DAMPER,
                    FF_FRICTION,
                    FF_PERIODIC,
                    FF_SINE,
                    FF_GAIN,
                    FF_AUTOCENTER,
                ],
            ),
            Model::Pedals => pad_of(
                "Racing Pedals",
                id(3, 0x1209, 0xffb1),
                Vec::new(),
                vec![
                    (ABS_GAS, AbsInfo::range(0, 1023)),
                    (ABS_BRAKE, AbsInfo::range(0, 1023)),
                    (ABS_RUDDER, AbsInfo::range(0, 1023)),
                ],
                &[],
            ),
            Model::Shifter => pad_of(
                "H Shifter",
                id(3, 0x1209, 0xffb2),
                (0..7).map(|step| BTN_TRIGGER_HAPPY1 + step).collect(),
                Vec::new(),
                &[],
            ),
            Model::Handbrake => pad_of(
                "USB Handbrake",
                id(3, 0x1209, 0xffb3),
                vec![BTN_JOYSTICK],
                vec![(ABS_Y, AbsInfo::range(0, 1023))],
                &[],
            ),
        }
    }
}
