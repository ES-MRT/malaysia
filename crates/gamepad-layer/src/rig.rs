use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::time::Duration;

use config::{GameControllers, HandbrakeKind, Profile, Shifter};
use gamepads::Kind;
use gamepads::codes::{BTN_GEAR_DOWN, BTN_GEAR_UP};
use gamepads::devices::Controller;
use gamepads::evdev::{ABS_COUNT, AbsInfo, Device, EV_ABS, EV_KEY, EV_SYN, Event};
use gamepads::force::{ROOM_PAST_THE_STOP, stop_at_the_end};
use gamepads::gearbox::{Drive, Gearbox, Moved};
use gamepads::live::numbered;
use gamepads::remap::{BRAKE, CLUTCH, Remap, Sent, THROTTLE};
use gamepads::rig::{Offered, Place};

use crate::forces::Forces;

const CREEP: f32 = 0.1;
const PULLED: f32 = 0.5;
const LET_GO: f32 = 0.4;

struct Part {
    controller: Controller,
    real: Device,
    infos: [AbsInfo; ABS_COUNT],
    remap: Remap,
    place: Place,
    held: Vec<u16>,
}

struct Known {
    key: String,
    place: Option<Place>,
    rests: [Option<bool>; ABS_COUNT],
}

pub struct Rig {
    base: Controller,
    pub offered: Offered,
    pub infos: [AbsInfo; ABS_COUNT],
    copied: usize,
    known: Vec<Known>,
    parts: Vec<Part>,
    plain: Profile,
    lever: Option<Lever>,
    handbrake: Option<u16>,
    pulled: bool,
    clutch: Option<u16>,
    gearbox: Gearbox,
    moved: Moved,
    drive: Drive,
    held: [Option<u16>; 4],
    pressed: [Option<i32>; 3],
    driver_degrees: Option<u16>,
    heard: Vec<Sent>,
    pub forces: Forces,
}

struct Lever {
    part: Option<usize>,
    buttons: [Option<u16>; 8],
    offered: [Option<u16>; 8],
}

impl Rig {
    pub fn new(
        base: &Controller,
        keys: &[u16],
        infos: &[AbsInfo; ABS_COUNT],
        effects: &[u16],
    ) -> Rig {
        Rig {
            base: base.clone(),
            offered: Offered {
                keys: keys.to_vec(),
                axes: base.main.axes.clone(),
            },
            infos: *infos,
            copied: keys.len() + base.main.axes.len(),
            known: Vec::new(),
            parts: Vec::new(),
            plain: Profile::default(),
            lever: None,
            handbrake: None,
            pulled: false,
            clutch: None,
            gearbox: Gearbox::default(),
            moved: Moved::default(),
            drive: Drive::default(),
            held: [None; 4],
            pressed: [None; 3],
            driver_degrees: None,
            heard: Vec::new(),
            forces: Forces::new(effects.to_vec()),
        }
    }

