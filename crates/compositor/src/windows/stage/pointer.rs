use std::time::Duration;

use ctdesign::DRAG;
use design::{
    STAGE_CARD_GROWS, STAGE_CARD_PRESSES, STAGE_CARRIED_GROWS, STAGE_REVEAL_DELAY_MS,
    STAGE_REVEAL_EDGE,
};
use smithay::backend::input::{InputTime, MouseButton};
use smithay::output::Output;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::utils::{Logical, Point, SERIAL_COUNTER};

use super::cards::Flight;
use super::strip::{Place, Strip};
use super::{Key, Pile, Scene, set_of};
use crate::displays::output_geometry;
use crate::state::State;
use crate::windows::frame::Window;
use crate::windows::window_grab::{Drag, WindowGrab};

const DELAY: Duration = Duration::from_millis(STAGE_REVEAL_DELAY_MS);

#[derive(Clone, Copy)]
pub enum Deed {
    Join,
    Close,
    Hide,
}

impl Deed {
    pub fn from_key(key: &str) -> Option<Deed> {
        match key {
            "join" => Some(Deed::Join),
            "close" => Some(Deed::Close),
            "hide" => Some(Deed::Hide),
            _ => None,
        }
    }
}

pub(super) struct Press {
    space: usize,
    display: Output,
    key: Key,
    from: Point<f64, Logical>,
    at: Point<f64, Logical>,
    pub moved: bool,
    joins: bool,
}

impl Press {
    fn holds(&self, scene: &Scene, pile: &Pile) -> bool {
        self.space == scene.space && self.display == scene.display && self.key == pile.key
    }

    pub(super) fn carries(&self, scene: &Scene, pile: &Pile) -> bool {
        self.moved && self.holds(scene, pile)
    }

    pub(super) fn carried(&self, place: Place, strip: &Strip) -> Place {
        let moved = self.at - self.from;
        let away = (moved.x.abs() / strip.zone().size.w).min(1.0);
        Place {
            centre: place.centre + moved,
            turn: place.turn * (1.0 - away),
            ..place.grown(1.0 + (STAGE_CARRIED_GROWS - 1.0) * away)
        }
    }
}

impl State {
    fn pile_under(&self, location: Point<f64, Logical>) -> Option<(usize, usize)> {
        let at = self.scene_on(self.output_at(location)?)?;
        let scene = &self.stage.scenes[at];
        let under = |pile: &Pile| {
            let bounds = scene.front_bounds(pile);
            pile.faded.at_least(1.0)
                && bounds.is_some_and(|bounds| {
                    bounds.contains(location) || scene.strip.icon(bounds, 0).contains(location)
                })
        };
        let pile = scene
            .piles
            .iter()
            .position(under)
            .filter(|_| scene.shown.at_least(1.0))?;
        Some((at, pile))
    }

    pub fn strip_holds(&self, location: Point<f64, Logical>) -> bool {
        self.stage.press.is_some() || self.pile_under(location).is_some()
    }

    pub(super) fn moved_window(&self) -> Option<Window> {
        let pointer = self.seat.get_pointer().unwrap();
        let moved = pointer.with_grab(|_, grab| {
            let grab = grab.downcast_ref::<WindowGrab>()?;
            let Drag::Move { initial, .. } = &grab.drag else {
                return None;
            };
            let desktop = self.shown_desktop_of(&grab.window)?;
            let moved = desktop.element_location(&grab.window)? != initial.loc;
            moved.then(|| grab.window.clone())
        });
        moved.flatten()
    }

    pub fn track_strip(&mut self, location: Point<f64, Logical>) {
        if self.stage.scenes.is_empty() {
            return;
        }
        let now = self.start_time.elapsed();
        if let Some(press) = &mut self.stage.press {
            press.at = location;
            let moved = location - press.from;
            press.moved |= moved.x.hypot(moved.y) >= f64::from(DRAG.threshold);
        }
        let under = self
            .pile_under(location)
            .filter(|_| !self.expansion.open && !self.expansion.revealed);
        let pressed = self.stage.press.is_some();
        for (at, scene) in self.stage.scenes.iter_mut().enumerate() {
            for (index, pile) in scene.piles.iter_mut().enumerate() {
                let swell = match under == Some((at, index)) {
                    true if pressed => STAGE_CARD_PRESSES,
                    true => STAGE_CARD_GROWS,
                    false => 1.0,
                };
                pile.swell.aim(swell, now);
            }
        }
        self.track_strip_edge(location, now);
    }

    fn track_strip_edge(&mut self, location: Point<f64, Logical>, now: Duration) {
        let Some(display) = self.output_at(location).cloned() else {
            return;
        };
        let here = self.scene_on(&display);
        let held = self.stage.press.is_some();
        for (at, scene) in self.stage.scenes.iter_mut().enumerate() {
            let inside = here == Some(at) && scene.strip.zone().contains(location);
            scene.revealed &= held || inside || scene.strip.beyond(location);
        }
        let screen = output_geometry(&display).to_f64();
        let free = !self.seat.get_pointer().unwrap().is_grabbed();
        let at_edge = here.is_some_and(|at| {
            let scene = &self.stage.scenes[at];
            let touches = match free {
                true => scene.strip.at_edge(location, STAGE_REVEAL_EDGE),
                false if scene.strip.at_right => location.x >= screen.loc.x + screen.size.w - 1.0,
                false => location.x < screen.loc.x + 1.0,
            };
            touches && !scene.piles.is_empty() && !scene.shown.at_least(1.0)
        });
        let dragging = || self.moved_window().is_some();
        if !at_edge || !(free || dragging()) {
            self.stage.edge = None;
        } else if self.stage.edge.is_none() {
            self.stage.edge = Some(now);
            let timer = Timer::from_duration(DELAY);
            let armed = self.loop_handle.insert_source(timer, move |_, _, state| {
                if state.stage.edge == Some(now) {
                    state.reveal_strip(&display);
                }
                TimeoutAction::Drop
            });
            if let Err(error) = armed {
                tracing::error!(%error, "the strip's timer failed");
            }
        }
    }

