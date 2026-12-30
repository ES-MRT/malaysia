use std::io;
use std::time::Duration;

use config::Force;
use gamepads::evdev::{
    Device, Effect, FF_AUTOCENTER, FF_CONSTANT, FF_DAMPER, FF_FRICTION, FF_GAIN, FF_SPRING,
};
use gamepads::force::{
    eased, resisting, shaped, share_left_by, towards_the_right, within_the_total,
};
use gamepads::uinput::Request;

const EFFECTS: usize = 16;
const NOTICED: f32 = 0.01;
const LONGEST_STEP: Duration = Duration::from_millis(10);
const STOP_FASTER: u32 = 20;

struct Own {
    kind: u16,
    id: Option<i16>,
    level: f32,
    sent: f32,
}

impl Own {
    fn of(kind: u16) -> Own {
        Own {
            kind,
            id: None,
            level: 0.0,
            sent: 0.0,
        }
    }

    fn send(&mut self, real: &Device, level: f32) -> io::Result<()> {
        if level == 0.0 {
            return self.id.take().map_or(Ok(()), |id| real.erase(id));
        }
        if self.id.is_some() && (level - self.sent).abs() < NOTICED {
            return Ok(());
        }
        let mut effect = match self.kind {
            FF_CONSTANT => Effect::constant(level, Duration::ZERO),
            kind => resisting(kind, level),
        };
        effect.id = self.id.unwrap_or(-1);
        let id = real.upload(&mut effect)?;
        self.sent = level;
        match self.id.replace(id) {
            Some(_) => Ok(()),
            None => real.play(id, true),
        }
    }
}

pub struct Forces {
    pub offered: Vec<u16>,
    asked: f32,
    games: [(Option<Effect>, bool); EFFECTS],
    games_at: f32,
    reshaped: bool,
    resisting: [Own; 3],
    centered: f32,
    stop: Own,
    gained: f32,
    ticked: Duration,
}

impl Forces {
    pub fn new(offered: Vec<u16>) -> Forces {
        Forces {
            offered,
            asked: 1.0,
            games: [(None, false); EFFECTS],
            games_at: 1.0,
            reshaped: false,
            resisting: [FF_SPRING, FF_DAMPER, FF_FRICTION].map(Own::of),
            centered: 0.0,
            stop: Own::of(FF_CONSTANT),
            gained: 0.0,
            ticked: Duration::ZERO,
        }
    }

    pub fn reshape(&mut self) {
        self.reshaped = true;
    }

    pub fn forget_the_game(&mut self) {
        self.games = [(None, false); EFFECTS];
        self.asked = 1.0;
    }

    fn offers(&self, kind: u16) -> bool {
        self.offered.contains(&kind)
    }

    pub fn total(&self, force: &Force) -> f32 {
        match force.on {
            true => force.total * share_left_by(&self.resisting.each_ref().map(|own| own.level)),
            false => 0.0,
        }
    }

    fn strength(&self, force: &Force) -> f32 {
        match self.offers(FF_GAIN) {
            true => 1.0,
            false => self.total(force) * self.asked,
        }
    }

    pub fn game_asks(&mut self, request: Request, force: &Force) -> Request {
        let game = |id: i16| usize::try_from(id).ok().filter(|index| *index < EFFECTS);
        match request {
            Request::Upload(effect) => {
                if let Some(index) = game(effect.id) {
                    self.games[index].0 = Some(effect);
                }
                return Request::Upload(shaped(effect, force, self.strength(force)));
            }
            Request::Erase(id) => {
                if let Some(index) = game(id) {
                    self.games[index] = (None, false);
                }
            }
            Request::Play(id, playing) => {
                if let Some(index) = game(id) {
                    self.games[index].1 = playing;
                }
            }
            Request::Gain(level) => self.asked = level as f32 / f32::from(u16::MAX),
        }
        request
    }

    pub fn games_again(&mut self, force: &Force) -> impl Iterator<Item = Request> {
        let strength = self.strength(force);
        let stale =
            std::mem::take(&mut self.reshaped) || (strength - self.games_at).abs() >= NOTICED;
        if stale {
            self.games_at = strength;
        }
        self.games
            .iter()
            .filter(move |_| stale)
            .filter_map(|(effect, _)| *effect)
            .map(move |effect| Request::Upload(shaped(effect, force, strength)))
    }

    pub fn moving(&self, force: &Force) -> bool {
        self.stop.level != 0.0
            || force.on
                && self
                    .wanted(force)
                    .iter()
                    .zip(&self.resisting)
                    .any(|(wanted, own)| *wanted != own.level)
    }

    fn wanted(&self, force: &Force) -> [f32; 3] {
        [
            (FF_SPRING, force.centering),
            (FF_DAMPER, force.damping),
            (FF_FRICTION, force.friction),
        ]
        .map(|(kind, level)| {
            let offered = self.offers(kind) || kind == FF_SPRING && self.offers(FF_AUTOCENTER);
            if force.on && offered { level } else { 0.0 }
        })
    }

    pub fn tick(&mut self, real: &Device, force: &Force, stop: f32, now: Duration) {
        let elapsed = now
            .saturating_sub(std::mem::replace(&mut self.ticked, now))
            .min(LONGEST_STEP);
        let wanted = self.wanted(force);
        for (own, wanted) in self.resisting.iter_mut().zip(wanted) {
            own.level = match force.on {
                true => eased(own.level, wanted, elapsed),
                false => 0.0,
            };
        }
        let total = self.total(force);
        let strength = self.strength(force);
        let gained = total * self.asked;
        if gained != self.gained && self.offers(FF_GAIN) && real.set_gain(gained).is_ok() {
            self.gained = gained;
        }
        let springs = self.offers(FF_SPRING);
        for own in &mut self.resisting {
            if own.kind != FF_SPRING || springs {
                let _ = own.send(real, own.level * strength);
            }
        }
        let centered = self.resisting[0].level * total;
        if !springs && (centered == 0.0 || (centered - self.centered).abs() >= NOTICED) {
            self.center(real, centered);
        }
        if self.offers(FF_CONSTANT) {
            let pushed = self
                .games
                .iter()
                .filter(|(_, playing)| *playing)
                .filter_map(|(effect, _)| *effect)
                .map(|effect| towards_the_right(&shaped(effect, force, 1.0)))
                .sum();
            let sign = if force.invert { -1.0 } else { 1.0 };
            let wanted = within_the_total(stop * sign, pushed);
            self.stop.level = match force.on {
                true => eased(self.stop.level, wanted, elapsed * STOP_FASTER),
                false => 0.0,
            };
            let _ = self.stop.send(real, self.stop.level * strength);
        }
    }

    fn center(&mut self, real: &Device, level: f32) {
        if self.centered != level && real.set_autocenter(level).is_ok() {
            self.centered = level;
        }
    }

    pub fn end(&mut self, real: &Device) {
        self.center(real, 0.0);
    }
}