    pub fn files(&self) -> impl Iterator<Item = RawFd> + '_ {
        self.parts.iter().map(|part| part.real.file().as_raw_fd())
    }

    pub fn outgrown(&self) -> bool {
        self.offered.keys.len() + self.offered.axes.len() > self.copied
    }

    pub fn copied_again(&mut self) {
        self.copied = self.offered.keys.len() + self.offered.axes.len();
        self.held = [None; 4];
        self.forces.forget_the_game();
    }

    pub fn takes(&mut self, part: &Controller) -> bool {
        if let Some(known) = self.known.iter().find(|known| known.key == part.key) {
            return known.place.is_some();
        }
        let place = self.offered.place(&self.base.main, part);
        let taken = place.is_some();
        self.known.push(Known {
            key: part.key.clone(),
            place,
            rests: [None; ABS_COUNT],
        });
        taken
    }

    pub fn has(&self, controller: &Controller) -> bool {
        self.parts.iter().any(|part| part.controller == *controller)
    }

    pub fn keep(
        &mut self,
        present: &[Controller],
        profile: &Profile,
        base: &Remap,
        now: Duration,
        sent: &mut Vec<Sent>,
    ) {
        while let Some(index) = self
            .parts
            .iter()
            .position(|part| !present.contains(&part.controller))
        {
            self.let_go(index, profile, base, now, sent);
        }
    }

    fn let_go(
        &mut self,
        index: usize,
        profile: &Profile,
        base: &Remap,
        now: Duration,
        sent: &mut Vec<Sent>,
    ) {
        let part = &self.parts[index];
        let released = part.held.iter().map(|code| (EV_KEY, *code, 0));
        let rested = part.place.axes.iter().map(|(own, code)| {
            let info = part.infos[usize::from(*own)];
            let pedal = part
                .remap
                .axes()
                .pedals
                .iter()
                .position(|pedal| *pedal == Some(*own));
            let rest = match pedal {
                Some(THROTTLE) if profile.pedals.combined => info.of_level(0.5),
                Some(which) => part
                    .remap
                    .value_when_pressed(&profile.pedals, which, 0.0)
                    .unwrap_or(info.minimum),
                None if part.remap.rests_high(*own) => info.maximum,
                None => info.minimum,
            };
            let rest = self.offered_value(index, Event::new(EV_ABS, *own, rest), base);
            (EV_ABS, *code, rest)
        });
        sent.extend(
            released
                .chain(rested)
                .map(|(kind, code, value)| Sent::Pad(Event::new(kind, code, value))),
        );
        let part = self.parts.remove(index);
        let key = &part.controller.key;
        if let Some(known) = self.known.iter_mut().find(|known| known.key == *key) {
            known.rests = part.remap.rests;
        }
        match part.controller.kind {
            Kind::Shifter => self.moved.lever = None,
            Kind::Pedals => self.pressed = [None; 3],
            _ => self.pulled = false,
        }
        self.lever = self.lever_of(&profile.shifter);
        self.settle(profile, base, now, sent);
        sent.push(Sent::Pad(Event::new(EV_SYN, 0, 0)));
    }

    pub fn join(&mut self, controller: Controller, now: Duration) -> io::Result<()> {
        let real = Device::open(controller.main.path(), false)?;
        let infos = crate::ranges(&real, &controller.main.axes)?;
        real.grab(true)?;
        self.add(controller, real, infos, now);
        Ok(())
    }

    fn add(
        &mut self,
        controller: Controller,
        real: Device,
        infos: [AbsInfo; ABS_COUNT],
        now: Duration,
    ) {
        let known = self.known.iter().find(|known| known.key == controller.key);
        let place = known
            .and_then(|known| known.place.clone())
            .unwrap_or_default();
        let mut remap = Remap::new(controller.kind, &controller.main, infos);
        remap.used_at = now;
        for (rest, before) in remap
            .rests
            .iter_mut()
            .zip(known.iter().flat_map(|known| known.rests))
        {
            *rest = before.or(*rest);
        }
        for (own, code) in &place.axes {
            let offered = &mut self.infos[usize::from(*code)];
            if offered.minimum == offered.maximum {
                *offered = infos[usize::from(*own)];
            }
        }
        self.parts.push(Part {
            controller,
            real,
            infos,
            remap,
            place,
            held: Vec::new(),
        });
    }

    pub fn shape(&mut self, real: &Device, remap: &mut Remap, profile: &Profile) {
        self.plain = Profile {
            pedals: profile.pedals,
            ..Profile::default()
        };
        self.forces.reshape();
        self.steer(remap, profile);
        let shifter = &profile.shifter;
        self.lever = self.lever_of(shifter);
        self.moved.lever = self.lever.as_ref().map(|lever| {
            let device = lever.part.map_or(real, |index| &self.parts[index].real);
            let held = device.held().unwrap_or_default();
            lever
                .buttons
                .iter()
                .enumerate()
                .filter(|(_, code)| code.is_some_and(|code| held.has(code)))
                .fold(0, |bits, (slot, _)| bits | 1 << slot)
        });
        self.handbrake = numbered(&self.base.main)
            .get(usize::from(shifter.handbrake_button).wrapping_sub(1))
            .copied();
        if profile.pedals.automatic_clutch
            && self.base.kind == Kind::Wheel
            && self.pedal_code(remap, CLUTCH).is_none()
        {
            self.clutch = self.offered.spare_axis();
            if let Some(code) = self.clutch {
                self.infos[usize::from(code)] = AbsInfo::range(0, 1023);
            }
        }
    }

    fn lever_of(&self, shifter: &Shifter) -> Option<Lever> {
        let part = self
            .parts
            .iter()
            .position(|part| part.controller.kind == Kind::Shifter && !shifter.gears_on_wheel);
        let in_the_base = match self.base.kind {
            Kind::Wheel => shifter.gears_on_wheel,
            kind => kind == Kind::Shifter,
        };
        if part.is_none() && !in_the_base {
            return None;
        }
        let found = part.map_or(&self.base, |index| &self.parts[index].controller);
        let numbered = numbered(&found.main);
        let buttons = shifter
            .gear_buttons
            .map(|number| numbered.get(usize::from(number).wrapping_sub(1)).copied());
        let offered = buttons.map(|code| match part {
            Some(index) => self.parts[index].place.key(code?),
            None => code,
        });
        Some(Lever {
            part,
            buttons,
            offered,
        })
    }

    fn steer(&mut self, remap: &mut Remap, profile: &Profile) {
        let wheel = &profile.wheel;
        remap.turns = 1.0;
        self.driver_degrees = None;
        if self.base.kind != Kind::Wheel || wheel.game_chooses {
            return;
        }
        let main = &self.base.main;
        let past = wheel.rotation + ROOM_PAST_THE_STOP;
        let _ = main.set_rotation(if wheel.soft_stop {
            past
        } else {
            wheel.rotation
        });
        if wheel.soft_stop && main.rotation().is_some_and(|degrees| degrees < past) {
            let _ = main.set_rotation(wheel.rotation);
        }
        let Some(degrees) = main.rotation() else {
            return;
        };
        remap.turns = (f32::from(degrees) / f32::from(wheel.rotation)).max(1.0);
        self.driver_degrees = wheel.soft_stop.then_some(degrees);
    }

    pub fn read(
        &mut self,
        settings: &GameControllers,
        profile: &Profile,
        base: &Remap,
        now: Duration,
        sent: &mut Vec<Sent>,
    ) {
        let mut events = [Event::default(); 64];
        let mut gone = None;
        for index in 0..self.parts.len() {
            loop {
                let read = match self.parts[index].real.read_into(&mut events) {
                    Ok(0) => break,
                    Ok(read) => read,
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        gone = Some(index);
                        break;
                    }
                };
                let mut heard = std::mem::take(&mut self.heard);
                for event in &events[..read] {
                    let remap = &mut self.parts[index].remap;
                    remap.event(settings, &self.plain, *event, now, &mut heard);
                }
                self.pass(Some(index), &mut heard, profile, base, now, sent);
                self.heard = heard;
            }
        }
        if let Some(index) = gone {
            self.let_go(index, profile, base, now, sent);
        }
    }

    pub fn follow_time(
        &mut self,
        profile: &Profile,
        base: &Remap,
        now: Duration,
        sent: &mut Vec<Sent>,
    ) {
        let before = sent.len();
        self.settle(profile, base, now, sent);
        if sent.len() > before {
            sent.push(Sent::Pad(Event::new(EV_SYN, 0, 0)));
        }
    }

    pub fn pass_own(
        &mut self,
        profile: &Profile,
        base: &Remap,
        now: Duration,
        sent: &mut Vec<Sent>,
    ) {
        let mut passed = std::mem::take(&mut self.heard);
        std::mem::swap(&mut passed, sent);
        self.pass(None, &mut passed, profile, base, now, sent);
        self.heard = passed;
    }

    fn pass(
        &mut self,
        from: Option<usize>,
        heard: &mut Vec<Sent>,
        profile: &Profile,
        base: &Remap,
        now: Duration,
        sent: &mut Vec<Sent>,
    ) {
        for message in heard.drain(..) {
            let Sent::Pad(event) = message else {
                sent.push(message);
                continue;
            };
            match event.kind {
                EV_KEY => self.key(from, event, sent),
                EV_ABS => self.axis(from, event, profile, base, sent),
                EV_SYN => {
                    self.settle(profile, base, now, sent);
                    sent.push(message);
                }
                _ if from.is_none() => sent.push(message),
                _ => {}
            }
        }
    }

    fn key(&mut self, from: Option<usize>, event: Event, sent: &mut Vec<Sent>) {
        let pressed = event.value != 0;
        let slot = self
            .lever
            .as_ref()
            .filter(|lever| lever.part == from)
            .and_then(|lever| {
                lever
                    .buttons
                    .iter()
                    .position(|code| *code == Some(event.code))
            });
        if let Some(slot) = slot {
            let held = self.moved.lever.get_or_insert_default();
            *held = *held & !(1 << slot) | u8::from(pressed) << slot;
            return;
        }
        match (from, event.code) {
            (None, BTN_GEAR_UP) => self.moved.up = pressed,
            (None, BTN_GEAR_DOWN) => self.moved.down = pressed,
            (None, _) => sent.push(Sent::Pad(event)),
            (Some(index), code) => {
                let part = &mut self.parts[index];
                let Some(code) = part.place.key(code) else {
                    return;
                };
                part.held.retain(|held| *held != code);
                if pressed {
                    part.held.push(code);
                }
                sent.push(Sent::Pad(Event::new(EV_KEY, code, event.value)));
            }
        }
    }

    fn axis(
        &mut self,
        from: Option<usize>,
        event: Event,
        profile: &Profile,
        base: &Remap,
        sent: &mut Vec<Sent>,
    ) {
        let (code, value) = match from {
            None if self.fed_by_a_part(event.code) => return,
            None => (event.code, event.value),
            Some(index) => {
                let part = &self.parts[index];
                let Some(code) = part.place.axis(event.code) else {
                    return;
                };
                if part.controller.kind == Kind::Handbrake
                    && profile.shifter.handbrake_kind == HandbrakeKind::Button
                    && self.handbrake.is_some()
                {
                    let level = part.infos[usize::from(event.code)].level(event.value);
                    let pulled = match part.remap.rests_high(event.code) {
                        true => 1.0 - level,
                        false => level,
                    };
                    self.pulled = pulled > if self.pulled { LET_GO } else { PULLED };
                    return;
                }
                (code, self.offered_value(index, event, base))
            }
        };
        for which in [THROTTLE, CLUTCH] {
            if self.pedal_code(base, which) == Some(code) {
                self.pressed[which] = Some(value);
                let value = self.held_down(profile, base, which, value);
                return sent.push(Sent::Pad(Event::new(EV_ABS, code, value)));
            }
        }
        sent.push(Sent::Pad(Event::new(EV_ABS, code, value)));
    }

    fn fed_by_a_part(&self, code: u16) -> bool {
        self.parts
            .iter()
            .any(|part| part.place.axes.iter().any(|(_, offered)| *offered == code))
    }

    fn offered_value(&self, index: usize, event: Event, base: &Remap) -> i32 {
        let part = &self.parts[index];
        let Some(code) = part.place.axis(event.code) else {
            return event.value;
        };
        let level = part.infos[usize::from(event.code)].level(event.value);
        let turned_round = self.base.main.axes.contains(&code)
            && base.rests_high(code) != part.remap.rests_high(event.code);
        self.infos[usize::from(code)].of_level(match turned_round {
            true => 1.0 - level,
            false => level,
        })
    }

    fn pedals_with(&self, which: usize) -> Option<usize> {
        self.parts
            .iter()
            .position(|part| part.remap.axes().pedals[which].is_some())
    }

    fn pedal_code(&self, base: &Remap, which: usize) -> Option<u16> {
        match self.pedals_with(which) {
            Some(index) => {
                let part = &self.parts[index];
                part.place.axis(part.remap.axes().pedals[which]?)
            }
            None => base.axes().pedals[which].or(self.clutch.filter(|_| which == CLUTCH)),
        }
    }

    fn pedal_value(
        &self,
        profile: &Profile,
        base: &Remap,
        which: usize,
        pressed: f32,
    ) -> Option<i32> {
        let pedals = &profile.pedals;
        if let Some(index) = self.pedals_with(which) {
            let remap = &self.parts[index].remap;
            let value = remap.value_when_pressed(pedals, which, pressed)?;
            let event = Event::new(EV_ABS, remap.axes().pedals[which]?, value);
            return Some(self.offered_value(index, event, base));
        }
        base.value_when_pressed(pedals, which, pressed).or_else(|| {
            let code = self.clutch.filter(|_| which == CLUTCH)?;
            Some(self.infos[usize::from(code)].of_level(pressed))
        })
    }

    fn held_down(&self, profile: &Profile, base: &Remap, which: usize, value: i32) -> i32 {
        let pressed = match which {
            CLUTCH if self.drive.clutch => 1.0,
            THROTTLE if self.drive.creep => CREEP,
            _ => return value,
        };
        let at = |pressed| self.pedal_value(profile, base, which, pressed);
        let (Some(rest), Some(full)) = (at(0.0), at(1.0)) else {
            return value;
        };
        let held = rest + ((full - rest) as f32 * pressed).round() as i32;
        match full >= rest {
            true => value.max(held),
            false => value.min(held),
        }
    }

    fn settle(&mut self, profile: &Profile, base: &Remap, now: Duration, sent: &mut Vec<Sent>) {
        let pressed = |which| {
            self.pedals_with(which)
                .map_or(base, |index| &self.parts[index].remap)
                .pressed(&profile.pedals, which)
        };
        (self.moved.clutch, self.moved.brake) = (pressed(CLUTCH), pressed(BRAKE));
        let mut drive = self
            .gearbox
            .drive(&profile.shifter, &profile.pedals, self.moved, now);
        drive.handbrake |= self.pulled;
        drive.creep &= !profile.pedals.combined;
        let before = std::mem::replace(&mut self.drive, drive);
        for (which, changed) in [
            (CLUTCH, before.clutch != drive.clutch),
            (THROTTLE, before.creep != drive.creep),
        ] {
            let Some(code) = self.pedal_code(base, which).filter(|_| changed) else {
                continue;
            };
            let resting = self.pressed[which].or(self.pedal_value(profile, base, which, 0.0));
            if let Some(value) = resting {
                let value = self.held_down(profile, base, which, value);
                sent.push(Sent::Pad(Event::new(EV_ABS, code, value)));
            }
        }
        let gear = drive
            .gear
            .and_then(|gear| self.lever.as_ref()?.offered[gear]);
        let held = [
            gear,
            drive.up.then_some(BTN_GEAR_UP),
            drive.down.then_some(BTN_GEAR_DOWN),
            self.handbrake.filter(|_| drive.handbrake),
        ];
        for (before, now) in self.held.iter_mut().zip(held) {
            if *before == now {
                continue;
            }
            for (code, pressed) in [(std::mem::replace(before, now), 0), (now, 1)] {
                if let Some(code) = code {
                    sent.push(Sent::Pad(Event::new(EV_KEY, code, pressed)));
                }
            }
        }
    }

    pub fn moving(&self, profile: &Profile) -> bool {
        self.gearbox.shifting() || self.forces.moving(&profile.force)
    }

    pub fn push(&mut self, real: &Device, profile: &Profile, base: &Remap, now: Duration) {
        let stop = self
            .driver_degrees
            .zip(base.turned(profile))
            .map_or(0.0, |(degrees, turned)| {
                stop_at_the_end(turned, degrees, profile.wheel.rotation)
            });
        self.forces.tick(real, &profile.force, stop, now);
    }

    pub fn end(&mut self, real: &Device, profile: &Profile) {
        self.forces.end(real);
        if self.driver_degrees.is_some() {
            let _ = self.base.main.set_rotation(profile.wheel.rotation);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use gamepads::codes::*;
    use gamepads::devices::{DEVICES, Found, found};
    use gamepads::evdev::{FF_CONSTANT, FF_GAIN};
    use gamepads::force::towards_the_right;
    use gamepads::uinput::{Blueprint, Request, Virtual};

    const BUTTONS: u16 = 10;
    const FIRST_GEAR: u16 = BTN_TRIGGER_HAPPY1;
    const HANDBRAKE: u16 = BTN_JOYSTICK + 5;

    struct Bench {
        rig: Rig,
        base: Remap,
        profile: Profile,
        now: Duration,
    }

    fn silent() -> Device {
        Device::from_file(std::fs::File::open("/dev/null").unwrap())
    }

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

    fn infos(axes: &[u16], maximum: i32) -> [AbsInfo; ABS_COUNT] {
        let mut infos = [AbsInfo::default(); ABS_COUNT];
        for code in axes {
            infos[usize::from(*code)] = AbsInfo::range(0, maximum);
        }
        infos
    }

    fn pedals() -> Controller {
        let axes = [ABS_GAS, ABS_BRAKE, ABS_RUDDER];
        device(Kind::Pedals, Vec::new(), &axes)
    }

    impl Bench {
        fn of(profile: Profile) -> Bench {
            let keys: Vec<u16> = [BTN_GEAR_DOWN, BTN_GEAR_UP]
                .into_iter()
                .chain(BTN_JOYSTICK..BTN_JOYSTICK + BUTTONS)
                .collect();
            let axes = [ABS_X, ABS_Z, ABS_RZ];
            let wheel = device(Kind::Wheel, keys.clone(), &axes);
            let ranges = infos(&axes, 255);
            let mut bench = Bench {
                rig: Rig::new(&wheel, &keys, &ranges, &[]),
                base: Remap::new(Kind::Wheel, &wheel.main, ranges),
                profile,
                now: Duration::from_secs(1),
            };
            bench.plug(pedals());
            bench.plug(device(
                Kind::Shifter,
                (FIRST_GEAR..FIRST_GEAR + 7).collect(),
                &[],
            ));
            bench.plug(device(Kind::Handbrake, vec![BTN_JOYSTICK], &[ABS_Y]));
            for code in [ABS_GAS, ABS_BRAKE, ABS_RUDDER] {
                bench.does(Kind::Pedals, pushed(code, 1));
                bench.does(Kind::Pedals, pushed(code, 0));
            }
            bench
        }

        fn plug(&mut self, controller: Controller) {
            assert!(self.rig.takes(&controller));
            let own = infos(&controller.main.axes, 1000);
            self.rig.add(controller, silent(), own, self.now);
            self.rig.shape(&silent(), &mut self.base, &self.profile);
        }

        fn part(&self, kind: Kind) -> usize {
            let parts = &self.rig.parts;
            parts
                .iter()
                .position(|part| part.controller.kind == kind)
                .unwrap()
        }

        fn does(&mut self, kind: Kind, event: Event) -> Vec<(u16, i32)> {
            let index = self.part(kind);
            let settings = GameControllers::default();
            let (mut heard, mut sent) = (Vec::new(), Vec::new());
            for event in [event, Event::new(EV_SYN, 0, 0)] {
                let remap = &mut self.rig.parts[index].remap;
                remap.event(&settings, &self.rig.plain, event, self.now, &mut heard);
            }
            self.rig.pass(
                Some(index),
                &mut heard,
                &self.profile,
                &self.base,
                self.now,
                &mut sent,
            );
            told(sent)
        }

        fn after(&mut self, millis: u64) -> Vec<(u16, i32)> {
            self.now += Duration::from_millis(millis);
            let mut sent = Vec::new();
            self.rig
                .follow_time(&self.profile, &self.base, self.now, &mut sent);
            told(sent)
        }

        fn unplug(&mut self, kind: Kind) -> Vec<(u16, i32)> {
            let index = self.part(kind);
            let mut sent = Vec::new();
            self.rig
                .let_go(index, &self.profile, &self.base, self.now, &mut sent);
            told(sent)
        }
    }

    fn told(sent: Vec<Sent>) -> Vec<(u16, i32)> {
        sent.into_iter()
            .filter_map(|message| match message {
                Sent::Pad(event) if event.kind != EV_SYN => Some((event.code, event.value)),
                _ => None,
            })
            .collect()
    }

    fn key(code: u16, held: bool) -> Event {
        Event::new(EV_KEY, code, i32::from(held))
    }

    fn pushed(code: u16, value: i32) -> Event {
        Event::new(EV_ABS, code, value)
    }

    fn shifting(shifter: Shifter) -> Profile {
        Profile {
            shifter,
            ..Profile::default()
        }
    }

    #[test]
    fn separate_pedals_move_the_wheels_own_and_let_go_when_they_leave() {
        let mut bench = Bench::of(Profile::default());
        assert_eq!(
            bench.does(Kind::Pedals, pushed(ABS_GAS, 1000)),
            [(ABS_Z, 255)]
        );
        let left = bench.unplug(Kind::Pedals);
        assert!(left.contains(&(ABS_Z, 0)) && left.contains(&(ABS_RZ, 0)));
    }

    #[test]
    fn a_pedal_back_with_the_foot_already_down_is_pressed_and_not_at_rest() {
        let mut bench = Bench::of(Profile::default());
        bench.unplug(Kind::Pedals);
        bench.plug(pedals());
        let sent = bench.does(Kind::Pedals, pushed(ABS_GAS, 1000));
        assert_eq!(sent, [(ABS_Z, 255)]);
        let sent = bench.does(Kind::Pedals, pushed(ABS_GAS, 0));
        assert_eq!(sent, [(ABS_Z, 0)]);
    }

    #[test]
    fn pedals_on_one_axis_leave_it_in_the_middle_and_not_braking() {
        let mut bench = Bench::of(Profile::default());
        bench.profile.pedals.combined = true;
        let left = bench.unplug(Kind::Pedals);
        assert!(left.contains(&(ABS_Z, 128)) && left.contains(&(ABS_RZ, 0)));
    }

    #[test]
    fn a_gear_is_held_after_the_wheels_buttons_and_released_with_the_shifter() {
        let mut bench = Bench::of(Profile::default());
        let second = BTN_TRIGGER_HAPPY1 + 1;
        assert_eq!(
            bench.does(Kind::Shifter, key(FIRST_GEAR + 1, true)),
            [(second, 1)]
        );
        assert_eq!(bench.unplug(Kind::Shifter), [(second, 0)]);
    }

    #[test]
    fn a_gear_that_needs_the_clutch_goes_in_as_the_separate_pedal_is_pressed() {
        let mut bench = Bench::of(shifting(Shifter {
            clutch_required: true,
            ..Shifter::default()
        }));
        assert_eq!(bench.does(Kind::Shifter, key(FIRST_GEAR, true)), []);
        let sent = bench.does(Kind::Pedals, pushed(ABS_RUDDER, 900));
        assert_eq!(sent.last(), Some(&(BTN_TRIGGER_HAPPY1, 1)));
    }

    #[test]
    fn the_automatic_clutch_presses_the_pedal_before_the_gear_and_gives_it_back() {
        let mut bench = Bench::of(Profile::default());
        bench.profile.pedals.automatic_clutch = true;
        assert_eq!(
            bench.does(Kind::Shifter, key(FIRST_GEAR, true)),
            [(ABS_Y, 1000)]
        );
        assert_eq!(bench.after(60), [(BTN_TRIGGER_HAPPY1, 1)]);
        assert_eq!(bench.after(200), [(ABS_Y, 0)]);
        assert_eq!(bench.after(10), []);
    }

    #[test]
    fn creeping_ends_at_the_throttle_the_foot_already_asks() {
        let mut bench = Bench::of(shifting(Shifter {
            shift: config::Shift::Automatic,
            ..Shifter::default()
        }));
        let sent = bench.does(Kind::Shifter, key(FIRST_GEAR + 1, true));
        let creeping = sent.iter().find(|(code, _)| *code == ABS_Z).unwrap().1;
        assert_eq!(creeping, 26);
        let sent = bench.does(Kind::Pedals, pushed(ABS_GAS, 1000));
        assert_eq!(sent, [(ABS_Z, 255)]);
        let sent = bench.does(Kind::Pedals, pushed(ABS_BRAKE, 500));
        assert!(sent.contains(&(ABS_Z, 255)));
    }

    #[test]
    fn a_handbrake_brakes_as_much_as_it_is_pulled_or_presses_its_button() {
        let mut bench = Bench::of(Profile::default());
        assert_eq!(
            bench.does(Kind::Handbrake, pushed(ABS_Y, 400)),
            [(ABS_THROTTLE, 400)]
        );
        bench.profile.shifter.handbrake_kind = HandbrakeKind::Button;
        assert_eq!(
            bench.does(Kind::Handbrake, pushed(ABS_Y, 700)),
            [(HANDBRAKE, 1)]
        );
        assert_eq!(bench.does(Kind::Handbrake, pushed(ABS_Y, 450)), []);
        assert_eq!(
            bench.does(Kind::Handbrake, pushed(ABS_Y, 100)),
            [(HANDBRAKE, 0)]
        );
    }

    fn simulated_wheel(folder: &std::path::Path) -> (Virtual, Controller) {
        let phys = format!("soft-stop-{}/input0", std::process::id());
        let wheel = Virtual::create(&Blueprint {
            name: "Racing Wheel".to_owned(),
            phys: phys.clone(),
            keys: vec![BTN_JOYSTICK],
            axes: vec![(ABS_X, AbsInfo::range(0, 65535))],
            effects: vec![FF_CONSTANT, FF_GAIN],
            ..Blueprint::default()
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let listed = std::fs::read_to_string(DEVICES).unwrap();
        let mut main = found(&listed)
            .into_iter()
            .find(|device| device.phys == phys)
            .unwrap();
        std::fs::create_dir_all(folder.join("device")).unwrap();
        std::fs::write(folder.join("device/range"), "900").unwrap();
        main.sysfs = format!("/..{}", folder.display());
        let controller = Controller {
            main,
            ..device(Kind::Wheel, Vec::new(), &[])
        };
        (wheel, controller)
    }

    #[test]
    #[ignore = "needs a writable /dev/uinput"]
    fn a_wheel_is_pushed_back_past_the_chosen_rotation_and_let_go_inside_it() {
        let folder = std::env::temp_dir().join(format!("soft-stop-{}", std::process::id()));
        let (wheel, controller) = simulated_wheel(&folder);
        let range = || std::fs::read_to_string(folder.join("device/range")).unwrap();
        let real = Device::open(controller.main.path(), true).unwrap();
        let ranges = crate::ranges(&real, &[ABS_X]).unwrap();
        let mut rig = Rig::new(&controller, &[], &ranges, &[FF_CONSTANT, FF_GAIN]);
        let mut remap = Remap::new(Kind::Wheel, &controller.main, ranges);
        let mut profile = Profile::default();
        profile.wheel.game_chooses = false;
        profile.wheel.rotation = 540;
        profile.wheel.soft_stop = true;
        rig.shape(&real, &mut remap, &profile);
        assert_eq!(range(), "580");
        let done = AtomicBool::new(false);
        let received = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    let asked = wheel.requests(|_| 0).unwrap();
                    received.lock().unwrap().extend(asked);
                    std::thread::sleep(Duration::from_millis(1));
                }
            });
            let mut now = Duration::from_secs(1);
            let mut turned_to = |degrees: f32, profile: &Profile| {
                let value = AbsInfo::range(0, 65535).of_offset(degrees / 290.0);
                let settings = GameControllers::default();
                remap.event(
                    &settings,
                    profile,
                    pushed(ABS_X, value),
                    now,
                    &mut Vec::new(),
                );
                received.lock().unwrap().clear();
                for _ in 0..30 {
                    now += Duration::from_millis(10);
                    rig.push(&real, profile, &remap, now);
                }
                std::thread::sleep(Duration::from_millis(50));
                received.lock().unwrap().clone()
            };
            let pushes = |asked: &[Request]| -> Vec<f32> {
                asked
                    .iter()
                    .filter_map(|request| match request {
                        Request::Upload(effect) => Some(towards_the_right(effect)),
                        _ => None,
                    })
                    .collect()
            };
            let let_go =
                |asked: &[Request]| asked.iter().any(|one| matches!(one, Request::Erase(_)));
            assert_eq!(pushes(&turned_to(265.0, &profile)), []);
            let right = pushes(&turned_to(277.5, &profile));
            assert!(right.is_sorted_by(|one, next| one >= next), "{right:?}");
            assert!((right.last().unwrap() + 0.5).abs() < 0.02, "{right:?}");
            let steepest = right.windows(2).map(|pair| pair[0] - pair[1]);
            assert!(steepest.fold(-right[0], f32::max) < 0.21, "{right:?}");
            let end = pushes(&turned_to(290.0, &profile));
            assert!((end.last().unwrap() + 1.0).abs() < 0.02, "{end:?}");
            let inside = turned_to(200.0, &profile);
            assert!(let_go(&inside));
            let left = pushes(&turned_to(-290.0, &profile));
            assert!((left.last().unwrap() - 1.0).abs() < 0.02, "{left:?}");
            profile.force.on = false;
            let off = turned_to(-290.0, &profile);
            assert!(let_go(&off) && off.contains(&Request::Gain(0)), "{off:?}");
            assert_eq!(pushes(&off), []);
            rig.end(&real, &profile);
            done.store(true, Ordering::Relaxed);
        });
        assert_eq!(range(), "540");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