    fn reveal_strip(&mut self, display: &Output) {
        self.stage.edge = None;
        if let Some(at) = self.scene_on(display) {
            self.stage.scenes[at].revealed = true;
            self.needs_redraw = true;
        }
    }

    pub fn press_strip(
        &mut self,
        location: Point<f64, Logical>,
        button: Option<MouseButton>,
    ) -> bool {
        let Some((at, index)) = self
            .pile_under(location)
            .filter(|_| !self.expansion.revealed && !self.editing())
        else {
            return false;
        };
        let scene = &self.stage.scenes[at];
        if button != Some(MouseButton::Left) {
            let pile = &scene.piles[index];
            let set = pile.windows.first().map(set_of);
            if let Some(set) = set.filter(|_| button == Some(MouseButton::Right)) {
                let app = pile.apps.first().filter(|_| pile.apps.len() == 1);
                let corner = output_geometry(&scene.display).loc.to_f64();
                let under = (location - corner).to_i32_round();
                self.ask_pile_menu(&scene.display, set, app.map_or("", String::as_str), under);
            }
            return true;
        }
        self.stage.press = Some(Press {
            space: scene.space,
            display: scene.display.clone(),
            key: scene.piles[index].key.clone(),
            from: location,
            at: location,
            moved: false,
            joins: self.seat.get_keyboard().unwrap().modifier_state().shift,
        });
        self.track_strip(location);
        true
    }

    pub fn arrange_pile(&mut self, set: u32, deed: Deed) {
        let mut scenes = self.stage.scenes.iter().enumerate();
        let found = scenes.find_map(|(at, scene)| {
            let leads = |pile: &&Pile| pile.windows.first().is_some_and(|one| set_of(one) == set);
            let pile = scene.piles.iter().find(leads)?;
            Some((at, scene.space, pile.windows.clone(), pile.apps.clone()))
        });
        let Some((at, space, windows, apps)) = found else {
            return;
        };
        match deed {
            Deed::Close => windows.iter().for_each(|window| self.close_window(window)),
            Deed::Hide => apps.iter().for_each(|app| self.hide_app(app)),
            Deed::Join => {
                if let Some(entry) = self.entry_of(space) {
                    self.join_stage(at, entry, &windows);
                    self.go_to_stage(&windows[0], entry);
                }
            }
        }
    }

    pub fn release_strip(&mut self) {
        let Some(press) = &self.stage.press else {
            return;
        };
        let (location, moved, joins) = (press.at, press.moved, press.joins);
        let scene = self.stage.scene(press.space, &press.display);
        let pile = scene.and_then(|at| {
            let scene = &self.stage.scenes[at];
            let index = scene
                .piles
                .iter()
                .position(|pile| press.holds(scene, pile))?;
            Some((at, index))
        });
        let under = self.pile_under(location);
        let dropped = pile.map(|(at, index)| {
            let scene = &self.stage.scenes[at];
            let windows = scene.piles[index].windows.clone();
            (windows, self.entry_of(scene.space), scene.strip)
        });
        if let Some((windows, ..)) = dropped.as_ref().filter(|_| moved) {
            self.release_from_hand(windows);
        }
        self.stage.press = None;
        self.needs_redraw = true;
        if let (Some((at, _)), Some((windows, Some(entry), strip))) = (pile, dropped)
            && let Some(front) = windows.first()
        {
            match moved {
                true if strip.zone().contains(location) || strip.beyond(location) => {}
                true => self.join_stage(at, entry, &windows),
                false if under != pile => {}
                false if joins => self.join_stage(at, entry, &windows),
                false => self.choose(at, entry, set_of(front)),
            }
            if !super::off_stage(front) {
                self.go_to_stage(front, entry);
            }
        }
        self.track_strip(location);
    }

    fn go_to_stage(&mut self, front: &Window, entry: usize) {
        if self.shown(entry) {
            self.focus_window(front, SERIAL_COUNTER.next_serial());
            return;
        }
        self.desktops[entry].raise_element(front, false);
        self.go_to_desktop_on(&self.window_output(front), entry, InputTime::now());
    }

    fn release_from_hand(&mut self, windows: &[Window]) {
        let started = self.start_time.elapsed();
        for window in windows {
            if let Some(from) = self.current_place(window, started) {
                let mut cards = self.stage.cards.iter_mut();
                if let Some(card) = cards.find(|card| card.window == *window) {
                    card.flight = Some(Flight { from, started });
                }
            }
        }
    }

    pub fn over_strip(&self, at: Point<f64, Logical>) -> bool {
        let scene = self
            .output_at(at)
            .and_then(|display| self.scene_on(display));
        scene.is_some_and(|index| {
            let scene = &self.stage.scenes[index];
            let inside = scene.strip.zone().contains(at) || scene.strip.beyond(at);
            inside && scene.shown.at_least(1.0) && !scene.piles.is_empty()
        })
    }

    pub fn drop_in_strip(
        &mut self,
        window: &Window,
        before: Point<i32, Logical>,
        at: Point<f64, Logical>,
    ) -> bool {
        if !self.over_strip(at) || !self.send_to_strip(window) {
            return false;
        }
        if self.output_at(before.to_f64()) == self.output_at(at) {
            self.relocate(window, before);
        }
        true
    }
}
