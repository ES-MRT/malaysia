use crate::Kind;
use crate::codes::{ABS_BRAKE, ABS_RZ, ABS_Y, ABS_Z, BTN_TRIGGER_HAPPY1};
use crate::devices::{Controller, Found};
use crate::live::{axes_of, numbered};

const LAST_BUTTON: u16 = 0x2fe;
const PEDALS_OF_A_WHEEL: [u16; 3] = [ABS_Z, ABS_RZ, ABS_Y];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub keys: Vec<(u16, u16)>,
    pub axes: Vec<(u16, u16)>,
}

impl Place {
    pub fn key(&self, code: u16) -> Option<u16> {
        found_in(&self.keys, code)
    }

    pub fn axis(&self, code: u16) -> Option<u16> {
        found_in(&self.axes, code)
    }
}

fn found_in(pairs: &[(u16, u16)], code: u16) -> Option<u16> {
    pairs
        .iter()
        .find(|(own, _)| *own == code)
        .map(|(_, offered)| *offered)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Offered {
    pub keys: Vec<u16>,
    pub axes: Vec<u16>,
}

impl Offered {
    pub fn place(&mut self, base: &Found, part: &Controller) -> Option<Place> {
        let buttons = match part.kind {
            Kind::Pedals => Vec::new(),
            _ => numbered(&part.main),
        };
        let highest = self.keys.iter().copied().max().unwrap_or_default();
        let first = highest.max(BTN_TRIGGER_HAPPY1 - 1) + 1;
        if usize::from(first) + buttons.len() > usize::from(LAST_BUTTON) + 1 {
            return None;
        }
        let keys: Vec<(u16, u16)> = buttons.into_iter().zip(first..).collect();
        let mut offered = self.clone();
        offered.keys.extend(keys.iter().map(|(_, code)| *code));
        let axes = match part.kind {
            Kind::Pedals => {
                let wheel = axes_of(Kind::Wheel, base).pedals;
                let pedals = axes_of(Kind::Pedals, &part.main).pedals;
                let mut axes = Vec::new();
                for (which, own) in pedals.into_iter().enumerate() {
                    let Some(own) = own else { continue };
                    let usual =
                        Some(PEDALS_OF_A_WHEEL[which]).filter(|code| !offered.axes.contains(code));
                    axes.push((
                        own,
                        match wheel[which].or(usual) {
                            Some(code) => offered.with_axis(code),
                            None => offered.spare_axis()?,
                        },
                    ));
                }
                axes
            }
            Kind::Handbrake => match part.main.axes.iter().find(|code| **code <= ABS_BRAKE) {
                Some(lever) => vec![(*lever, offered.spare_axis()?)],
                None => Vec::new(),
            },
            _ => Vec::new(),
        };
        *self = offered;
        Some(Place { keys, axes })
    }

    pub fn spare_axis(&mut self) -> Option<u16> {
        let last = self
            .axes
            .iter()
            .copied()
            .filter(|code| *code <= ABS_BRAKE)
            .max()
            .unwrap_or_default();
        let spare = (last + 1..=ABS_BRAKE)
            .chain(0..=last)
            .find(|code| !self.axes.contains(code))?;
        Some(self.with_axis(spare))
    }

    fn with_axis(&mut self, code: u16) -> u16 {
        if !self.axes.contains(&code) {
            self.axes.push(code);
        }
        code
    }
}

pub fn joined(present: Vec<Controller>, wanted: impl Fn(&str) -> bool) -> [Vec<Controller>; 2] {
    let wheel = present
        .iter()
        .find(|controller| controller.kind == Kind::Wheel)
        .is_some_and(|wheel| wanted(&wheel.key));
    let (alone, parts) = present.into_iter().partition(|controller| {
        !wheel || controller.kind == Kind::Wheel || !controller.kind.is_rig()
    });
    [alone, parts]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codes::*;
    use crate::evdev::Id;

    fn device(kind: Kind, keys: Vec<u16>, axes: &[u16]) -> Controller {
        Controller {
            kind,
            key: format!("{kind:?}"),
            main: Found {
                keys,
                axes: axes.to_vec(),
                ..Found::default()
            },
            touchpad: None,
            motion: None,
        }
    }

    fn offered(base: &Controller) -> Offered {
        Offered {
            keys: base.main.keys.clone(),
            axes: base.main.axes.clone(),
        }
    }

    fn g29() -> Controller {
        let mut wheel = device(
            Kind::Wheel,
            (BTN_JOYSTICK..BTN_JOYSTICK + 16)
                .chain(BTN_TRIGGER_HAPPY1..BTN_TRIGGER_HAPPY1 + 9)
                .collect(),
            &[ABS_X, ABS_Y, ABS_Z, ABS_RZ, ABS_HAT0X, ABS_HAT0Y],
        );
        wheel.main.id = Id {
            vendor: 0x046d,
            product: 0xc24f,
            ..Id::default()
        };
        wheel
    }

    #[test]
    fn separate_pedals_take_the_places_the_wheel_already_has_for_them() {
        let wheel = g29();
        let mut copy = offered(&wheel);
        let pedals = device(Kind::Pedals, Vec::new(), &[ABS_GAS, ABS_BRAKE, ABS_RUDDER]);
        let place = copy.place(&wheel.main, &pedals).unwrap();
        assert_eq!(
            place.axes,
            [(ABS_GAS, ABS_Z), (ABS_BRAKE, ABS_RZ), (ABS_RUDDER, ABS_Y)]
        );
        assert_eq!(copy, offered(&wheel));
    }

    #[test]
    fn a_wheel_with_no_pedals_of_its_own_gains_them_where_games_look_on_a_logitech() {
        let wheel = device(Kind::Wheel, vec![BTN_JOYSTICK], &[ABS_X]);
        let mut copy = offered(&wheel);
        let pedals = device(Kind::Pedals, Vec::new(), &[ABS_X, ABS_Y, ABS_Z, ABS_RZ]);
        let place = copy.place(&wheel.main, &pedals).unwrap();
        assert_eq!(
            place.axes,
            [(ABS_Z, ABS_Z), (ABS_RZ, ABS_RZ), (ABS_Y, ABS_Y)]
        );
    }

    #[test]
    fn a_shifter_and_a_handbrake_come_after_everything_the_wheel_has_so_its_numbers_stay() {
        let wheel = g29();
        let mut copy = offered(&wheel);
        let shifter = device(
            Kind::Shifter,
            (BTN_TRIGGER_HAPPY1..BTN_TRIGGER_HAPPY1 + 7).collect(),
            &[ABS_X],
        );
        let handbrake = device(Kind::Handbrake, vec![BTN_JOYSTICK], &[ABS_Y]);
        let gears = copy.place(&wheel.main, &shifter).unwrap();
        let brake = copy.place(&wheel.main, &handbrake).unwrap();
        let last = BTN_TRIGGER_HAPPY1 + 8;
        assert_eq!(gears.key(BTN_TRIGGER_HAPPY1), Some(last + 1));
        assert_eq!(gears.key(BTN_TRIGGER_HAPPY1 + 6), Some(last + 7));
        assert!(gears.axes.is_empty());
        assert_eq!(brake.key(BTN_JOYSTICK), Some(last + 8));
        assert_eq!(brake.axis(ABS_Y), Some(ABS_THROTTLE));
        assert!(copy.keys.starts_with(&wheel.main.keys));
    }

    #[test]
    fn a_part_that_does_not_fit_is_refused_and_nothing_is_reserved_for_it() {
        let wheel = device(Kind::Wheel, vec![LAST_BUTTON - 1], &[ABS_X]);
        let mut copy = offered(&wheel);
        let shifter = device(Kind::Shifter, vec![BTN_JOYSTICK, BTN_THUMB], &[]);
        assert_eq!(copy.place(&wheel.main, &shifter), None);
        assert_eq!(copy, offered(&wheel));
    }

    #[test]
    fn parts_join_only_a_wheel_that_wants_them_and_gamepads_never_do() {
        let rig = || {
            vec![
                device(Kind::Pedals, Vec::new(), &[]),
                g29(),
                device(Kind::XboxOne, Vec::new(), &[]),
            ]
        };
        let kinds = |controllers: &[Controller]| -> Vec<Kind> {
            controllers
                .iter()
                .map(|controller| controller.kind)
                .collect()
        };
        let [alone, parts] = joined(rig(), |_| true);
        assert_eq!(kinds(&alone), [Kind::Wheel, Kind::XboxOne]);
        assert_eq!(kinds(&parts), [Kind::Pedals]);
        assert!(joined(rig(), |_| false)[1].is_empty());
        let without_wheel = vec![device(Kind::Pedals, Vec::new(), &[])];
        assert!(joined(without_wheel, |_| true)[1].is_empty());
    }
}
