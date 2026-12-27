use std::hash::{BuildHasher, Hasher, RandomState};

use config::{SolarCamera, SolarEvent, SolarNames, SolarPlace, SolarSystem};

use super::camera::{
    EARTH_PLACE, FOCAL, MOON_PLACE, ON_THE_MOON, Owner, PLACE_COUNT, SUN_PLACE, Shot, Trip, Viewer,
    WHOLE_SYSTEM, angle_of, is_near_earth, owner_of, point_of,
};
use super::creatures::Decks;
use super::events::{Act, Happening};
use super::explore::Flight;
use super::fleet;
use super::incursion::Countdown;
use super::math::{Chance, Vector, around, eased, toward};
use super::monitors::{Monitor, View};
use super::signals::{Channel, Living, Signals};
use super::system::{LANDING_PHASE, MOON_MONTH, System};

const REPEATED_CHANCE: u64 = 0x9E37_79B9_7F4A_7C15;
const LONGEST_STEP: f64 = 0.05;
const YEAR_SECONDS: f64 = 1200.0;
const FASTEST_DAYS: f64 = 45.0;
const TURN: f64 = std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolarNotice {
    Destination,
    Boarded,
    Speeding,
    NewUniverse,
    OtherEarth,
    Merging,
    Battleworld,
}

pub(super) struct Memory {
    pub eye: usize,
    pub mood: usize,
    pub horror: usize,
    pub entry: usize,
    pub exit: usize,
    pub decks: Decks,
}

pub struct Universe {
    pub(super) chance: Chance,
    pub(super) system: System,
    pub(super) signals: Signals,
    pub(super) living: Vec<Living>,
    pub(super) viewer: Viewer,
    pub(super) trip: Option<Trip>,
    pub(super) options: SolarSystem,
    pub(super) happenings: Vec<Happening>,
    pub(super) queued: Option<SolarEvent>,
    pub(super) awaiting: Option<SolarEvent>,
    pub(super) memory: Memory,
    pub(super) notices: Vec<SolarNotice>,
    pub(super) countdown: Option<Countdown>,
    pub(super) held_by_notice: bool,
    pub(super) monitors: Vec<Monitor>,
    pub(super) main_place: usize,
    pub(super) steering: Option<(f64, f64)>,
    pub(super) flight: Option<Flight>,
    pub(super) explored: Vec<usize>,
    pub(super) glow_width: f64,
    pub(super) pointer: Option<(usize, [f64; 2])>,
    pub(super) goal_zoom: f64,
    pub(super) rush: f64,
    pub(super) most_rush: f64,
    pub(super) telephoto: f64,
    pub(super) broken_craft: u16,
    pub(super) still: bool,
    pace: f64,
    rolled: f64,
}

impl Universe {
    pub fn new(repeated: bool) -> Universe {
        let chance = match repeated {
            true => REPEATED_CHANCE,
            false => RandomState::new().build_hasher().finish() | 1,
        };
        let mut universe = Universe {
            chance: Chance(chance),
            system: System::new(),
            signals: Signals::NONE,
            living: Vec::new(),
            viewer: Viewer::new(),
            trip: None,
            options: SolarSystem::default(),
            happenings: Vec::new(),
            queued: None,
            awaiting: None,
            memory: Memory {
                eye: usize::MAX,
                mood: usize::MAX,
                horror: usize::MAX,
                entry: usize::MAX,
                exit: usize::MAX,
                decks: Decks::default(),
            },
            notices: Vec::new(),
            countdown: None,
            held_by_notice: false,
            monitors: Vec::new(),
            main_place: WHOLE_SYSTEM,
            steering: None,
            flight: None,
            explored: Vec::new(),
            glow_width: 1.0,
            pointer: None,
            goal_zoom: 0.0,
            rush: 1.0,
            most_rush: 1.0,
            telephoto: 1.0,
            broken_craft: 0,
            still: false,
            pace: 20.0,
            rolled: 0.0,
        };
        universe.viewer.shot = universe.pose();
        universe
    }

