use config::{PadAction, PadLayout, Profile};

use crate::codes::*;
use crate::evdev::{AbsInfo, EV_ABS, EV_KEY, Event};
use crate::live::{Axes, axes, numbered};
use crate::shape::{pedal, steering, stick, trigger};
use crate::{Kind, Part};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sent {
    Pad(Event),
    Key(u16, i32),
    Action(PadAction),
}

pub struct Remap {
    kind: Kind,
    numbered: Vec<u16>,
    axes: Axes,
    infos: [AbsInfo; 0x40],
    values: [i32; 0x40],
}

impl Remap {
    pub fn new(kind: Kind, found: &crate::devices::Found, infos: [AbsInfo; 0x40]) -> Remap {
        Remap {
            kind,
            numbered: numbered(found),
            axes: axes(kind, &found.axes),
            values: infos.map(|info| info.value),
            infos,
        }
    }

    fn part(&self, code: u16) -> Option<Part> {
        self.kind.part_of(code).or_else(|| {
            let index = self.numbered.iter().position(|own| *own == code)?;
            (self.kind == Kind::Generic || self.kind.is_rig())
                .then(|| Part::Number(index as u8 + 1))
        })
    }

    pub fn event(&mut self, profile: &Profile, event: Event, sent: &mut Vec<Sent>) {
        match event.kind {
            EV_KEY => self.key(profile, event, sent),
            EV_ABS if usize::from(event.code) < self.values.len() => {
                self.values[usize::from(event.code)] = event.value;
                self.axis(profile, event, sent);
            }
            _ => sent.push(Sent::Pad(event)),
        }
    }

    fn key(&self, profile: &Profile, event: Event, sent: &mut Vec<Sent>) {
        let action = self
            .part(event.code)
            .and_then(|part| profile.buttons.get(&part.key()).copied())
            .unwrap_or_default();
        let code = match action {
            PadAction::Default if profile.layout == PadLayout::SouthIsB => swapped_face(event.code),
            PadAction::Default | PadAction::Handbrake => event.code,
            PadAction::Button(code) => code,
            PadAction::ShiftDown => BTN_GEAR_DOWN,
            PadAction::ShiftUp => BTN_GEAR_UP,
            PadAction::Key(code) | PadAction::Click(code) => {
                return sent.push(Sent::Key(code, event.value));
            }
            PadAction::Nothing => return,
            system => {
                if event.value == 1 {
                    sent.push(Sent::Action(system));
                }
                return;
            }
        };
        sent.push(Sent::Pad(Event::new(EV_KEY, code, event.value)));
    }

    fn offset(&self, code: u16) -> f32 {
        self.infos[usize::from(code)].offset(self.values[usize::from(code)])
    }

    fn level(&self, code: u16) -> f32 {
        self.infos[usize::from(code)].level(self.values[usize::from(code)])
    }

    fn send_offset(&self, code: u16, offset: f32, sent: &mut Vec<Sent>) {
        sent.push(Sent::Pad(Event::new(
            EV_ABS,
            code,
            self.infos[usize::from(code)].of_offset(offset),
        )));
    }

    fn send_level(&self, code: u16, level: f32, sent: &mut Vec<Sent>) {
        sent.push(Sent::Pad(Event::new(
            EV_ABS,
            code,
            self.infos[usize::from(code)].of_level(level),
        )));
    }

    fn axis(&self, profile: &Profile, event: Event, sent: &mut Vec<Sent>) {
        let code = event.code;
        for (pair, shape) in [
            (self.axes.left, &profile.left_stick),
            (self.axes.right, &profile.right_stick),
        ] {
            if let Some([x, y]) = pair.filter(|pair| pair.contains(&code)) {
                let (shaped_x, shaped_y) = stick((self.offset(x), self.offset(y)), shape);
                self.send_offset(x, shaped_x, sent);
                self.send_offset(y, shaped_y, sent);
                return;
            }
        }
        if self.axes.triggers.is_some_and(|pair| pair.contains(&code)) {
            return self.send_level(code, trigger(self.level(code), &profile.triggers), sent);
        }
        if self.axes.steering == Some(code) {
            let wheel = &profile.wheel;
            let offset = steering(
                self.offset(code) - wheel.center,
                wheel.dead_zone,
                wheel.curve,
                wheel.custom,
                wheel.invert,
            );
            return self.send_offset(code, offset.clamp(-1.0, 1.0), sent);
        }
        let pedals = &profile.pedals;
        let [throttle, brake, clutch] = self.axes.pedals;
        if pedals.combined
            && let (Some(throttle), Some(brake)) = (throttle, brake)
            && (code == throttle || code == brake)
        {
            let joined = pedal(self.level(throttle), &pedals.throttle)
                - pedal(self.level(brake), &pedals.brake);
            self.send_level(throttle, 0.5 + joined / 2.0, sent);
            return self.send_level(brake, 0.0, sent);
        }
        for (pedal_code, shape) in [
            (throttle, &pedals.throttle),
            (brake, &pedals.brake),
            (clutch, &pedals.clutch),
        ] {
            if pedal_code == Some(code) {
                return self.send_level(code, pedal(self.level(code), shape), sent);
            }
        }
        sent.push(Sent::Pad(event));
    }
}

