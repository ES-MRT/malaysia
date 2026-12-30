use std::time::Duration;

use config::{Pedals, Positions, Reverse, Shift, Shifter};

const CLUTCH_FIRST: Duration = Duration::from_millis(50);
const PRESSED_AT_LEAST: Duration = Duration::from_millis(80);
const CLUTCH_HELD: Duration = Duration::from_millis(250);
const CLUTCH_IN: f32 = 0.5;
const BRAKE_ON: f32 = 0.2;
const FORWARD: u8 = 0b1010_1010;
const BACK: u8 = 0b0101_0100;
pub const REVERSE: usize = 0;
pub const PARK: usize = 1;
pub const DRIVE: usize = 2;
pub const LOW_OR_SPORT: usize = 3;
const MANUAL: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moved {
    pub lever: Option<u8>,
    pub up: bool,
    pub down: bool,
    pub clutch: Option<f32>,
    pub brake: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drive {
    pub gear: Option<usize>,
    pub up: bool,
    pub down: bool,
    pub handbrake: bool,
    pub clutch: bool,
    pub creep: bool,
}

#[derive(Default)]
pub struct Gearbox {
    kind: Shift,
    paddles: [bool; 2],
    lever: Option<usize>,
    wanted: Option<usize>,
    engaged: Option<usize>,
    pressed: [bool; 2],
    pressed_at: [Option<Duration>; 2],
    shifted_at: Option<Duration>,
}

impl Gearbox {
    pub fn shifting(&self) -> bool {
        self.shifted_at.is_some()
    }

    pub fn drive(
        &mut self,
        shifter: &Shifter,
        pedals: &Pedals,
        moved: Moved,
        now: Duration,
    ) -> Drive {
        let kind = moved.lever.map_or(Shift::Paddles, |_| shifter.shift);
        if kind != self.kind {
            *self = Gearbox {
                kind,
                paddles: self.paddles,
                ..Gearbox::default()
            };
        }
        let held = moved.lever.unwrap_or_default();
        let mut presses = [moved.up, moved.down];
        let struck = [0, 1].map(|side| presses[side] && !self.paddles[side]);
        self.paddles = presses;
        let before = self.engaged;
        match kind {
            Shift::Paddles => {}
            Shift::Sequential => {
                presses[0] |= held & FORWARD != 0;
                presses[1] |= held & BACK != 0;
            }
            Shift::Pattern => {
                self.follow_the_lever(shifter, held);
                if shifter.paddles_too {
                    presses = [false; 2];
                    for (up, _) in [true, false].into_iter().zip(struck).filter(|(_, on)| *on) {
                        self.wanted = stepped(self.wanted, up, usize::from(shifter.gears));
                    }
                }
                let clutch_in = !shifter.clutch_required
                    || pedals.automatic_clutch
                    || moved.clutch.is_none_or(|clutch| clutch >= CLUTCH_IN);
                if clutch_in || self.wanted.is_none() {
                    self.engaged = self.wanted;
                }
            }
            Shift::Automatic => {
                let position = position(shifter, slot(shifter, held, 7));
                let parked = self.engaged == Some(PARK)
                    && shifter.brake_to_leave_park
                    && moved.brake.is_some_and(|brake| brake < BRAKE_ON);
                if !parked {
                    self.engaged = position;
                }
                if self.engaged != Some(MANUAL) {
                    presses = [false; 2];
                }
            }
        }
        let automatic = kind == Shift::Automatic;
        let mut drive = Drive {
            gear: self.engaged,
            up: presses[0],
            down: presses[1],
            handbrake: automatic && self.engaged == Some(PARK),
            clutch: false,
            creep: automatic
                && shifter.creep
                && matches!(self.engaged, Some(DRIVE | LOW_OR_SPORT))
                && moved.brake.is_none_or(|brake| brake < BRAKE_ON),
        };
        let pressing = [0, 1].map(|side| presses[side] && !self.pressed[side]);
        self.pressed = presses;
        if pedals.automatic_clutch && !automatic {
            let into_gear = self.engaged != before && self.engaged.is_some();
            self.press_the_clutch(&mut drive, pressing, into_gear, now);
        }
        drive
    }

    fn follow_the_lever(&mut self, shifter: &Shifter, held: u8) {
        let lever = slot(shifter, held, usize::from(shifter.gears));
        if std::mem::replace(&mut self.lever, lever) == lever {
            return;
        }
        if lever.is_some() || shifter.neutral_on_release {
            self.wanted = lever;
            self.engaged = None;
        }
    }

    fn press_the_clutch(
        &mut self,
        drive: &mut Drive,
        pressing: [bool; 2],
        into_gear: bool,
        now: Duration,
    ) {
        for (at, _) in self
            .pressed_at
            .iter_mut()
            .zip(pressing)
            .filter(|(_, pressing)| *pressing)
        {
            *at = Some(now);
        }
        if into_gear || pressing.contains(&true) {
            self.shifted_at = Some(now);
        }
        let Some(since) = self.shifted_at.map(|at| now.saturating_sub(at)) else {
            return;
        };
        let ready = since >= CLUTCH_FIRST;
        let lasting = self.pressed_at.map(|at| {
            at.is_some_and(|at| now.saturating_sub(at) < CLUTCH_FIRST + PRESSED_AT_LEAST)
        });
        drive.gear = drive.gear.filter(|_| ready);
        drive.up = ready && (drive.up || lasting[0]);
        drive.down = ready && (drive.down || lasting[1]);
        drive.clutch = since < CLUTCH_HELD;
        if !drive.clutch {
            self.shifted_at = None;
        }
    }
}

fn slot(shifter: &Shifter, held: u8, gears: usize) -> Option<usize> {
    let gear = (1..=gears).find(|gear| held >> gear & 1 == 1);
    match (held & 1 == 1, shifter.reverse) {
        (true, Reverse::OwnPosition) => Some(REVERSE),
        (true, Reverse::PushAndFirst) if gear == Some(1) => Some(REVERSE),
        _ => gear,
    }
}

pub fn position(shifter: &Shifter, slot: Option<usize>) -> Option<usize> {
    slot.map(|slot| match slot {
        REVERSE | PARK | DRIVE => slot,
        LOW_OR_SPORT if shifter.positions != Positions::Prnd => slot,
        MANUAL if shifter.manual_mode => slot,
        _ => DRIVE,
    })
}

fn stepped(gear: Option<usize>, up: bool, gears: usize) -> Option<usize> {
    match (gear, up) {
        (Some(REVERSE), true) | (Some(1), false) => None,
        (None, true) => Some(1),
        (None, false) | (Some(REVERSE), false) => Some(REVERSE),
        (Some(gear), true) => Some((gear + 1).min(gears)),
        (Some(gear), false) => Some(gear - 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn lever(gear: Option<usize>) -> Moved {
        Moved {
            lever: Some(gear.map_or(0, |gear| 1 << gear)),
            ..Moved::default()
        }
    }

    fn gears(shifter: &Shifter, moves: &[Moved]) -> Vec<Option<usize>> {
        let mut gearbox = Gearbox::default();
        moves
            .iter()
            .map(|moved| {
                gearbox
                    .drive(shifter, &Pedals::default(), *moved, at(0))
                    .gear
            })
            .collect()
    }

    #[test]
    fn untouched_a_lever_holds_the_gear_it_is_in_and_the_paddles_stay_presses() {
        let mut gearbox = Gearbox::default();
        let (shifter, pedals) = (Shifter::default(), Pedals::default());
        for gear in [Some(0), Some(1), None, Some(6), None] {
            for (up, down) in [(false, false), (true, false), (false, true)] {
                let moved = Moved {
                    up,
                    down,
                    clutch: Some(0.0),
                    ..lever(gear)
                };
                let drive = gearbox.drive(&shifter, &pedals, moved, at(0));
                let expected = Drive {
                    gear,
                    up,
                    down,
                    ..Drive::default()
                };
                assert_eq!(drive, expected);
            }
        }
    }

    #[test]
    fn without_a_lever_the_paddles_reach_the_game_whatever_the_type_chosen() {
        for shift in [
            Shift::Paddles,
            Shift::Sequential,
            Shift::Pattern,
            Shift::Automatic,
        ] {
            let shifter = Shifter {
                shift,
                paddles_too: true,
                ..Shifter::default()
            };
            let moved = Moved {
                up: true,
                ..Moved::default()
            };
            let drive = Gearbox::default().drive(&shifter, &Pedals::default(), moved, at(0));
            assert!(drive.up && drive.gear.is_none());
        }
    }

    #[test]
    fn gears_past_the_number_chosen_do_nothing() {
        let shifter = Shifter {
            gears: 4,
            ..Shifter::default()
        };
        assert_eq!(
            gears(&shifter, &[lever(Some(4)), lever(None), lever(Some(5))]),
            [Some(4), None, None]
        );
    }

    #[test]
    fn a_gear_waits_for_the_clutch_and_goes_in_when_it_is_pressed() {
        let shifter = Shifter {
            clutch_required: true,
            ..Shifter::default()
        };
        let pressed = |gear, clutch| Moved {
            clutch: Some(clutch),
            ..lever(gear)
        };
        let moves = [
            pressed(Some(1), 0.0),
            pressed(Some(1), 0.8),
            pressed(Some(1), 0.0),
            pressed(None, 0.0),
            pressed(Some(2), 0.0),
        ];
        assert_eq!(
            gears(&shifter, &moves),
            [None, Some(1), Some(1), None, None]
        );
        assert_eq!(gears(&shifter, &[lever(Some(1))]), [Some(1)]);
    }

    #[test]
    fn jumping_to_another_gear_without_the_clutch_leaves_neutral_not_the_old_gear() {
        let shifter = Shifter {
            clutch_required: true,
            ..Shifter::default()
        };
        let pressed = |gear, clutch| Moved {
            clutch: Some(clutch),
            ..lever(gear)
        };
        let moves = [pressed(Some(1), 1.0), pressed(Some(2), 0.0)];
        assert_eq!(gears(&shifter, &moves), [Some(1), None]);
    }

    #[test]
    fn a_gear_kept_on_release_stays_until_another_goes_in() {
        let shifter = Shifter {
            neutral_on_release: false,
            ..Shifter::default()
        };
        assert_eq!(
            gears(&shifter, &[lever(Some(2)), lever(None), lever(Some(3))]),
            [Some(2), Some(2), Some(3)]
        );
    }

    #[test]
    fn pushing_the_lever_makes_first_the_reverse_and_alone_does_nothing() {
        let shifter = Shifter {
            reverse: Reverse::PushAndFirst,
            ..Shifter::default()
        };
        let held = |bits| Moved {
            lever: Some(bits),
            ..Moved::default()
        };
        assert_eq!(
            gears(&shifter, &[held(0b01), held(0b11), held(0b10), held(0b101)]),
            [None, Some(0), Some(1), Some(2)]
        );
    }

    #[test]
    fn paddles_that_also_change_gear_walk_from_reverse_through_neutral_to_the_last_one() {
        let shifter = Shifter {
            paddles_too: true,
            gears: 4,
            ..Shifter::default()
        };
        let mut gearbox = Gearbox::default();
        let mut strike = |up: bool| {
            let moved = Moved {
                up,
                down: !up,
                ..lever(None)
            };
            let drive = gearbox.drive(&shifter, &Pedals::default(), moved, at(0));
            assert!(!drive.up && !drive.down);
            gearbox.drive(&shifter, &Pedals::default(), lever(None), at(0));
            drive.gear
        };
        assert_eq!(
            [
                strike(false),
                strike(false),
                strike(true),
                strike(true),
                strike(true)
            ],
            [Some(0), Some(0), None, Some(1), Some(2)]
        );
        assert_eq!(
            [strike(true), strike(true), strike(true), strike(false)],
            [Some(3), Some(4), Some(4), Some(3)]
        );
    }

    #[test]
    fn a_sequential_lever_presses_up_while_forward_and_down_while_back() {
        let shifter = Shifter {
            shift: Shift::Sequential,
            ..Shifter::default()
        };
        let mut gearbox = Gearbox::default();
        let mut pushed = |gear| {
            let drive = gearbox.drive(&shifter, &Pedals::default(), lever(gear), at(0));
            assert_eq!(drive.gear, None);
            (drive.up, drive.down)
        };
        assert_eq!(pushed(Some(1)), (true, false));
        assert_eq!(pushed(None), (false, false));
        assert_eq!(pushed(Some(2)), (false, true));
        assert_eq!(pushed(Some(3)), (true, false));
    }

    #[test]
    fn set_to_paddles_the_lever_changes_nothing() {
        let shifter = Shifter {
            shift: Shift::Paddles,
            ..Shifter::default()
        };
        assert_eq!(gears(&shifter, &[lever(Some(3))]), [None]);
    }

    fn automatic(gear: Option<usize>, brake: f32) -> Moved {
        Moved {
            brake: Some(brake),
            ..lever(gear)
        }
    }

    #[test]
    fn park_holds_the_handbrake_and_is_left_only_with_the_brake() {
        let shifter = Shifter {
            shift: Shift::Automatic,
            ..Shifter::default()
        };
        let mut gearbox = Gearbox::default();
        let mut drive = |moved| gearbox.drive(&shifter, &Pedals::default(), moved, at(0));
        assert!(drive(automatic(Some(PARK), 0.0)).handbrake);
        let kept = drive(automatic(Some(DRIVE), 0.0));
        assert!(kept.handbrake && kept.gear == Some(PARK) && !kept.creep);
        let left = drive(automatic(Some(DRIVE), 0.6));
        assert!(!left.handbrake && left.gear == Some(DRIVE) && !left.creep);
        assert!(drive(automatic(Some(DRIVE), 0.0)).creep);
        assert!(!drive(automatic(Some(0), 0.0)).creep);
        assert!(!drive(automatic(None, 0.0)).creep);
    }

    #[test]
    fn the_paddles_shift_an_automatic_only_in_its_manual_position() {
        let mut shifter = Shifter {
            shift: Shift::Automatic,
            ..Shifter::default()
        };
        let struck = |shifter: &Shifter, gear| {
            let moved = Moved {
                up: true,
                ..lever(gear)
            };
            Gearbox::default().drive(shifter, &Pedals::default(), moved, at(0))
        };
        assert!(!struck(&shifter, Some(DRIVE)).up);
        assert!(struck(&shifter, Some(MANUAL)).up);
        shifter.manual_mode = false;
        let fourth = struck(&shifter, Some(MANUAL));
        assert!(!fourth.up && fourth.gear == Some(DRIVE));
    }

    #[test]
    fn low_or_sport_exists_only_with_the_positions_that_have_it() {
        let mut shifter = Shifter {
            shift: Shift::Automatic,
            ..Shifter::default()
        };
        assert_eq!(gears(&shifter, &[lever(Some(3))]), [Some(DRIVE)]);
        shifter.positions = Positions::Prndl;
        assert_eq!(gears(&shifter, &[lever(Some(3))]), [Some(LOW_OR_SPORT)]);
    }

    #[test]
    fn with_no_clutch_pedal_the_clutch_goes_down_before_the_gear_and_up_after_it() {
        let pedals = Pedals {
            automatic_clutch: true,
            ..Pedals::default()
        };
        let shifter = Shifter {
            clutch_required: true,
            ..Shifter::default()
        };
        let mut gearbox = Gearbox::default();
        let mut drive = |millis: u64| {
            let drive = gearbox.drive(&shifter, &pedals, lever(Some(2)), at(1000 + millis));
            (drive.clutch, drive.gear, gearbox.shifting())
        };
        assert_eq!(drive(0), (true, None, true));
        assert_eq!(drive(49), (true, None, true));
        assert_eq!(drive(50), (true, Some(2), true));
        assert_eq!(drive(249), (true, Some(2), true));
        assert_eq!(drive(250), (false, Some(2), false));
        assert_eq!(drive(900), (false, Some(2), false));
    }

    #[test]
    fn a_paddle_tapped_faster_than_the_clutch_still_reaches_the_game_once() {
        let pedals = Pedals {
            automatic_clutch: true,
            ..Pedals::default()
        };
        let mut gearbox = Gearbox::default();
        let mut presses = 0;
        let mut last = false;
        for millis in (0..400).step_by(10) {
            let moved = Moved {
                up: millis < 20,
                ..Moved::default()
            };
            let drive = gearbox.drive(&Shifter::default(), &pedals, moved, at(1000 + millis));
            assert!(!drive.up || drive.clutch);
            presses += usize::from(drive.up && !last);
            last = drive.up;
        }
        assert_eq!((presses, last), (1, false));
    }
}