    pub fn show(&mut self, options: &SolarSystem) {
        let viewed =
            |options: &SolarSystem| (options.turn, options.tilt, options.zoom, options.flown);
        let arrived = self.viewer.place != options.place as usize;
        if !self.taken_over() && !arrived && viewed(&self.options) != viewed(options) {
            self.aim(options);
        }
        if self.options.camera != options.camera {
            self.viewer.camera = options.camera;
            self.travel(false);
        }
        self.options = options.clone();
        if !options.notices || !options.offers(SolarEvent::Incursion) {
            self.countdown = None;
        }
        self.place_monitors();
        if self.still {
            self.jump();
        }
    }

    fn aim(&mut self, options: &SolarSystem) {
        self.viewer.yaw = f64::from(options.turn);
        self.viewer.pitch = f64::from(options.tilt);
        self.goal_zoom = f64::from(options.zoom);
        self.viewer.flown = options.flown.map(f64::from);
    }

    fn aim_as_chosen(&mut self) {
        let options = std::mem::take(&mut self.options);
        self.aim(&options);
        self.options = options;
    }

    pub fn jump(&mut self) {
        self.go(self.options.place as usize);
        self.arrive();
    }

    pub fn set_still(&mut self, still: bool) {
        self.still = still;
    }

    pub fn follows_pointer(&self) -> bool {
        let hovered = |options: &SolarSystem| options.names == SolarNames::Hover;
        let displays = self.options.displays.keys();
        hovered(&self.options)
            || displays
                .into_iter()
                .any(|display| hovered(&self.options.on(display)))
    }

    pub fn point_at(&mut self, monitor: usize, at: Option<[f64; 2]>) {
        match at {
            Some(at) => self.pointer = Some((monitor, at)),
            None if self.pointer.is_some_and(|(shown, _)| shown == monitor) => self.pointer = None,
            None => {}
        }
    }

