use std::f64::consts::{PI, TAU};

use config::{SOLAR_FARTHEST_TILT, SOLAR_ZOOM, SolarAim, SolarCamera, SolarSystem};

use super::camera::{ON_THE_MOON, near_bodies};
use super::math::{UP, Vector, length, minus, mixed, plus, times, toward};
use super::monitors::OwnView;
use super::universe::Universe;

const ORBIT_IN_A_HEIGHT: f64 = 2.4;
const FLIGHT_PACE: f64 = 0.7;
const FLIGHT_EASE: f64 = 6.0;
const STOPPED: f64 = 0.01;
const LONGEST_REACH: f64 = 40.0;
const NEAREST: f64 = 1.36;
const FARTHEST: f64 = 420.0;

pub(super) struct Flight {
    monitor: usize,
    wanted: Vector,
    pace: Vector,
}

impl Universe {
    pub fn on_the_ground(&self) -> bool {
        self.viewer.place == ON_THE_MOON
    }

    pub fn look(&mut self, monitor: usize, [across, down]: [f64; 2]) {
        let height = self.monitors[monitor].display.size[1];
        let by = match self.viewer_of(monitor).lens() {
            Some(lens) => 2.0 / (height * lens),
            None => -ORBIT_IN_A_HEIGHT / height,
        };
        self.turn(monitor, [-across * by, down * by]);
    }

    pub fn turn(&mut self, monitor: usize, [across, up]: [f64; 2]) {
        self.explore(monitor, |_, view| {
            view.turn = (view.turn + across + PI).rem_euclid(TAU) - PI;
            view.tilt = tilted(view.tilt + up);
        });
    }

    pub fn zoom(&mut self, monitor: usize, by: f64) {
        let [least, most] = SOLAR_ZOOM.map(f64::from);
        self.explore(monitor, |_, view| {
            view.zoom = (view.zoom + by).clamp(least, most);
        });
    }

    pub fn fly(&mut self, monitor: usize, wanted: Vector) {
        let pace = self.flight.take().map_or([0.0; 3], |flight| flight.pace);
        self.flight = Some(Flight {
            monitor,
            wanted,
            pace,
        });
    }

    pub fn explored(&mut self) -> Vec<(Option<String>, SolarAim)> {
        self.flight = None;
        let explored = std::mem::take(&mut self.explored);
        let aims = explored.into_iter().map(|monitor| {
            let shown = &self.monitors[monitor];
            let display = shown.own.map(|_| shown.display.identity.clone());
            (display, self.view_of(monitor).aim())
        });
        aims.collect()
    }

    pub(super) fn keep_flying(&mut self, delta: f64) {
        let Some(mut flight) = self.flight.take() else {
            return;
        };
        flight.pace = mixed(flight.pace, flight.wanted, toward(FLIGHT_EASE, delta));
        if flight.monitor >= self.monitors.len()
            || length(flight.wanted) == 0.0 && length(flight.pace) < STOPPED
        {
            return;
        }
        let pace = flight.pace;
        self.explore(flight.monitor, |universe, view| {
            if view.place == ON_THE_MOON {
                return;
            }
            let viewer = universe.viewer_of(flight.monitor);
            let system = universe.seen_by(&viewer);
            let shot = viewer.shot;
            if view.camera != SolarCamera::Free {
                let [turn, tilt] = viewer.aimed(&system, shot.forward);
                (view.turn, view.tilt, view.zoom) = (turn, tilted(tilt), 0.0);
                view.camera = SolarCamera::Free;
            }
            let near = |at| near_bodies(&system, at, shot.owner);
            let gaps = near(shot.at).map(|body| body.distance - body.radius);
            let gap = gaps.fold(LONGEST_REACH, f64::min).max(0.0);
            let [right, _] = viewer.axes();
            let step = plus(
                times(shot.forward, pace[2]),
                plus(times(right, pace[0]), times(UP, pace[1])),
            );
            let mut at = plus(shot.at, times(step, gap * FLIGHT_PACE * delta));
            for body in near(at) {
                let nearest = body.radius * NEAREST;
                if body.distance < nearest {
                    at = minus(body.at, times(body.toward, nearest));
                }
            }
            let out = length(at);
            if out > FARTHEST {
                at = times(at, FARTHEST / out);
            }
            view.flown = viewer.flown_to(&system, at);
        });
        self.flight = Some(flight);
    }

    fn explore(&mut self, monitor: usize, change: impl FnOnce(&Universe, &mut OwnView)) {
        if self.taken_over() || self.trip.is_some() {
            return;
        }
        let before = self.view_of(monitor);
        let mut view = before;
        change(self, &mut view);
        if view == before {
            return;
        }
        let jumps = self.still || view.camera != before.camera;
        let own = self.monitors[monitor].own.is_some();
        let shown = match self.main_monitor().filter(|_| !own) {
            Some(main) => main,
            None => monitor,
        };
        if !self.explored.contains(&shown) {
            self.explored.push(shown);
        }
        if own {
            self.monitors[shown].see(view, jumps);
            return;
        }
        let aim = view.aim();
        self.options = SolarSystem {
            camera: aim.camera,
            turn: aim.turn,
            tilt: aim.tilt,
            zoom: aim.zoom,
            flown: aim.flown,
            ..std::mem::take(&mut self.options)
        };
        self.viewer.camera = view.camera;
        self.viewer.yaw = view.turn;
        self.viewer.pitch = view.tilt;
        self.viewer.flown = view.flown;
        self.goal_zoom = view.zoom;
        if jumps {
            self.viewer.zoom = view.zoom;
            self.viewer.shot.focal = self.goal_focal();
        }
        self.viewer.shot = self.pose();
    }
}