fn swapped_face(code: u16) -> u16 {
    match code {
        BTN_SOUTH => BTN_EAST,
        BTN_EAST => BTN_SOUTH,
        BTN_NORTH => BTN_WEST,
        BTN_WEST => BTN_NORTH,
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::Found;
    use crate::evdev::Id;

    fn pad(kind: Kind, keys: &[u16], axes: &[u16]) -> Remap {
        let found = Found {
            keys: keys.to_vec(),
            axes: axes.to_vec(),
            id: Id::default(),
            ..Found::default()
        };
        let mut infos = [AbsInfo::range(-32768, 32767); 0x40];
        for code in [ABS_Z, ABS_RZ, ABS_GAS, ABS_BRAKE, ABS_THROTTLE] {
            infos[usize::from(code)] = AbsInfo::range(0, 1023);
        }
        Remap::new(kind, &found, infos)
    }

    fn run(remap: &mut Remap, profile: &Profile, events: &[Event]) -> Vec<Sent> {
        let mut sent = Vec::new();
        for event in events {
            remap.event(profile, *event, &mut sent);
        }
        sent
    }

    #[test]
    fn a_button_given_a_key_presses_the_key_and_nothing_on_the_pad() {
        let mut profile = Profile::default();
        profile
            .buttons
            .insert(Part::South.key(), PadAction::Key(30));
        let mut remap = pad(Kind::XboxOne, &[BTN_SOUTH], &[]);
        assert_eq!(
            run(&mut remap, &profile, &[Event::new(EV_KEY, BTN_SOUTH, 1)]),
            [Sent::Key(30, 1)]
        );
    }

    #[test]
    fn a_button_given_another_button_sends_that_one_and_nothing_sends_nothing() {
        let mut profile = Profile::default();
        profile
            .buttons
            .insert(Part::South.key(), PadAction::Button(BTN_EAST));
        profile
            .buttons
            .insert(Part::North.key(), PadAction::Nothing);
        let mut remap = pad(Kind::XboxOne, &[BTN_SOUTH, BTN_EAST, BTN_WEST], &[]);
        let sent = run(
            &mut remap,
            &profile,
            &[
                Event::new(EV_KEY, BTN_SOUTH, 1),
                Event::new(EV_KEY, BTN_WEST, 1),
            ],
        );
        assert_eq!(sent, [Sent::Pad(Event::new(EV_KEY, BTN_EAST, 1))]);
    }

    #[test]
    fn a_system_action_fires_once_on_press_and_not_on_release() {
        let mut profile = Profile::default();
        profile.buttons.insert(Part::Home.key(), PadAction::Haibara);
        let mut remap = pad(Kind::XboxOne, &[BTN_MODE], &[]);
        let sent = run(
            &mut remap,
            &profile,
            &[
                Event::new(EV_KEY, BTN_MODE, 1),
                Event::new(EV_KEY, BTN_MODE, 0),
            ],
        );
        assert_eq!(sent, [Sent::Action(PadAction::Haibara)]);
    }

    #[test]
    fn the_nintendo_layout_swaps_the_face_buttons_only_when_asked() {
        let mut profile = Profile::default();
        let mut remap = pad(Kind::SwitchPro, &[BTN_SOUTH, BTN_EAST], &[]);
        assert_eq!(
            run(&mut remap, &profile, &[Event::new(EV_KEY, BTN_SOUTH, 1)]),
            [Sent::Pad(Event::new(EV_KEY, BTN_SOUTH, 1))]
        );
        profile.layout = PadLayout::SouthIsB;
        assert_eq!(
            run(&mut remap, &profile, &[Event::new(EV_KEY, BTN_SOUTH, 1)]),
            [Sent::Pad(Event::new(EV_KEY, BTN_EAST, 1))]
        );
    }

    #[test]
    fn a_stick_inside_its_dead_zone_reads_centred_on_both_axes() {
        let profile = Profile::default();
        let mut remap = pad(Kind::XboxOne, &[], &[ABS_X, ABS_Y, ABS_RX, ABS_RY]);
        let centre = AbsInfo::range(-32768, 32767).of_offset(0.0);
        let sent = run(&mut remap, &profile, &[Event::new(EV_ABS, ABS_X, 1500)]);
        assert_eq!(
            sent,
            [
                Sent::Pad(Event::new(EV_ABS, ABS_X, centre)),
                Sent::Pad(Event::new(EV_ABS, ABS_Y, centre))
            ]
        );
    }

    #[test]
    fn a_stick_pushed_past_the_outer_zone_reaches_the_end() {
        let profile = Profile::default();
        let mut remap = pad(Kind::XboxOne, &[], &[ABS_X, ABS_Y, ABS_RX, ABS_RY]);
        let sent = run(&mut remap, &profile, &[Event::new(EV_ABS, ABS_X, 32000)]);
        assert_eq!(sent[0], Sent::Pad(Event::new(EV_ABS, ABS_X, 32767)));
    }

    #[test]
    fn combined_pedals_put_throttle_minus_brake_on_one_axis() {
        let mut profile = Profile::default();
        profile.pedals.combined = true;
        profile.pedals.brake = profile.pedals.throttle;
        let mut remap = pad(Kind::Pedals, &[], &[ABS_GAS, ABS_BRAKE]);
        let sent = run(&mut remap, &profile, &[Event::new(EV_ABS, ABS_BRAKE, 1023)]);
        assert_eq!(
            sent,
            [
                Sent::Pad(Event::new(EV_ABS, ABS_GAS, 0)),
                Sent::Pad(Event::new(EV_ABS, ABS_BRAKE, 0))
            ]
        );
    }

    #[test]
    fn the_wheel_centre_moves_where_the_steering_reads_zero() {
        let mut profile = Profile::default();
        profile.wheel.center = 0.25;
        let mut remap = pad(Kind::Wheel, &[], &[ABS_X]);
        let quarter = AbsInfo::range(-32768, 32767).of_offset(0.25);
        let sent = run(&mut remap, &profile, &[Event::new(EV_ABS, ABS_X, quarter)]);
        assert_eq!(
            sent,
            [Sent::Pad(Event::new(
                EV_ABS,
                ABS_X,
                AbsInfo::range(-32768, 32767).of_offset(0.0)
            ))]
        );
    }
}