    pub fn take_notices(&mut self) -> std::vec::Drain<'_, SolarNotice> {
        self.notices.drain(..)
    }

    pub fn notice_closed(&mut self, notice: SolarNotice) {
        if notice == SolarNotice::Destination {
            self.held_by_notice = false;
        }
    }

    pub(super) fn notify(&mut self, notice: SolarNotice) {
        if self.options.notices {
            self.notices.push(notice);
        }
    }

    pub(super) fn pose(&self) -> Shot {
        self.viewer.pose(&self.system, self.still)
    }

    pub(super) fn travel(&mut self, long: bool) {
        let from = self.viewer.shot;
        self.viewer.since = self.system.seconds;
        let target = point_of(&self.system, self.viewer.place);
        self.trip = Some(Trip::new(from, &self.pose(), target, long));
        if self.still {
            self.arrive();
        }
    }

    pub(super) fn arrive(&mut self) {
        self.trip = None;
        self.main_place = self.viewer.place;
        self.viewer.shot.owner = owner_of(self.viewer.place);
        self.viewer.shot.grown = whole(self.viewer.place);
        self.system.grown = self.viewer.shot.grown;
        self.system.moon_away = f64::from(u8::from(self.viewer.place == ON_THE_MOON));
        self.system.settle();
        self.viewer.zoom = self.goal_zoom;
        self.viewer.shot.focal = self.goal_focal();
        self.viewer.shot = self.pose();
    }

    pub(super) fn go(&mut self, place: usize) {
        self.viewer.place = place;
        self.viewer.yaw = 0.0;
        self.viewer.pitch = 0.0;
        self.viewer.flown = [0.0; 3];
        self.goal_zoom = 0.0;
        if place == self.options.place as usize {
            self.aim_as_chosen();
        }
        self.viewer.zoom = self.goal_zoom;
        let far = self.viewer.shot.owner != Owner::World(super::system::EARTH);
        match place {
            MOON_PLACE if far => self.system.light_the_moon(),
            ON_THE_MOON => self.system.land(far || self.still),
            _ => {}
        }
        self.travel(true);
    }

    pub(super) fn takeover(&self) -> Option<&Happening> {
        self.happenings
            .iter()
            .find(|happening| happening.channel().takes_over())
    }

    pub(super) fn taken_over(&self) -> bool {
        self.takeover().is_some()
    }

    pub(super) fn goal_focal(&self) -> f64 {
        self.viewer.lens().unwrap_or(FOCAL * self.telephoto)
    }

    pub fn advance(&mut self, elapsed: f64) {
        let delta = elapsed.min(LONGEST_STEP);
        self.keep_flying(delta);
        if self.still || delta <= 0.0 {
            self.move_monitors(0.0);
            return;
        }
        self.advance_time(delta);
        if let Some(trip) = &mut self.trip {
            trip.advance(delta);
            self.system.grown = trip.grown(self.viewer.place);
        }
        if self.trip.as_ref().is_none_or(Trip::halfway) {
            self.main_place = self.viewer.place;
        }
        if self.trip.is_some() && self.viewer.place == ON_THE_MOON && !self.taken_over() {
            self.system.steer_moon(LANDING_PHASE, toward(2.5, delta));
        }
        self.viewer.shot.grown = self.system.grown;
        self.system.settle();
        let pose = self.pose();
        self.viewer.shot = match &self.trip {
            Some(trip) => {
                if trip.halfway() {
                    self.viewer.shot.owner = owner_of(self.viewer.place);
                }
                Shot {
                    owner: self.viewer.shot.owner,
                    ..trip.shot(&pose, point_of(&self.system, self.viewer.place))
                }
            }
            None => pose,
        };
        if self.trip.as_ref().is_some_and(Trip::ended) {
            self.trip = None;
        }
        self.advance_events(delta);
        self.advance_countdown(delta);
        self.break_craft();
        self.move_monitors(delta);
    }

    fn advance_time(&mut self, delta: f64) {
        let speed = f64::from(self.options.speed);
        let place = self.viewer.place;
        let system = &mut self.system;
        system.seconds += delta;
        self.viewer.zoom += (self.goal_zoom - self.viewer.zoom) * toward(8.0, delta);
        let days = match self.rush > 1.0 {
            true => (speed.max(1.0) * self.rush).min(FASTEST_DAYS),
            false => speed,
        };
        system.world_seconds += delta * days;
        let month_pace = match place {
            ON_THE_MOON => 0.1,
            MOON_PLACE => 0.35,
            _ => 1.0,
        };
        let step = self.moon_step(delta * days * TURN / MOON_MONTH * month_pace, delta);
        let system = &mut self.system;
        system.month += step;
        if let Some((phase, part)) = self.steering.take() {
            system.steer_moon(phase, part);
        }
        let away = f64::from(u8::from(place == ON_THE_MOON));
        system.moon_away += (away - system.moon_away) * toward(1.6, delta);
        let pace = if place <= SUN_PLACE { 20.0 } else { 1.0 };
        self.pace += (pace - self.pace) * toward(3.0, delta);
        let yearly = self.pace * TURN / YEAR_SECONDS;
        let turned = if self.rush > 1.0 {
            let most = match place {
                WHOLE_SYSTEM => 3.2 * (2.4 * system.blur).exp(),
                _ => 1.0,
            };
            let rate = if system.blur > 0.0 { 2.0 } else { 0.7 };
            self.most_rush += (most - self.most_rush) * toward(rate, delta);
            delta * (speed.max(1.0) * self.rush * yearly).min(self.most_rush)
        } else {
            delta * speed * yearly
        };
        system.turned += turned;
        system.belt_turned += turned.min(3.2 * delta);
        system.swirl += delta * system.blur * system.blur * 2.2;
        let focal = self.goal_focal();
        self.viewer.shot.focal += (focal - self.viewer.shot.focal) * toward(8.0, delta);
    }

    pub(super) fn year_pace(&self) -> f64 {
        f64::from(self.options.speed) * self.pace * TURN / YEAR_SECONDS
    }

    fn advance_events(&mut self, delta: f64) {
        if self.trip.is_none()
            && let Some(event) = self.queued.take()
            && happens_at(event, self.viewer.place)
        {
            self.start(event, self.viewer.place, false);
        }
        let mut index = 0;
        while index < self.happenings.len() {
            let mut happening = self.happenings.remove(index);
            let delta = delta / self.options.times_longer(happening.event);
            happening.seconds += delta;
            match happening.channel().takes_over() {
                true => self.run(&mut happening, delta),
                false => self.watched_at(happening.place, |universe| {
                    universe.run(&mut happening, delta);
                }),
            }
            if happening.ended() {
                self.clear(happening.channel());
                if happening.channel().takes_over() {
                    self.viewer.camera = self.options.camera;
                    self.aim_as_chosen();
                    self.travel(false);
                }
            } else {
                self.happenings.insert(index, happening);
                index += 1;
            }
        }
        if !self.options.events {
            self.awaiting = None;
        }
        if self.trip.is_some() || self.taken_over() || self.queued.is_some() {
            return;
        }
        if let Some(event) = self.awaiting {
            if self.happenings.is_empty() {
                self.awaiting = None;
                self.launch(event);
            }
            return;
        }
        let chosen = self.options.place as usize;
        if self.viewer.place != chosen {
            self.go(chosen);
            return;
        }
        self.rolled += delta;
        if self.rolled >= 1.0 && self.options.events {
            self.rolled = 0.0;
            self.roll();
        }
    }

    fn roll(&mut self) {
        for event in SolarEvent::ALL {
            let channel = channel_of(event);
            let unlucky = self.chance.part() >= 1.0 / (60.0 * self.options.minutes_between(event));
            if unlucky || self.is_happening(channel) || !self.options.happens_at_random(event) {
                continue;
            }
            if !channel.takes_over() {
                let place = self.somewhere(event);
                self.start(event, place, true);
            } else if !is_near_earth(self.viewer.place) {
                continue;
            } else if event == SolarEvent::Incursion && self.options.notices {
                self.announce_incursion();
            } else {
                self.awaiting = Some(event);
                return;
            }
        }
    }

    fn watched_places(&self) -> impl Iterator<Item = usize> {
        let own = self.monitors.iter().filter_map(Monitor::own_place);
        std::iter::once(self.viewer.place).chain(own)
    }

    fn somewhere(&mut self, event: SolarEvent) -> usize {
        let fits = |place: &usize| happens_at(event, *place);
        let watched: Vec<usize> = self.watched_places().filter(fits).collect();
        if seen_everywhere(channel_of(event))
            && let Some(place) = watched.first()
        {
            return *place;
        }
        let places = match watched.is_empty() || self.chance.part() < 0.5 {
            true => (0..PLACE_COUNT).filter(fits).collect(),
            false => watched,
        };
        places[self.chance.below(places.len())]
    }

    pub fn launch(&mut self, event: SolarEvent) {
        if self.still {
            return;
        }
        let watched = self
            .watched_places()
            .find(|place| happens_at(event, *place));
        if !channel_of(event).takes_over() {
            if !self.taken_over() {
                let place = watched.unwrap_or(first_place(event));
                self.start(event, place, false);
            }
            return;
        }
        self.awaiting = None;
        let here = happens_at(event, self.viewer.place);
        let fits = here && !self.viewer.flies();
        if self.viewer.camera == SolarCamera::Free {
            self.viewer.camera = SolarCamera::Still;
        }
        if fits && self.trip.is_none() {
            self.start(event, self.viewer.place, false);
            return;
        }
        if !fits {
            self.go(match self.viewer.place {
                place if here => place,
                MOON_PLACE => ON_THE_MOON,
                _ => EARTH_PLACE,
            });
        }
        self.queued = Some(event);
    }

    fn start(&mut self, event: SolarEvent, place: usize, scattered: bool) {
        let channel = channel_of(event);
        if channel.takes_over() {
            self.awaiting = None;
            while let Some(happening) = self.happenings.pop() {
                self.clear(happening.channel());
            }
        }
        self.happenings.retain(|other| other.channel() != channel);
        self.clear(channel);
        let scatters = matches!(
            channel,
            Channel::Comet | Channel::Lens | Channel::Nova | Channel::Drifter
        );
        let sky = (scattered && scatters && self.chance.part() < 0.5).then(|| {
            let height = self.chance.part() * 1.2 - 0.6;
            let level = (1.0 - height * height).sqrt();
            around([level, height, 0.0], self.chance.part() * TURN)
        });
        let act = self.watched_at(place, |universe| universe.begin(event, sky));
        self.happenings.push(Happening {
            event,
            act,
            seconds: 0.0,
            place,
            angle: angle_of(&self.system, place),
        });
    }

    fn clear(&mut self, channel: Channel) {
        self.signals.clear(channel);
        match channel {
            Channel::Incursion => {
                self.broken_craft = 0;
                self.telephoto = 1.0;
            }
            Channel::Heaven => {
                self.system.blur = 0.0;
                self.system.closeness = 1.0;
                self.rush = 1.0;
                self.living.clear();
            }
            _ => {}
        }
    }

    pub(super) fn is_happening(&self, channel: Channel) -> bool {
        self.happenings
            .iter()
            .any(|happening| happening.channel() == channel)
    }

    pub(super) fn turned_since(&self, happening: &Happening) -> f64 {
        angle_of(&self.system, happening.place) - happening.angle
    }

    pub(super) fn carried(&self, happening: &Happening, at: Vector) -> Vector {
        around(at, self.turned_since(happening))
    }

    fn break_craft(&mut self) {
        if let Some(twin) = self.signals.twin {
            self.broken_craft |= fleet::hit_by(&self.system, twin);
        }
    }

    pub(super) fn hides_craft(&self, view: &View) -> bool {
        !view.craft
            || self.rush > 20.0
            || self.system.closeness < 1.0
            || self.signals.reset[1] > 1.0
            || !self.living.is_empty()
    }

    pub fn rushing(&self) -> Option<f64> {
        let happening = self.takeover()?;
        let Act::Heaven(heaven) = &happening.act else {
            return None;
        };
        heaven.counter(happening.seconds, self.rush)
    }

    pub(super) fn sees_from_here(&self, direction: Vector) -> bool {
        self.viewer.sees(&self.system, direction)
    }
}

