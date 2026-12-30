use crate::codes::*;
use crate::devices::{Controller, Found};
use crate::evdev::{AbsInfo, Device};
use crate::kind::{Kind, Part};

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Held(pub u128);

impl Held {
    pub fn has(self, part: Part) -> bool {
        self.0 >> part.index() & 1 == 1
    }

    pub fn set(&mut self, part: Part) {
        self.0 |= 1 << part.index();
    }

    pub fn count(self) -> u32 {
        self.0.count_ones()
    }
}

impl Part {
    pub fn index(self) -> u32 {
        match self {
            Part::Paddle(number) => 25 + u32::from(number.min(4)),
            Part::Grip(number) => 30 + u32::from(number.min(4)),
            Part::Number(number) => 35 + u32::from(number.min(90)),
            simple => simple.simple_index(),
        }
    }

    fn simple_index(self) -> u32 {
        [
            Part::South,
            Part::East,
            Part::West,
            Part::North,
            Part::LeftShoulder,
            Part::RightShoulder,
            Part::LeftTrigger,
            Part::RightTrigger,
            Part::LeftStick,
            Part::RightStick,
            Part::Dpad,
            Part::Select,
            Part::Start,
            Part::Home,
            Part::Share,
            Part::Capture,
            Part::Mute,
            Part::C,
            Part::Touchpad,
            Part::LeftPad,
            Part::RightPad,
            Part::QuickAccess,
        ]
        .iter()
        .position(|part| *part == self)
        .unwrap_or(0) as u32
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Live {
    pub held: Held,
    pub dpad: [bool; 4],
    pub left_stick: (f32, f32),
    pub right_stick: (f32, f32),
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub left_pad: Option<(f32, f32)>,
    pub right_pad: Option<(f32, f32)>,
    pub steering: f32,
    pub throttle: f32,
    pub brake: f32,
    pub clutch: f32,
    pub tilt: Option<[f32; 3]>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Axes {
    pub left: Option<[u16; 2]>,
    pub right: Option<[u16; 2]>,
    pub triggers: Option<[u16; 2]>,
    pub left_pad: Option<[u16; 2]>,
    pub right_pad: Option<[u16; 2]>,
    pub hat: bool,
    pub steering: Option<u16>,
    pub pedals: [Option<u16>; 3],
}

pub fn axes(kind: Kind, present: &[u16]) -> Axes {
    let has = |code| present.contains(&code);
    let pair = |x, y| (has(x) && has(y)).then_some([x, y]);
    let first = |codes: &[u16]| codes.iter().copied().find(|code| has(*code));
    let pads = |left: Option<[u16; 2]>, right| Axes {
        left: pair(ABS_X, ABS_Y),
        triggers: pair(ABS_HAT2Y, ABS_HAT2X),
        left_pad: left,
        right_pad: right,
        ..Axes::default()
    };
    match kind {
        Kind::Steam2015 => pads(pair(ABS_HAT0X, ABS_HAT0Y), pair(ABS_RX, ABS_RY)),
        Kind::Steam2026 => Axes {
            right: pair(ABS_RX, ABS_RY),
            ..pads(pair(ABS_HAT0X, ABS_HAT0Y), pair(ABS_HAT1X, ABS_HAT1Y))
        },
        Kind::Wheel | Kind::Pedals | Kind::Shifter | Kind::Handbrake => Axes {
            steering: (kind == Kind::Wheel)
                .then(|| first(&[ABS_X, ABS_WHEEL]))
                .flatten(),
            pedals: match kind {
                Kind::Wheel | Kind::Pedals => [
                    first(&[ABS_GAS, ABS_Z, ABS_THROTTLE]),
                    first(&[ABS_BRAKE, ABS_RZ]),
                    first(&[ABS_RUDDER, ABS_Y, ABS_RY]),
                ],
                _ => [None; 3],
            },
            hat: pair(ABS_HAT0X, ABS_HAT0Y).is_some(),
            ..Axes::default()
        },
        _ => {
            let right = pair(ABS_RX, ABS_RY).or(pair(ABS_Z, ABS_RZ));
            let triggers = match right == pair(ABS_Z, ABS_RZ) {
                true => pair(ABS_BRAKE, ABS_GAS),
                false => pair(ABS_Z, ABS_RZ).or(pair(ABS_HAT2Y, ABS_HAT2X)),
            };
            Axes {
                left: pair(ABS_X, ABS_Y),
                right,
                triggers: triggers.filter(|_| kind.analog_triggers()),
                hat: pair(ABS_HAT0X, ABS_HAT0Y).is_some(),
                ..Axes::default()
            }
        }
    }
}

pub fn axes_of(kind: Kind, found: &Found) -> Axes {
    let guessed = axes(kind, &found.axes);
    match crate::wheels::throttle_brake_and_clutch(found.id).filter(|_| kind == Kind::Wheel) {
        Some(known) => Axes {
            pedals: known.map(|code| found.axes.contains(&code).then_some(code)),
            ..guessed
        },
        None => guessed,
    }
}

pub struct Reader {
    kind: Kind,
    numbered: Vec<u16>,
    axes: Axes,
    infos: [AbsInfo; 0x40],
    main: Device,
    touchpad: Option<Device>,
    motion: Option<(Device, [AbsInfo; 3])>,
}

impl Reader {
    pub fn open(controller: &Controller) -> std::io::Result<Reader> {
        let main = Device::open(controller.main.path(), false)?;
        let mut infos = [AbsInfo::default(); 0x40];
        for code in &controller.main.axes {
            if let Some(info) = infos.get_mut(usize::from(*code)) {
                *info = main.axis(*code)?;
            }
        }
        Ok(Reader {
            kind: controller.kind,
            numbered: numbered(&controller.main),
            axes: axes_of(controller.kind, &controller.main),
            infos,
            main,
            touchpad: controller
                .touchpad
                .as_ref()
                .and_then(|pad| Device::open(pad.path(), false).ok()),
            motion: controller.motion.as_ref().and_then(|sensor| {
                let device = Device::open(sensor.path(), false).ok()?;
                let infos =
                    [ABS_RX, ABS_RY, ABS_RZ].map(|code| device.axis(code).unwrap_or_default());
                Some((device, infos))
            }),
        })
    }

    pub fn axes(&self) -> Axes {
        self.axes
    }

    pub fn info(&self, code: u16) -> AbsInfo {
        self.infos
            .get(usize::from(code))
            .copied()
            .unwrap_or_default()
    }

    pub fn read(&self) -> std::io::Result<Live> {
        let keys = self.main.held()?;
        let mut values = [0i32; 0x40];
        for code in self.present_axes() {
            values[usize::from(code)] = self.main.axis(code)?.value;
        }
        let mut live = decode(
            self.kind,
            &self.numbered,
            &self.axes,
            &self.infos,
            |code| keys.has(code),
            &values,
        );
        if let Some(pad) = &self.touchpad
            && pad.held().is_ok_and(|keys| keys.has(BTN_LEFT))
        {
            live.held.set(Part::Touchpad);
        }
        if let Some((sensor, infos)) = &self.motion {
            let mut tilt = [0.0; 3];
            for ((value, code), info) in tilt.iter_mut().zip([ABS_RX, ABS_RY, ABS_RZ]).zip(infos) {
                *value = info.offset(sensor.axis(code)?.value);
            }
            live.tilt = Some(tilt);
        }
        Ok(live)
    }

    fn present_axes(&self) -> impl Iterator<Item = u16> + '_ {
        (0..0x40u16).filter(|code| {
            self.infos[usize::from(*code)].maximum != self.infos[usize::from(*code)].minimum
        })
    }
}

pub fn numbered(found: &Found) -> Vec<u16> {
    found
        .keys
        .iter()
        .copied()
        .filter(|code| (BTN_JOYSTICK..=BTN_THUMBR).contains(code) || *code >= BTN_TRIGGER_HAPPY1)
        .collect()
}

pub fn decode(
    kind: Kind,
    numbered: &[u16],
    axes: &Axes,
    infos: &[AbsInfo; 0x40],
    held: impl Fn(u16) -> bool,
    values: &[i32; 0x40],
) -> Live {
    let mut live = Live::default();
    for (part, codes) in kind.parts() {
        if codes.iter().any(|code| held(*code)) {
            live.held.set(*part);
        }
    }
    if kind == Kind::Generic || kind.is_rig() {
        for (index, code) in numbered.iter().enumerate() {
            if held(*code) {
                live.held.set(Part::Number(index as u8 + 1));
            }
        }
    }
    let offset = |code: u16| infos[usize::from(code)].offset(values[usize::from(code)]);
    let level = |code: u16| infos[usize::from(code)].level(values[usize::from(code)]);
    let pair = |codes: Option<[u16; 2]>| codes.map(|[x, y]| (offset(x), offset(y)));
    live.dpad = DPAD.map(&held);
    if kind == Kind::Xbox360 {
        let [left, right, up, down] = [0, 1, 2, 3].map(|step| held(BTN_TRIGGER_HAPPY1 + step));
        live.dpad = [
            live.dpad[0] || up,
            live.dpad[1] || down,
            live.dpad[2] || left,
            live.dpad[3] || right,
        ];
    }
    if axes.hat {
        let (x, y) = (
            values[usize::from(ABS_HAT0X)],
            values[usize::from(ABS_HAT0Y)],
        );
        live.dpad = [
            live.dpad[0] || y < 0,
            live.dpad[1] || y > 0,
            live.dpad[2] || x < 0,
            live.dpad[3] || x > 0,
        ];
    }
    if live.dpad.contains(&true) {
        live.held.set(Part::Dpad);
    }
    live.left_stick = pair(axes.left).unwrap_or_default();
    live.right_stick = pair(axes.right).unwrap_or_default();
    live.left_pad = pair(axes.left_pad);
    live.right_pad = pair(axes.right_pad);
    let button_level = |part| f32::from(u8::from(live.held.has(part)));
    (live.left_trigger, live.right_trigger) = match axes.triggers {
        Some([left, right]) => (level(left), level(right)),
        None => (
            button_level(Part::LeftTrigger),
            button_level(Part::RightTrigger),
        ),
    };
    if live.left_trigger > 0.5 {
        live.held.set(Part::LeftTrigger);
    }
    if live.right_trigger > 0.5 {
        live.held.set(Part::RightTrigger);
    }
    live.steering = axes.steering.map_or(0.0, offset);
    [live.throttle, live.brake, live.clutch] = axes.pedals.map(|code| code.map_or(0.0, level));
    live
}

#[cfg(test)]
mod tests {
    use super::*;

    fn infos(axes: &[(u16, AbsInfo)]) -> [AbsInfo; 0x40] {
        let mut infos = [AbsInfo::default(); 0x40];
        for (code, info) in axes {
            infos[usize::from(*code)] = *info;
        }
        infos
    }

    #[test]
    fn an_xbox_pad_reads_its_hat_as_a_dpad_and_its_triggers_by_how_far_they_go() {
        let stick = AbsInfo::range(-32768, 32767);
        let trigger = AbsInfo::range(0, 255);
        let hat = AbsInfo::range(-1, 1);
        let present = [
            ABS_X, ABS_Y, ABS_Z, ABS_RX, ABS_RY, ABS_RZ, ABS_HAT0X, ABS_HAT0Y,
        ];
        let axes = axes(Kind::Xbox360, &present);
        assert_eq!(axes.triggers, Some([ABS_Z, ABS_RZ]));
        let infos = infos(&[
            (ABS_X, stick),
            (ABS_Y, stick),
            (ABS_RX, stick),
            (ABS_RY, stick),
            (ABS_Z, trigger),
            (ABS_RZ, trigger),
            (ABS_HAT0X, hat),
            (ABS_HAT0Y, hat),
        ]);
        let mut values = [0; 0x40];
        values[usize::from(ABS_Z)] = 158;
        values[usize::from(ABS_HAT0Y)] = -1;
        values[usize::from(ABS_X)] = 32767;
        let live = decode(
            Kind::Xbox360,
            &[],
            &axes,
            &infos,
            |code| code == BTN_NORTH,
            &values,
        );
        assert!(
            live.held.has(Part::West)
                && live.held.has(Part::LeftTrigger)
                && live.held.has(Part::Dpad)
        );
        assert_eq!(live.dpad, [true, false, false, false]);
        assert!((live.left_trigger - 0.62).abs() < 0.01);
        assert_eq!(live.left_stick.0, 1.0);
        assert!(!live.held.has(Part::RightTrigger));
    }

    #[test]
    fn a_switch_pro_has_no_trigger_travel_and_its_zl_is_a_button() {
        let axes = axes(Kind::SwitchPro, &[ABS_X, ABS_Y, ABS_RX, ABS_RY]);
        assert_eq!(axes.triggers, None);
        let live = decode(
            Kind::SwitchPro,
            &[],
            &axes,
            &[AbsInfo::default(); 0x40],
            |code| code == BTN_TL2,
            &[0; 0x40],
        );
        assert_eq!((live.left_trigger, live.right_trigger), (1.0, 0.0));
    }

    #[test]
    fn a_generic_pad_numbers_its_buttons_in_the_order_it_reports_them() {
        let found = Found {
            keys: vec![30, BTN_JOYSTICK, BTN_JOYSTICK + 1, BTN_JOYSTICK + 2],
            ..Found::default()
        };
        let numbered = numbered(&found);
        let live = decode(
            Kind::Generic,
            &numbered,
            &Axes::default(),
            &[AbsInfo::default(); 0x40],
            |code| code == BTN_JOYSTICK + 1,
            &[0; 0x40],
        );
        assert!(live.held.has(Part::Number(2)) && !live.held.has(Part::Number(1)));
    }

    #[test]
    fn every_part_has_its_own_bit() {
        let parts = Kind::PADS
            .iter()
            .flat_map(|kind| kind.parts().iter().map(|(part, _)| *part));
        let mut seen = std::collections::BTreeMap::new();
        for part in parts.chain((1..=12).map(Part::Number)) {
            let index = part.index();
            assert!(index < 128);
            assert!(
                seen.insert(index, part).is_none_or(|other| other == part),
                "{part:?}"
            );
        }
    }
}
