mod pedals;

use std::time::Duration;

use config::{
    GameControllers, HomeOpens, Motion, PadAction, PadLayout, PadMode, Profile, ShareAction,
};

use crate::codes::*;
use crate::evdev::{AbsInfo, EV_ABS, EV_FF, EV_KEY, EV_SYN, Event};
use crate::live::{Axes, axes_of, numbered};
use crate::shape::{steering, stick, trigger};
use crate::triggers::{clicks_at_the_bottom, reach};
use crate::{Family, Kind, Part};
pub use pedals::{BRAKE, CLUTCH, THROTTLE};

const SHARE_HOLD: Duration = Duration::from_millis(600);
const SHARE_DOUBLE: Duration = Duration::from_millis(300);
const USED_PAST: f32 = 0.25;
const PAD_PIXELS: f32 = 2000.0;
const PAD_LINES: f32 = 10.0;
const PAD_DPAD_EDGE: f32 = 0.4;
pub const IDENTIFIED: [(&str, u16); 6] = [
    ("south", BTN_SOUTH),
    ("east", BTN_EAST),
    ("west", BTN_WEST),
    ("north", BTN_NORTH),
    ("left-shoulder", BTN_TL),
    ("right-shoulder", BTN_TR),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sent {
    Pad(Event),
    Key(u16, i32),
    Action(PadAction),
    Pointer(i32, i32),
    Scroll(i32, i32),
    OpenHomeApp,
}

#[derive(Default)]
struct ShareButton {
    down: Option<Duration>,
    tapped: Option<Duration>,
    done: bool,
}

pub struct Remap {
    kind: Kind,
    numbered: Vec<u16>,
    axes: Axes,
    infos: [AbsInfo; 0x40],
    values: [i32; 0x40],
    rests_high: [Option<bool>; 0x40],
    pub navigating: bool,
    pub turns: f32,
    pub used_at: Duration,
    share: ShareButton,
    pads_seen: [[i32; 2]; 2],
    pointer_left: [f32; 2],
    pads_pressed: [[i32; 2]; 2],
    identified: Vec<(u16, u16)>,
}

impl Remap {
    pub fn new(kind: Kind, found: &crate::devices::Found, infos: [AbsInfo; 0x40]) -> Remap {
        Remap {
            kind,
            numbered: numbered(found),
            axes: axes_of(kind, found),
            values: infos.map(|info| info.value),
            rests_high: infos.map(|info| (info.value != 0).then(|| info.level(info.value) > 0.5)),
            infos,
            navigating: false,
            turns: 1.0,
            used_at: Duration::ZERO,
            share: ShareButton::default(),
            pads_seen: [[0; 2]; 2],
            pointer_left: [0.0; 2],
            pads_pressed: [[0; 2]; 2],
            identified: Vec::new(),
        }
    }

    pub fn identify(&mut self, identified: &std::collections::BTreeMap<String, u16>) {
        self.identified = IDENTIFIED
            .iter()
            .filter_map(|(name, standard)| Some((*identified.get(*name)?, *standard)))
            .collect();
    }

    fn part(&self, code: u16) -> Option<Part> {
        self.kind.part_of(code).or_else(|| {
            let index = self.numbered.iter().position(|own| *own == code)?;
            (self.kind == Kind::Generic || self.kind.is_rig())
                .then(|| Part::Number(index as u8 + 1))
        })
    }

    pub fn event(
        &mut self,
        general: &GameControllers,
        profile: &Profile,
        event: Event,
        now: Duration,
        sent: &mut Vec<Sent>,
    ) {
        match event.kind {
            EV_KEY => {
                self.used_at = now;
                self.key(general, profile, event, now, sent);
            }
            EV_ABS if usize::from(event.code) < self.values.len() => {
                self.note_rest(event);
                let before =
                    std::mem::replace(&mut self.values[usize::from(event.code)], event.value);
                if self.pushed(event.code) {
                    self.used_at = now;
                }
                if self.navigating && self.axes.hat && matches!(event.code, ABS_HAT0X | ABS_HAT0Y) {
                    return self.hat(event.code, before, event.value, sent);
                }
                self.axis(profile, event, sent);
            }
            EV_SYN => {
                self.pointer(profile, sent);
                sent.push(Sent::Pad(event));
            }
            EV_FF => {}
            _ => sent.push(Sent::Pad(event)),
        }
    }

    pub fn tick(&mut self, general: &GameControllers, now: Duration, sent: &mut Vec<Sent>) {
        let share = &mut self.share;
        if share
            .down
            .is_some_and(|down| !share.done && now - down >= SHARE_HOLD)
        {
            share.done = true;
            fire(general.share_hold, sent);
        }
        if share
            .tapped
            .is_some_and(|tapped| now - tapped >= SHARE_DOUBLE)
        {
            share.tapped = None;
            fire(general.share_press, sent);
        }
    }

    pub fn motion_wanted(&self, profile: &Profile) -> bool {
        match profile.device.motion {
            Motion::Always => true,
            Motion::Off => false,
            Motion::TouchingRightPad => self.touched()[1],
            Motion::TouchingRightStick => self.axes.right.is_some_and(|[x, y]| {
                self.offset(x).hypot(self.offset(y)) > profile.right_stick.dead_zone
            }),
        }
    }

    pub fn touched(&self) -> [bool; 2] {
        [self.axes.left_pad, self.axes.right_pad]
            .map(|pad| pad.is_some_and(|[x, y]| self.raw(x) != 0 || self.raw(y) != 0))
    }

    pub fn pulled(&self) -> [f32; 2] {
        self.axes
            .triggers
            .map_or([0.0; 2], |pair| pair.map(|code| self.level(code)))
    }

    fn raw(&self, code: u16) -> i32 {
        self.values[usize::from(code)]
    }

    fn pushed(&self, code: u16) -> bool {
        match self.infos[usize::from(code)].centred() {
            true => self.offset(code).abs() > USED_PAST,
            false => self.level(code) > USED_PAST,
        }
    }

    fn shares(&self, part: Part) -> bool {
        matches!(part, Part::Share | Part::Capture)
            || part == Part::Select && self.kind.family() == Family::PlayStation
    }

    fn a_is_east(&self, profile: &Profile) -> bool {
        match profile.layout {
            PadLayout::SouthIsA => false,
            PadLayout::SouthIsB => true,
            PadLayout::Own => self.kind.family() == Family::Nintendo,
        }
    }

    fn navigation_key(&self, profile: &Profile, part: Part) -> Option<u16> {
        let (choose, back) = match self.a_is_east(profile) {
            true => (Part::East, Part::South),
            false => (Part::South, Part::East),
        };
        match part {
            _ if part == choose => Some(KEY_ENTER),
            _ if part == back => Some(KEY_ESC),
            _ => None,
        }
    }

    fn hat(&self, code: u16, before: i32, now: i32, sent: &mut Vec<Sent>) {
        let [less, more] = match code {
            ABS_HAT0X => [KEY_LEFT, KEY_RIGHT],
            _ => [KEY_UP, KEY_DOWN],
        };
        let key = |value: i32| (value != 0).then_some(if value < 0 { less } else { more });
        if before == now {
            return;
        }
        if let Some(released) = key(before) {
            sent.push(Sent::Key(released, 0));
        }
        if let Some(pressed) = key(now) {
            sent.push(Sent::Key(pressed, 1));
        }
    }

    fn share(
        &mut self,
        general: &GameControllers,
        pressed: bool,
        now: Duration,
        sent: &mut Vec<Sent>,
    ) {
        self.tick(general, now, sent);
        let share = &mut self.share;
        if pressed {
            share.done = share.tapped.take().is_some();
            if share.done {
                fire(general.share_double, sent);
            }
            share.down = Some(now);
            return;
        }
        if share.down.take().is_none() || share.done {
            return;
        }
        match general.share_double {
            ShareAction::Nothing => fire(general.share_press, sent),
            _ => share.tapped = Some(now),
        }
    }

    fn mouse_pads(&self, profile: &Profile) -> [Option<[u16; 2]>; 2] {
        [
            self.axes
                .left_pad
                .filter(|_| profile.pads.left == PadMode::Mouse),
            self.axes
                .right_pad
                .filter(|_| profile.pads.right == PadMode::Mouse),
        ]
    }

    fn pointer(&mut self, profile: &Profile, sent: &mut Vec<Sent>) {
        let modes = [profile.pads.left, profile.pads.right];
        let pads = [self.axes.left_pad, self.axes.right_pad];
        for (side, (pad, mode)) in pads.into_iter().zip(modes).enumerate() {
            let Some([x, y]) = pad.filter(|_| matches!(mode, PadMode::Mouse | PadMode::Scroll))
            else {
                continue;
            };
            let scale = match mode {
                PadMode::Scroll => PAD_LINES,
                _ => PAD_PIXELS,
            };
            let now = [self.raw(x), self.raw(y)];
            let before = std::mem::replace(&mut self.pads_seen[side], now);
            if before == [0, 0] || now == [0, 0] || before == now {
                continue;
            }
            let mut moved = [0; 2];
            for (axis, code) in [x, y].into_iter().enumerate() {
                let info = self.infos[usize::from(code)];
                let span = (info.maximum - info.minimum).max(1) as f32;
                let travel = (now[axis] - before[axis]) as f32 / span;
                let pixels = travel * scale * profile.pads.sensitivity + self.pointer_left[axis];
                moved[axis] = pixels.trunc() as i32;
                self.pointer_left[axis] = pixels.fract();
            }
            if moved != [0, 0] {
                sent.push(match mode {
                    PadMode::Scroll => Sent::Scroll(-moved[0], moved[1]),
                    _ => Sent::Pointer(moved[0], moved[1]),
                });
            }
        }
    }

    fn key(
        &mut self,
        general: &GameControllers,
        profile: &Profile,
        event: Event,
        now: Duration,
        sent: &mut Vec<Sent>,
    ) {
        if event.value != 0
            && !profile.triggers.two_stage
            && clicks_at_the_bottom(self.kind, event.code)
        {
            return;
        }
        let part = self.part(event.code);
        let action = part
            .and_then(|part| profile.buttons.get(&part.key()).copied())
            .unwrap_or_default();
        if action == PadAction::Default
            && let Some(part) = part
        {
            if self.navigating
                && let Some(key) = self.navigation_key(profile, part)
            {
                return sent.push(Sent::Key(key, event.value));
            }
            if self.navigating && part == Part::Dpad {
                let arrow = match event.code {
                    BTN_DPAD_UP => KEY_UP,
                    BTN_DPAD_DOWN => KEY_DOWN,
                    BTN_DPAD_LEFT => KEY_LEFT,
                    _ => KEY_RIGHT,
                };
                return sent.push(Sent::Key(arrow, event.value));
            }
            let shared = [
                general.share_press,
                general.share_hold,
                general.share_double,
            ];
            if self.shares(part) && shared.iter().any(|action| *action != ShareAction::Nothing) {
                return self.share(general, event.value != 0, now, sent);
            }
            if part == Part::Home && general.home_opens != HomeOpens::Nothing {
                let opened = match general.home_opens {
                    HomeOpens::Haibara => Some(PadAction::Haibara),
                    HomeOpens::GameMode => Some(PadAction::GameMode),
                    HomeOpens::App => {
                        if event.value == 1 {
                            sent.push(Sent::OpenHomeApp);
                        }
                        return;
                    }
                    HomeOpens::Nothing => None,
                };
                if let Some(action) = opened.filter(|_| event.value == 1) {
                    sent.push(Sent::Action(action));
                }
                return;
            }
            let pads = self.mouse_pads(profile);
            if (part == Part::LeftPad && pads[0].is_some())
                || (part == Part::RightPad && pads[1].is_some())
            {
                return sent.push(Sent::Key(BTN_LEFT, event.value));
            }
        }
        let code = match action {
            PadAction::Default if profile.layout == PadLayout::SouthIsB => swapped_face(event.code),
            PadAction::Default => self
                .identified
                .iter()
                .find(|(own, _)| *own == event.code)
                .map_or(event.code, |(_, standard)| *standard),
            PadAction::Handbrake => usize::from(profile.shifter.handbrake_button)
                .checked_sub(1)
                .and_then(|index| self.numbered.get(index).copied())
                .unwrap_or(event.code),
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

    fn axis(&mut self, profile: &Profile, event: Event, sent: &mut Vec<Sent>) {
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
            let level = self.level(code) / reach(self.kind, profile.triggers.travel);
            return self.send_level(code, trigger(level, &profile.triggers), sent);
        }
        if self.axes.steering == Some(code) {
            let wheel = &profile.wheel;
            let offset = steering(
                (self.offset(code) - wheel.center) * self.turns,
                wheel.dead_zone,
                wheel.curve,
                wheel.custom,
                wheel.invert,
            );
            return self.send_offset(code, offset.clamp(-1.0, 1.0), sent);
        }
        let pads = [self.axes.left_pad, self.axes.right_pad];
        let modes = [profile.pads.left, profile.pads.right];
        for (side, (pad, mode)) in pads.into_iter().zip(modes).enumerate() {
            let Some([x, y]) = pad.filter(|pair| pair.contains(&code)) else {
                continue;
            };
            let touch = (self.offset(x), self.offset(y));
            match mode {
                PadMode::Mouse => break,
                PadMode::Scroll | PadMode::Nothing => return,
                PadMode::Dpad => return self.pad_dpad(side, touch, sent),
                PadMode::Stick => {
                    let (stick_pair, shape) = match side {
                        0 => (self.axes.left, &profile.left_stick),
                        _ => (self.axes.right, &profile.right_stick),
                    };
                    let Some([stick_x, stick_y]) = stick_pair else {
                        break;
                    };
                    let (shaped_x, shaped_y) = stick(touch, shape);
                    self.send_offset(stick_x, shaped_x, sent);
                    return self.send_offset(stick_y, shaped_y, sent);
                }
            }
        }
        let pedals = &profile.pedals;
        let [throttle, brake, clutch] = self.axes.pedals;
        if pedals.combined
            && let (Some(throttle), Some(brake)) = (throttle, brake)
            && (code == throttle || code == brake)
        {
            let joined = self.pedal(pedals, THROTTLE, throttle) - self.pedal(pedals, BRAKE, brake);
            self.send_level(throttle, 0.5 + joined / 2.0, sent);
            return self.send_level(brake, 0.0, sent);
        }
        for (which, pedal_code) in [throttle, brake, clutch].into_iter().enumerate() {
            if pedal_code == Some(code) {
                return self.send_level(code, self.pedal(pedals, which, code), sent);
            }
        }
        sent.push(Sent::Pad(event));
    }
}

impl Remap {
    fn pad_dpad(&mut self, side: usize, (x, y): (f32, f32), sent: &mut Vec<Sent>) {
        let pressed = [x, y].map(|offset| match offset {
            _ if offset <= -PAD_DPAD_EDGE => -1,
            _ if offset >= PAD_DPAD_EDGE => 1,
            _ => 0,
        });
        let before = std::mem::replace(&mut self.pads_pressed[side], pressed);
        let buttons = [
            [BTN_DPAD_LEFT, BTN_DPAD_RIGHT],
            [BTN_DPAD_UP, BTN_DPAD_DOWN],
        ];
        for axis in 0..2 {
            if before[axis] == pressed[axis] {
                continue;
            }
            let button = |direction: i32| buttons[axis][usize::from(direction > 0)];
            if before[axis] != 0 {
                sent.push(Sent::Pad(Event::new(EV_KEY, button(before[axis]), 0)));
            }
            if pressed[axis] != 0 {
                sent.push(Sent::Pad(Event::new(EV_KEY, button(pressed[axis]), 1)));
            }
        }
    }
}

fn fire(action: ShareAction, sent: &mut Vec<Sent>) {
    sent.push(Sent::Action(match action {
        ShareAction::Nothing => return,
        ShareAction::Screenshot => PadAction::Screenshot,
        ShareAction::Recording => PadAction::Recording,
        ShareAction::SaveReplay => PadAction::SaveReplay,
    }));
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
    use config::Travel;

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
        timed(remap, &GameControllers::default(), profile, &[(0, events)])
    }

    fn timed(
        remap: &mut Remap,
        general: &GameControllers,
        profile: &Profile,
        steps: &[(u64, &[Event])],
    ) -> Vec<Sent> {
        let mut sent = Vec::new();
        for (millis, events) in steps {
            let now = Duration::from_millis(*millis);
            remap.tick(general, now, &mut sent);
            for event in *events {
                remap.event(general, profile, *event, now, &mut sent);
            }
        }
        sent
    }

    fn key(code: u16, value: i32) -> Event {
        Event::new(EV_KEY, code, value)
    }

    fn syn() -> Event {
        Event::new(EV_SYN, 0, 0)
    }

    #[test]
    fn the_strength_the_controller_echoes_back_never_returns_to_the_game() {
        let mut remap = pad(Kind::XboxOne, &[], &[]);
        let gain = Event::new(EV_FF, crate::evdev::FF_GAIN, 52428);
        assert_eq!(run(&mut remap, &Profile::default(), &[gain]), []);
    }

    #[test]
    fn a_short_share_press_takes_a_screenshot_once_the_double_press_window_passes() {
        let mut remap = pad(Kind::XboxOne, &[KEY_RECORD], &[]);
        let general = GameControllers::default();
        let profile = Profile::default();
        let pressed = [key(KEY_RECORD, 1)];
        let released = [key(KEY_RECORD, 0)];
        let sent = timed(
            &mut remap,
            &general,
            &profile,
            &[(0, &pressed), (100, &released), (300, &[])],
        );
        assert_eq!(sent, []);
        let sent = timed(&mut remap, &general, &profile, &[(400, &[])]);
        assert_eq!(sent, [Sent::Action(PadAction::Screenshot)]);
    }

    #[test]
    fn holding_share_starts_or_stops_a_recording_and_letting_go_does_nothing_more() {
        let mut remap = pad(Kind::XboxOne, &[KEY_RECORD], &[]);
        let general = GameControllers::default();
        let sent = timed(
            &mut remap,
            &general,
            &Profile::default(),
            &[
                (0, &[key(KEY_RECORD, 1)]),
                (700, &[]),
                (900, &[key(KEY_RECORD, 0)]),
                (2000, &[]),
            ],
        );
        assert_eq!(sent, [Sent::Action(PadAction::Recording)]);
    }

    #[test]
    fn two_quick_share_presses_save_the_replay_and_nothing_else() {
        let mut remap = pad(Kind::DualSense, &[BTN_SELECT], &[]);
        let general = GameControllers::default();
        let press = [key(BTN_SELECT, 1)];
        let release = [key(BTN_SELECT, 0)];
        let sent = timed(
            &mut remap,
            &general,
            &Profile::default(),
            &[
                (0, &press),
                (80, &release),
                (200, &press),
                (260, &release),
                (2000, &[]),
            ],
        );
        assert_eq!(sent, [Sent::Action(PadAction::SaveReplay)]);
    }

    #[test]
    fn a_tap_without_a_double_press_action_takes_the_screenshot_on_release() {
        let mut remap = pad(Kind::SwitchPro, &[BTN_Z], &[]);
        let general = GameControllers {
            share_double: ShareAction::Nothing,
            ..GameControllers::default()
        };
        let sent = timed(
            &mut remap,
            &general,
            &Profile::default(),
            &[(0, &[key(BTN_Z, 1)]), (90, &[key(BTN_Z, 0)])],
        );
        assert_eq!(sent, [Sent::Action(PadAction::Screenshot)]);
    }

    #[test]
    fn share_and_home_with_nothing_to_do_reach_the_game() {
        let mut remap = pad(Kind::XboxOne, &[KEY_RECORD, BTN_MODE], &[]);
        let general = GameControllers {
            share_press: ShareAction::Nothing,
            share_hold: ShareAction::Nothing,
            share_double: ShareAction::Nothing,
            home_opens: HomeOpens::Nothing,
            ..GameControllers::default()
        };
        let sent = timed(
            &mut remap,
            &general,
            &Profile::default(),
            &[(0, &[key(KEY_RECORD, 1), key(BTN_MODE, 1)])],
        );
        assert_eq!(
            sent,
            [Sent::Pad(key(KEY_RECORD, 1)), Sent::Pad(key(BTN_MODE, 1))]
        );
    }

    #[test]
    fn home_opens_its_choice_once_and_the_game_never_sees_it() {
        let mut remap = pad(Kind::DualShock4, &[BTN_MODE], &[]);
        let sent = run(
            &mut remap,
            &Profile::default(),
            &[key(BTN_MODE, 1), key(BTN_MODE, 0)],
        );
        assert_eq!(sent, [Sent::Action(PadAction::GameMode)]);
    }

    #[test]
    fn an_identified_button_reaches_games_as_the_standard_button_it_was_named() {
        let mut remap = pad(Kind::Generic, &[BTN_JOYSTICK, BTN_THUMB], &[ABS_X, ABS_Y]);
        remap.identify(&[("south".to_owned(), BTN_THUMB)].into_iter().collect());
        let sent = run(
            &mut remap,
            &Profile::default(),
            &[key(BTN_THUMB, 1), key(BTN_JOYSTICK, 1)],
        );
        assert_eq!(
            sent,
            [
                Sent::Pad(key(BTN_SOUTH, 1)),
                Sent::Pad(key(BTN_JOYSTICK, 1))
            ]
        );
    }

    #[test]
    fn a_shorter_travel_reaches_the_end_sooner_only_on_the_controller_that_offers_it() {
        let mut profile = Profile::default();
        profile.triggers.travel = Travel::Short;
        let halfway = [Event::new(EV_ABS, ABS_Z, 512)];
        let axes = [ABS_RX, ABS_RY, ABS_Z, ABS_RZ];
        let mut elite = pad(Kind::Elite, &[], &axes);
        assert_eq!(
            run(&mut elite, &profile, &halfway),
            [Sent::Pad(Event::new(EV_ABS, ABS_Z, 1023))]
        );
        let mut other = pad(Kind::XboxOne, &[], &axes);
        let full = Profile::default();
        assert_eq!(
            run(&mut other, &profile, &halfway),
            run(&mut elite, &full, &halfway)
        );
    }

    #[test]
    fn without_two_stages_the_click_at_the_bottom_of_a_steam_trigger_does_nothing() {
        let mut remap = pad(Kind::Steam2015, &[BTN_TL2], &[]);
        let mut profile = Profile::default();
        profile
            .buttons
            .insert(Part::LeftTrigger.key(), PadAction::Key(30));
        let click = [key(BTN_TL2, 1)];
        assert_eq!(run(&mut remap, &profile, &click), [Sent::Key(30, 1)]);
        profile.triggers.two_stage = false;
        assert_eq!(run(&mut remap, &profile, &click), []);
        assert_eq!(
            run(&mut remap, &profile, &[key(BTN_TL2, 0)]),
            [Sent::Key(30, 0)]
        );
        let mut other = pad(Kind::DualSense, &[BTN_TL2], &[]);
        assert_eq!(run(&mut other, &profile, &click), [Sent::Key(30, 1)]);
    }

    #[test]
    fn home_set_to_an_app_asks_once_to_open_it() {
        let mut remap = pad(Kind::DualShock4, &[BTN_MODE], &[]);
        let general = GameControllers {
            home_opens: HomeOpens::App,
            ..GameControllers::default()
        };
        let sent = timed(
            &mut remap,
            &general,
            &Profile::default(),
            &[(0, &[key(BTN_MODE, 1), key(BTN_MODE, 0)])],
        );
        assert_eq!(sent, [Sent::OpenHomeApp]);
    }

    #[test]
    fn a_pad_set_to_dpad_presses_the_direction_under_the_finger_and_lets_go_on_lifting() {
        let mut remap = pad(Kind::Steam2026, &[], &[ABS_HAT0X, ABS_HAT0Y]);
        let mut profile = Profile::default();
        profile.pads.left = PadMode::Dpad;
        let at = |x, y| {
            [
                Event::new(EV_ABS, ABS_HAT0X, x),
                Event::new(EV_ABS, ABS_HAT0Y, y),
            ]
        };
        assert_eq!(
            run(&mut remap, &profile, &at(30000, 0)),
            [Sent::Pad(key(BTN_DPAD_RIGHT, 1))]
        );
        assert_eq!(
            run(&mut remap, &profile, &at(30000, -30000)),
            [Sent::Pad(key(BTN_DPAD_UP, 1))]
        );
        assert_eq!(
            run(&mut remap, &profile, &at(0, 0)),
            [
                Sent::Pad(key(BTN_DPAD_RIGHT, 0)),
                Sent::Pad(key(BTN_DPAD_UP, 0))
            ]
        );
    }

    #[test]
    fn a_pad_set_to_stick_moves_the_stick_on_its_side_and_the_game_never_sees_the_pad() {
        let mut remap = pad(
            Kind::Steam2026,
            &[],
            &[ABS_RX, ABS_RY, ABS_HAT1X, ABS_HAT1Y],
        );
        let mut profile = Profile::default();
        profile.pads.right = PadMode::Stick;
        profile.right_stick.dead_zone = 0.0;
        let sent = run(
            &mut remap,
            &profile,
            &[Event::new(EV_ABS, ABS_HAT1X, 32767)],
        );
        assert!(sent.contains(&Sent::Pad(Event::new(EV_ABS, ABS_RX, 32767))));
        assert!(
            !sent
                .iter()
                .any(|sent| matches!(sent, Sent::Pad(event) if event.code == ABS_HAT1X))
        );
    }

    #[test]
    fn a_pad_set_to_scroll_turns_a_slide_into_wheel_steps_and_never_moves_the_pointer() {
        let mut remap = pad(Kind::Steam2026, &[], &[ABS_HAT1X, ABS_HAT1Y]);
        let mut profile = Profile::default();
        profile.pads.right = PadMode::Scroll;
        let at = |x, y| {
            [
                Event::new(EV_ABS, ABS_HAT1X, x),
                Event::new(EV_ABS, ABS_HAT1Y, y),
                syn(),
            ]
        };
        let moves = |sent: Vec<Sent>| -> Vec<Sent> {
            sent.into_iter()
                .filter(|sent| matches!(sent, Sent::Pointer(..) | Sent::Scroll(..)))
                .collect()
        };
        assert_eq!(moves(run(&mut remap, &profile, &at(1000, 1000))), []);
        assert_eq!(
            moves(run(&mut remap, &profile, &at(1000, 1000 + 26214))),
            [Sent::Scroll(0, 2)]
        );
    }

    #[test]
    fn while_navigating_the_dpad_types_arrows_a_chooses_and_b_goes_back() {
        let mut remap = pad(
            Kind::XboxOne,
            &[BTN_SOUTH, BTN_EAST],
            &[ABS_HAT0X, ABS_HAT0Y],
        );
        remap.navigating = true;
        let sent = run(
            &mut remap,
            &Profile::default(),
            &[
                Event::new(EV_ABS, ABS_HAT0Y, 1),
                Event::new(EV_ABS, ABS_HAT0Y, 0),
                Event::new(EV_ABS, ABS_HAT0X, -1),
                key(BTN_SOUTH, 1),
                key(BTN_EAST, 1),
            ],
        );
        assert_eq!(
            sent,
            [
                Sent::Key(KEY_DOWN, 1),
                Sent::Key(KEY_DOWN, 0),
                Sent::Key(KEY_LEFT, 1),
                Sent::Key(KEY_ENTER, 1),
                Sent::Key(KEY_ESC, 1),
            ]
        );
    }

    #[test]
    fn on_a_nintendo_controller_a_is_the_right_button_when_navigating() {
        let mut remap = pad(Kind::SwitchPro, &[BTN_SOUTH, BTN_EAST], &[]);
        remap.navigating = true;
        let sent = run(
            &mut remap,
            &Profile::default(),
            &[key(BTN_EAST, 1), key(BTN_SOUTH, 1)],
        );
        assert_eq!(sent, [Sent::Key(KEY_ENTER, 1), Sent::Key(KEY_ESC, 1)]);
    }

    #[test]
    fn a_stick_resting_near_its_centre_does_not_keep_the_controller_awake() {
        let mut remap = pad(Kind::XboxOne, &[BTN_SOUTH], &[ABS_X, ABS_Y, ABS_RX, ABS_RY]);
        let general = GameControllers::default();
        let profile = Profile::default();
        timed(
            &mut remap,
            &general,
            &profile,
            &[(5000, &[Event::new(EV_ABS, ABS_X, 3000)])],
        );
        assert_eq!(remap.used_at, Duration::ZERO);
        timed(
            &mut remap,
            &general,
            &profile,
            &[(6000, &[Event::new(EV_ABS, ABS_X, 20000)])],
        );
        assert_eq!(remap.used_at, Duration::from_millis(6000));
        timed(
            &mut remap,
            &general,
            &profile,
            &[(7000, &[key(BTN_SOUTH, 1)])],
        );
        assert_eq!(remap.used_at, Duration::from_millis(7000));
    }

    #[test]
    fn a_finger_sliding_on_a_mouse_pad_moves_the_pointer_and_lifting_it_does_not_jump() {
        let mut remap = pad(Kind::Steam2026, &[BTN_THUMB + 1], &[ABS_HAT1X, ABS_HAT1Y]);
        let profile = Profile::default();
        let at = |x, y| {
            [
                Event::new(EV_ABS, ABS_HAT1X, x),
                Event::new(EV_ABS, ABS_HAT1Y, y),
                syn(),
            ]
        };
        let moves = |sent: Vec<Sent>| -> Vec<Sent> {
            sent.into_iter()
                .filter(|sent| matches!(sent, Sent::Pointer(..) | Sent::Key(..)))
                .collect()
        };
        assert_eq!(moves(run(&mut remap, &profile, &at(1000, 1000))), []);
        let sent = moves(run(&mut remap, &profile, &at(1000 + 6554, 1000)));
        assert_eq!(sent, [Sent::Pointer(120, 0)]);
        assert_eq!(moves(run(&mut remap, &profile, &at(0, 0))), []);
        assert_eq!(moves(run(&mut remap, &profile, &at(-5000, 3000))), []);
        assert_eq!(
            moves(run(&mut remap, &profile, &[key(BTN_THUMB + 1, 1)])),
            [Sent::Key(BTN_LEFT, 1)]
        );
    }

    #[test]
    fn motion_reaches_games_only_while_a_finger_is_on_the_right_pad_when_asked() {
        let mut remap = pad(Kind::Steam2026, &[], &[ABS_HAT1X, ABS_HAT1Y]);
        let mut profile = Profile::default();
        assert!(remap.motion_wanted(&profile));
        profile.device.motion = Motion::TouchingRightPad;
        assert!(!remap.motion_wanted(&profile));
        run(&mut remap, &profile, &[Event::new(EV_ABS, ABS_HAT1X, 400)]);
        assert!(remap.motion_wanted(&profile));
        profile.device.motion = Motion::Off;
        assert!(!remap.motion_wanted(&profile));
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