pub(super) fn whole(place: usize) -> f64 {
    f64::from(u8::from(place == WHOLE_SYSTEM))
}

pub(super) fn channel_of(event: SolarEvent) -> Channel {
    match event {
        SolarEvent::Comet => Channel::Comet,
        SolarEvent::Wormhole => Channel::Lens,
        SolarEvent::Eye => Channel::Eye,
        SolarEvent::CosmicHorror => Channel::Horror,
        SolarEvent::StarOfBethlehem => Channel::Bethlehem,
        SolarEvent::Magi | SolarEvent::Constellation => Channel::Figure,
        SolarEvent::LadyOfTheSun => Channel::Lady,
        SolarEvent::Nova => Channel::Nova,
        SolarEvent::Lightning => Channel::Bolt,
        SolarEvent::Flare => Channel::Flare,
        SolarEvent::ManholeCover
        | SolarEvent::Mug
        | SolarEvent::Probe
        | SolarEvent::KryptonianShip
        | SolarEvent::SaiyanPod => Channel::Drifter,
        SolarEvent::SolarEclipse | SolarEvent::LunarEclipse => Channel::Eclipse,
        SolarEvent::Incursion => Channel::Incursion,
        SolarEvent::MadeInHeaven => Channel::Heaven,
    }
}

pub(super) fn seen_everywhere(channel: Channel) -> bool {
    channel.takes_over()
        || matches!(
            channel,
            Channel::Bethlehem
                | Channel::Figure
                | Channel::Nova
                | Channel::Bolt
                | Channel::Flare
                | Channel::Eclipse
        )
}