impl OwnView {
    fn aim(self) -> SolarAim {
        SolarAim {
            camera: self.camera,
            turn: self.turn as f32,
            tilt: self.tilt as f32,
            zoom: self.zoom as f32,
            flown: self.flown.map(|part| part as f32),
        }
    }
}

fn tilted(tilt: f64) -> f64 {
    let farthest = f64::from(SOLAR_FARTHEST_TILT);
    tilt.clamp(-farthest, farthest)
}

#[cfg(test)]
mod tests {
    use config::{SolarEvent, SolarPlace};

    use super::super::monitors::SolarDisplay;
    use super::*;

    const STEP: f64 = 1.0 / 60.0;

    fn over(place: SolarPlace, camera: SolarCamera) -> Universe {
        let mut universe = Universe::new(true);
        universe.show(&SolarSystem {
            place,
            camera,
            events: false,
            ..SolarSystem::default()
        });
        universe.jump();
        universe.set_displays(vec![SolarDisplay::alone((1600, 1000))]);
        for _ in 0..60 {
            universe.advance(STEP);
        }
        universe
    }

    fn seen(universe: &Universe, way: Vector) -> [f64; 2] {
        universe.viewer.shot.on_screen(way).unwrap()
    }

    #[test]
    fn dragging_carries_the_sky_with_the_pointer() {
        for (place, camera) in [
            (SolarPlace::FromTheMoon, SolarCamera::Still),
            (SolarPlace::Earth, SolarCamera::Free),
        ] {
            let mut universe = over(place, camera);
            let star = universe.viewer.shot.forward;
            universe.look(0, [50.0, 30.0]);
            let [x, y] = seen(&universe, star);
            assert!((x - 0.1).abs() < 0.02, "{place:?} {x}");
            assert!((y + 0.06).abs() < 0.02, "{place:?} {y}");
        }
    }

    #[test]
    fn a_camera_takes_off_from_where_it_is_and_stays_where_it_is_left() {
        let mut universe = over(SolarPlace::Earth, SolarCamera::Drift);
        let before = universe.viewer.shot;
        universe.fly(0, [0.0, 0.0, 1.0]);
        universe.advance(STEP);
        let after = universe.viewer.shot;
        assert!(length(minus(after.at, before.at)) < 0.02);
        assert!(length(minus(after.forward, before.forward)) < 0.02);
        for _ in 0..90 {
            universe.advance(STEP);
        }
        let flown = length(minus(universe.viewer.shot.at, before.at));
        assert!(flown > 0.1, "{flown}");
        universe.fly(0, [0.0; 3]);
        for _ in 0..90 {
            universe.advance(STEP);
        }
        let aims = universe.explored();
        let [(None, aim)] = &aims[..] else {
            panic!("{aims:?}");
        };
        assert_eq!(aim.camera, SolarCamera::Free);
        let left = universe.viewer.shot;
        universe.show(&SolarSystem {
            place: SolarPlace::Earth,
            camera: aim.camera,
            turn: aim.turn,
            tilt: aim.tilt,
            zoom: aim.zoom,
            flown: aim.flown,
            events: false,
            ..SolarSystem::default()
        });
        universe.advance(STEP);
        assert!(length(minus(universe.viewer.shot.at, left.at)) < 0.02);
        assert!(length(minus(universe.viewer.shot.forward, left.forward)) < 0.01);
    }

    #[test]
    fn an_event_that_takes_the_camera_brings_it_home_and_then_gives_it_back() {
        let mut universe = over(SolarPlace::Earth, SolarCamera::Still);
        universe.fly(0, [0.0, 0.0, -4.0]);
        for _ in 0..200 {
            universe.advance(STEP);
        }
        universe.fly(0, [0.0; 3]);
        for _ in 0..90 {
            universe.advance(STEP);
        }
        let left = universe.view_of(0);
        universe.launch(SolarEvent::Incursion);
        let mut seen = false;
        for _ in 0..70 * 60 {
            universe.advance(STEP);
            if universe.taken_over() {
                seen = true;
                assert!(!universe.viewer.flies());
            }
        }
        assert!(seen && !universe.taken_over());
        let back = universe.view_of(0);
        assert_eq!(back.camera, SolarCamera::Free);
        let moved = length(minus(back.flown, left.flown));
        assert!(moved < 0.001, "{moved}");
    }

    #[test]
    fn a_free_camera_never_enters_a_world_nor_leaves_the_system() {
        let mut universe = over(SolarPlace::Jupiter, SolarCamera::Free);
        universe.fly(0, [0.0, 0.0, 4.0]);
        for frame in 0..3000 {
            universe.advance(STEP);
            let shot = universe.viewer.shot;
            for body in universe.viewer.near(&universe.system) {
                assert!(body.distance > body.radius, "frame {frame}");
            }
            assert!(length(shot.at) < FARTHEST * 1.01);
        }
    }
}