fn first_place(event: SolarEvent) -> usize {
    match event {
        SolarEvent::Mug | SolarEvent::SolarEclipse | SolarEvent::LunarEclipse => EARTH_PLACE,
        SolarEvent::LadyOfTheSun | SolarEvent::Flare => SUN_PLACE,
        SolarEvent::Lightning => SolarPlace::Jupiter as usize,
        _ => WHOLE_SYSTEM,
    }
}

fn happens_at(event: SolarEvent, place: usize) -> bool {
    match event {
        SolarEvent::Mug
        | SolarEvent::SolarEclipse
        | SolarEvent::LunarEclipse
        | SolarEvent::LadyOfTheSun
        | SolarEvent::Flare => place == first_place(event),
        SolarEvent::Incursion | SolarEvent::MadeInHeaven => {
            matches!(place, EARTH_PLACE | ON_THE_MOON)
        }
        SolarEvent::Lightning => matches!(place, 0 | 3 | 4 | 6 | 7 | 8 | 9 | ON_THE_MOON),
        _ => true,
    }
}

const _: () = assert!(EARTH_PLACE == SolarPlace::Earth as usize);

pub(super) fn faded(seconds: f64, start: [f64; 2], end: [f64; 2]) -> f64 {
    eased(seconds, start[0], start[1]) * (1.0 - eased(seconds, end[0], end[1]))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::math::{dot, length, minus, way};
    use super::super::monitors::SolarDisplay;
    use super::super::system::EARTH;
    use super::*;

    const STEP: f64 = 1.0 / 30.0;

    fn universe(place: SolarPlace, displays: &[[f64; 4]]) -> Universe {
        let mut universe = Universe::new(true);
        universe.set_displays(
            (0..)
                .zip(displays)
                .map(|(id, [x, y, width, height])| SolarDisplay {
                    id,
                    identity: id.to_string(),
                    main: id == 0,
                    at: [*x, *y],
                    size: [*width, *height],
                })
                .collect(),
        );
        universe.show(&SolarSystem {
            place,
            events: false,
            ..SolarSystem::default()
        });
        universe.jump();
        universe
    }

    fn run(universe: &mut Universe, seconds: f64, mut watch: impl FnMut(&mut Universe)) {
        for _ in 0..(seconds / STEP) as usize {
            universe.advance(STEP);
            watch(universe);
        }
    }

    #[test]
    fn every_event_ends_from_any_place_and_only_the_two_great_ones_move_the_camera() {
        for (index, place) in SolarPlace::ALL.into_iter().enumerate() {
            for event in SolarEvent::ALL {
                let mut universe = universe(place, &[[0.0, 0.0, 1600.0, 1000.0]]);
                universe.launch(event);
                let mut happened = false;
                let aimed = |universe: &Universe| {
                    let viewer = &universe.viewer;
                    let zoom = universe.goal_zoom;
                    (
                        viewer.place,
                        viewer.yaw,
                        viewer.pitch,
                        zoom,
                        universe.telephoto,
                    )
                };
                let chosen = aimed(&universe);
                run(&mut universe, 160.0, |universe| {
                    happened |= universe.is_happening(channel_of(event));
                    assert!(channel_of(event).takes_over() || aimed(universe) == chosen);
                    let shot = universe.monitors[0].shot;
                    assert!(length(shot.at).is_finite() && length(shot.forward) > 0.99);
                    let notices: Vec<_> = universe.take_notices().collect();
                    for notice in notices {
                        universe.notice_closed(notice);
                    }
                });
                assert!(happened, "{event:?} from {place:?}");
                assert!(universe.happenings.is_empty(), "{event:?} from {place:?}");
                assert_eq!(universe.viewer.place, index, "{event:?} from {place:?}");
            }
        }
        assert_eq!(SolarPlace::ALL.len(), PLACE_COUNT);
    }

    #[test]
    fn an_event_somewhere_else_is_not_seen_until_you_go_there() {
        let mut universe = universe(SolarPlace::Saturn, &[[0.0, 0.0, 1600.0, 1000.0]]);
        universe.start(SolarEvent::Comet, SolarPlace::Mars as usize, false);
        run(&mut universe, 6.0, |universe| {
            assert_eq!(universe.view(0).signals.comet[3], 0.0);
        });
        universe.options.place = SolarPlace::Mars;
        run(&mut universe, 6.0, |_| {});
        assert!(universe.view(0).signals.comet[3] > 0.5);
    }

    #[test]
    fn at_random_only_natural_events_happen_unless_fantasy_is_let_in() {
        for natural in [true, false] {
            let mut universe = universe(SolarPlace::Earth, &[[0.0, 0.0, 1600.0, 1000.0]]);
            universe.show(&SolarSystem {
                place: SolarPlace::Earth,
                natural,
                notices: false,
                ..SolarSystem::default()
            });
            let mut fantastic = false;
            for _ in 0..200_000 {
                universe.roll();
                let started = universe.happenings.iter().map(|it| it.event);
                let mut started = started.chain(universe.awaiting);
                fantastic |= started.any(|event| !event.is_natural());
                universe.happenings.clear();
                universe.awaiting = None;
            }
            assert_eq!(fantastic, !natural);
        }
    }

    #[test]
    fn an_eclipse_puts_the_moon_between_the_sun_and_the_earth_or_behind_it() {
        for (event, side) in [
            (SolarEvent::SolarEclipse, -1.0),
            (SolarEvent::LunarEclipse, 1.0),
        ] {
            let mut universe = universe(SolarPlace::Earth, &[[0.0, 0.0, 1600.0, 1000.0]]);
            universe.launch(event);
            let mut lined_up = false;
            run(&mut universe, 34.0, |universe| {
                let earth = universe.system.places[EARTH];
                let moon = minus(universe.system.moon, earth);
                let along = dot(way(moon), way(earth)) * side;
                lined_up |= along > 0.99 && universe.signals.eclipse > 0.9;
            });
            assert!(lined_up, "{event:?}");
            assert_eq!(universe.signals.eclipse, 0.0);
        }
    }

    #[test]
    fn whoever_stands_on_the_moon_stays_on_its_ground_while_an_event_moves_it() {
        for event in [
            SolarEvent::SolarEclipse,
            SolarEvent::LunarEclipse,
            SolarEvent::Incursion,
            SolarEvent::MadeInHeaven,
        ] {
            let mut universe = universe(SolarPlace::FromTheMoon, &[[0.0, 0.0, 1600.0, 1000.0]]);
            universe.launch(event);
            run(&mut universe, 40.0, |universe| {
                let View { system, shot, .. } = universe.view(0);
                let height = length(minus(shot.at, system.moon)) / system.moon_radius();
                assert!((height - 1.015).abs() < 1e-3, "{event:?} at {height}");
            });
        }
    }

    #[test]
    fn the_moon_never_goes_through_the_other_earth() {
        for start in 0..24 {
            let place = match start % 2 {
                0 => SolarPlace::Earth,
                _ => SolarPlace::FromTheMoon,
            };
            let mut universe = universe(place, &[[0.0, 0.0, 1600.0, 1000.0]]);
            universe.system.month = f64::from(start) * TURN / 24.0;
            universe.launch(SolarEvent::Incursion);
            run(&mut universe, 40.0, |universe| {
                let Some(twin) = universe.signals.twin else {
                    return;
                };
                let system = &universe.system;
                let apart = length(minus(system.moon, twin));
                let touching = system.radii[EARTH] + system.moon_radius();
                assert!(apart > touching, "the month started at {start} of 24");
            });
        }
    }

    #[test]
    fn made_in_heaven_waits_for_its_first_notice_to_close_before_the_light() {
        let mut universe = universe(SolarPlace::Earth, &[[0.0, 0.0, 1600.0, 1000.0]]);
        universe.launch(SolarEvent::MadeInHeaven);
        run(&mut universe, 20.0, |_| {});
        assert_eq!(universe.signals.cross_light[3], 0.0);
        universe.notice_closed(SolarNotice::Destination);
        run(&mut universe, 3.0, |_| {});
        assert!(universe.signals.cross_light[3] > 0.0);
    }

    #[test]
    fn an_incursion_is_announced_eight_hours_before_and_accepting_it_leaves_seconds() {
        let mut universe = universe(SolarPlace::Saturn, &[[0.0, 0.0, 1600.0, 1000.0]]);
        universe.announce_incursion();
        assert!(universe.incursion_in() > Some(Duration::from_secs(7 * 3600)));
        assert!(universe.take_notices().eq([SolarNotice::OtherEarth]));
        universe.accept_incursion();
        assert!(universe.incursion_in() < Some(Duration::from_secs(7)));
    }

    #[test]
    fn a_display_with_its_own_view_leaves_the_shared_space_and_one_with_its_own_colors_stays() {
        let displays = [[0.0, 0.0, 1600.0, 1000.0], [1600.0, 0.0, 1600.0, 1000.0]];
        let shown = |own: &str| {
            let mut universe = universe(SolarPlace::Saturn, &displays);
            let own = own.parse().unwrap();
            universe.set_still(true);
            universe.show(&SolarSystem {
                place: SolarPlace::Saturn,
                displays: [("1".to_owned(), own)].into(),
                ..SolarSystem::default()
            });
            universe.advance(STEP);
            let [main, other] = &universe.monitors[..] else {
                panic!("two displays");
            };
            (main.shot, other.shot, other.options.palette)
        };
        let saturn = |zoom: f64| shown(&format!("place = \"saturn\"\nzoom = {zoom:.1}"));
        let away = |(main, other, _): (Shot, Shot, _)| length(minus(main.at, other.at));
        assert!(away(saturn(0.0)) < 1e-6);
        assert!(away(saturn(2.0)) > 1.0);
        let (main, colored, palette) = shown("palette = \"ember\"");
        assert_eq!(palette, config::SolarPalette::Ember);
        let (_, shared, _) = shown("");
        assert!(length(minus(main.at, colored.at)) < 1e-6);
        assert!(length(minus(shared.forward, colored.forward)) < 1e-6);
        assert!(length(minus(main.forward, colored.forward)) < 1e-6);
        assert!(colored.shift[0] - main.shift[0] > 1.0);
    }

    const DESK: [[f64; 4]; 3] = [
        [0.0, 0.0, 1600.0, 1000.0],
        [1600.0, 0.0, 1600.0, 1000.0],
        [-900.0, -250.0, 900.0, 1500.0],
    ];

    #[test]
    fn the_sky_and_the_moon_go_on_from_one_display_to_the_next_without_a_jump() {
        for place in [SolarPlace::Saturn, SolarPlace::FromTheMoon] {
            let mut universe = universe(place, &DESK);
            universe.advance(STEP);
            let seen = |monitor: usize, x: f64, y: f64| {
                let shown = &universe.monitors[monitor];
                let [left, up] = shown.display.at;
                let [width, height] = shown.display.size;
                let [aside, raised] = shown.shot.shift;
                let across = (2.0 * (x - left) - width) / height + aside;
                let upward = 1.0 - 2.0 * (y - up) / height + raised;
                shown.shot.way_through([across, upward])
            };
            for y in [10.0, 500.0, 990.0] {
                assert!(length(minus(seen(0, 1600.0, y), seen(1, 1600.0, y))) < 1e-9);
                assert!(length(minus(seen(0, 0.0, y), seen(2, 0.0, y))) < 1e-9);
            }
        }
    }

    #[test]
    fn what_the_lens_shows_at_a_point_is_found_again_at_that_point() {
        for arc in [0.0, 0.4, 1.0] {
            let shot = Shot {
                arc,
                ..universe(SolarPlace::Saturn, &DESK).viewer.shot
            };
            for at in [[0.0, 0.0], [1.6, 1.0], [-2.4, 0.7]] {
                let [x, y] = shot.on_screen(shot.way_through(at)).unwrap();
                assert!((x - at[0]).hypot(y - at[1]) < 1e-9);
            }
        }
    }
}
