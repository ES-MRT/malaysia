use std::sync::atomic::Ordering;
use std::time::Duration;

use design::{
    STAGE_CARD, STAGE_CARD_GROWS, STAGE_DAMPING, STAGE_DEPTH, STAGE_FADE_MS, STAGE_OMEGA,
    STAGE_REFRESH_MS,
};
use smithay::backend::renderer::element::Id;
use smithay::backend::renderer::gles::GlesTexture;
use smithay::backend::renderer::utils::CommitCounter;
use smithay::desktop::Space;
use smithay::output::Output;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::utils::{Buffer, IsAlive, Logical, Physical, Point, Rectangle, Size};

use super::icons::MOST_ICONS;
use super::strip::Place;
use super::{Glide, Pile, Scene, Sight, Stage, cast, off_stage, unseen};
use crate::effects::{CardLook, Effects, round_edges};
use crate::spring::{REDUCED_MOTION, rests, spring};
use crate::state::{Element, State};
use crate::windows::closing::snapshot;
use crate::windows::frame::Window;
use crate::windows::sheet::modal_child;
use crate::windows::tiling::requested_frame;
use crate::workspaces::desktops::{dismiss_popups_of, send_changed_state};
use crate::workspaces::expansion::start_from;
use crate::workspaces::full_screen::full_screen_window;

const FADE: Duration = Duration::from_millis(STAGE_FADE_MS);
const SHARPNESS: f64 = 2.0;
const LANDED: f64 = 600.0;

pub(super) struct Waiting {
    pub window: Window,
    space: usize,
    display: Output,
    picture: Option<Picture>,
    pub flight: Option<Flight>,
    to_stage: bool,
    id: Id,
    pub commit: CommitCounter,
    pub stale: bool,
}

struct Picture {
    texture: GlesTexture,
    frame: Rectangle<f64, Buffer>,
}

pub(super) struct Flight {
    pub from: Place,
    pub started: Duration,
}

impl Flight {
    fn left(&self, now: Duration) -> (f64, f64) {
        let seconds = now.saturating_sub(self.started).as_secs_f64();
        spring(STAGE_OMEGA, STAGE_DAMPING, 1.0, 0.0, seconds)
    }

    fn ended(&self, now: Duration) -> bool {
        if REDUCED_MOTION.load(Ordering::Relaxed) {
            return now.saturating_sub(self.started) >= FADE;
        }
        let (left, velocity) = self.left(now);
        rests(STAGE_OMEGA, left, velocity, LANDED)
    }

    fn towards(&self, target: Place, seen: f64, now: Duration) -> (Place, f64) {
        if REDUCED_MOTION.load(Ordering::Relaxed) {
            let elapsed = now.saturating_sub(self.started).as_secs_f64();
            return (target, seen * (elapsed / FADE.as_secs_f64()).min(1.0));
        }
        let travelled = 1.0 - self.left(now).0;
        let place = self.from.towards(target, travelled);
        (place, 1.0 + (seen - 1.0) * travelled.min(1.0))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Layer {
    OverWindows,
    UnderWindows,
}

pub struct Face<'a> {
    pub desktop: &'a Space<Window>,
    pub display: &'a Output,
    pub origin: Point<i32, Logical>,
    pub offset: Point<i32, Physical>,
    pub revealed: f64,
    pub now: Duration,
    pub scale: f64,
}

impl Scene {
    fn rest(&self, pile: &Pile, size: Size<i32, Logical>, depth: usize) -> Place {
        let place = self.strip.place(size, pile.height.value(), depth);
        let mut place = place.grown(pile.swell.value());
        place.centre.x += self.strip.hidden_by(self.shown.value());
        place
    }

    pub(super) fn front_bounds(&self, pile: &Pile) -> Option<Rectangle<f64, Logical>> {
        let front = pile.windows.first()?;
        Some(self.rest(pile, front.geometry().size, 0).bounds())
    }
}

impl Stage {
    fn rest_of(&self, card: &Waiting) -> Option<(Place, f64)> {
        let scene = &self.scenes[self.scene(card.space, &card.display)?];
        let (pile, depth) = scene.piles.iter().find_map(|pile| {
            let depth = pile
                .windows
                .iter()
                .position(|window| *window == card.window)?;
            Some((pile, depth))
        })?;
        let mut place = scene.rest(pile, card.window.geometry().size, depth);
        if let Some(press) = self
            .press
            .as_ref()
            .filter(|press| press.carries(scene, pile))
        {
            place = press.carried(place, &scene.strip);
        }
        let seen = match depth < STAGE_DEPTH {
            true => pile.faded.value(),
            false => 0.0,
        };
        Some((place, seen))
    }

    fn place_of(
        &self,
        card: &Waiting,
        desktop: &Space<Window>,
        now: Duration,
    ) -> Option<(Place, f64)> {
        let (target, seen) = match card.to_stage {
            true => {
                let frame = requested_frame(&card.window)
                    .or_else(|| desktop.element_geometry(&card.window))?;
                (Place::on_stage(frame), 1.0)
            }
            false => self.rest_of(card)?,
        };
        Some(match &card.flight {
            Some(flight) => flight.towards(target, seen, now),
            None => (target, seen),
        })
    }

    fn card(&self, window: &Window) -> Option<&Waiting> {
        self.cards.iter().find(|card| card.window == *window)
    }

    pub(super) fn move_card(&mut self, window: &Window, space: usize, display: &Output) {
        let mut cards = self.cards.iter_mut();
        let Some(card) = cards.find(|card| card.window == *window) else {
            return;
        };
        if card.space != space || card.display != *display {
            card.space = space;
            card.display = display.clone();
            card.stale = true;
            card.flight.take_if(|_| !card.to_stage);
        }
    }

    fn push_card(&self, effects: &Effects, face: &Face, card: &Waiting, frame: &mut Vec<Element>) {
        let Some(picture) = &card.picture else {
            return;
        };
        let Some((mut place, seen)) = self.place_of(card, face.desktop, face.now) else {
            return;
        };
        if seen <= 0.0 {
            return;
        }
        if !card.to_stage
            && let Some(at) = self.scene(card.space, &card.display)
        {
            place.centre.x += self.scenes[at].strip.hidden_by(1.0 - face.revealed);
        }
        let centre = (place.centre - face.origin.to_f64()).to_physical(face.scale);
        frame.push(effects.card(CardLook {
            id: card.id.clone(),
            commit: card.commit,
            texture: picture.texture.clone(),
            frame: picture.frame,
            centre: centre + face.offset.to_f64(),
            size: place.size.to_physical(face.scale),
            turn: place.turn,
            radius: place.radius * face.scale,
            waiting: place.waiting,
            opacity: seen as f32,
            scale: face.scale,
        }));
    }

    pub fn push(&self, effects: &Effects, face: &Face, layer: Layer, frame: &mut Vec<Element>) {
        let here = |card: &&Waiting| {
            card.space == face.desktop.id()
                && card.display == *face.display
                && card.flight.is_some()
                && card.to_stage == (layer == Layer::OverWindows)
        };
        let here_behind = |scene: &&Scene| {
            scene.sight == Sight::Behind
                && scene.display == *face.display
                && full_screen_window(face.desktop).is_some()
        };
        let scene = self.scene(face.desktop.id(), face.display);
        let scene = scene.map(|at| &self.scenes[at]);
        let scene = scene.or_else(|| self.scenes.iter().find(here_behind));
        let flying = |pile: &&Pile| {
            let front = pile.windows.first().and_then(|front| self.card(front));
            front.is_some_and(|card| card.flight.is_some())
        };
        if self.cards.iter().any(|card| here(&card)) {
            if let Some(scene) = scene.filter(|_| layer == Layer::UnderWindows) {
                for pile in scene.piles.iter().filter(flying) {
                    self.push_icons(face, scene, pile, frame);
                }
            }
            let windows = face.desktop.elements().rev();
            for card in windows.filter_map(|window| self.card(window)).filter(here) {
                self.push_card(effects, face, card, frame);
            }
        }
        let Some(scene) = scene.filter(|_| layer == Layer::OverWindows) else {
            return;
        };
        let carried = |pile: &&Pile| {
            let press = self.press.as_ref();
            press.is_some_and(|press| press.carries(scene, pile))
        };
        let first = scene.piles.iter().filter(carried);
        for pile in first.chain(scene.piles.iter().filter(|pile| !carried(pile))) {
            if !flying(&pile) {
                self.push_icons(face, scene, pile, frame);
            }
            for window in pile.windows.iter().take(STAGE_DEPTH) {
                if let Some(card) = self.card(window).filter(|card| card.flight.is_none()) {
                    self.push_card(effects, face, card, frame);
                }
            }
        }
    }

    fn push_icons(&self, face: &Face, scene: &Scene, pile: &Pile, frame: &mut Vec<Element>) {
        let front = pile.windows.first().and_then(|front| self.card(front));
        let Some((place, seen)) =
            front.and_then(|card| self.place_of(card, face.desktop, face.now))
        else {
            return;
        };
        let opacity = (seen * place.waiting) as f32;
        let resting = scene.strip.hidden_by(1.0 - face.revealed);
        for (index, app) in pile.apps.iter().take(MOST_ICONS).enumerate() {
            let mut area = scene.strip.icon(place.bounds(), index);
            area.loc.x += resting;
            area.loc -= face.origin.to_f64();
            let at = area.loc.to_physical(face.scale) + face.offset.to_f64();
            frame.extend(self.icons.element(app, at, area.size, opacity));
        }
    }
}

impl Glide {
    pub(super) fn at_least(&self, value: f64) -> bool {
        self.target >= value
    }
}

impl State {
    pub(super) fn current_place(&self, window: &Window, now: Duration) -> Option<Place> {
        let card = self.stage.card(window)?;
        let desktop = &self.desktops[self.entry_of(card.space)?];
        let (place, _) = self.stage.place_of(card, desktop, now)?;
        Some(place)
    }

    fn photograph(&mut self, window: &Window, entry: usize) -> Option<Picture> {
        let desktop = &self.desktops[entry];
        let geometry = desktop.element_geometry(window)?;
        let mut windows = vec![(window.clone(), geometry)];
        let mut parent = window.clone();
        while let Some(sheet) = modal_child(desktop, &parent) {
            if let Some(geometry) = desktop.element_geometry(&sheet) {
                windows.insert(0, (sheet.clone(), geometry));
            }
            parent = sheet;
        }
        let scale = self
            .window_output(window)
            .current_scale()
            .fractional_scale();
        let (texture, area, _) = self.picture(&windows, false, false, scale)?;
        let drawn: Rectangle<i32, Physical> = round_edges(area.to_f64().to_physical(scale));
        let frame = geometry.to_f64().to_physical(scale);
        let loc = frame.loc - drawn.loc.to_f64();
        Some(Picture {
            texture,
            frame: Rectangle::new((loc.x, loc.y).into(), (frame.size.w, frame.size.h).into()),
        })
    }

    fn shrunk(&mut self, picture: Picture, scale: f64) -> Picture {
        let full = picture.frame.size;
        let fit = (STAGE_CARD[0] / full.w).min(STAGE_CARD[1] / full.h);
        let factor = fit * scale * STAGE_CARD_GROWS * SHARPNESS;
        if factor >= 1.0 {
            return picture;
        }
        let size = Size::from((
            (full.w * factor).round().max(1.0) as i32,
            (full.h * factor).round().max(1.0) as i32,
        ));
        let (renderer, effects) = self.backend.renderer_and_effects();
        let flat = effects.flat_card(picture.texture.clone(), picture.frame, size);
        match snapshot(renderer, &[flat], size, 1.0) {
            Ok(texture) => Picture {
                texture,
                frame: Rectangle::from_size((size.w, size.h).into()).to_f64(),
            },
            Err(error) => {
                tracing::warn!(%error, "the thumbnail was not made");
                picture
            }
        }
    }

    pub(super) fn send_off(&mut self, window: &Window, entry: usize, flies: bool) {
        let now = self.start_time.elapsed();
        let from = self.current_place(window, now).or_else(|| {
            let frame = self.desktops[entry].element_geometry(window)?;
            Some(Place::on_stage(frame))
        });
        let display = self.window_output(window);
        let picture = self.photograph(window, entry);
        let scale = display.current_scale().fractional_scale();
        let picture = match flies {
            true => picture,
            false => picture.map(|picture| self.shrunk(picture, scale)),
        };
        cast(window).off_stage.set(true);
        cast(window).flying.set(false);
        dismiss_popups_of(window.toplevel().unwrap().wl_surface());
        if window.set_activated(false) {
            send_changed_state(window);
        }
        let space = self.desktops[entry].id();
        let former = self.stage.cards.iter();
        let former = former.clone().position(|card| card.window == *window);
        let former = former.map(|at| self.stage.cards.swap_remove(at));
        let (id, mut commit) = former.map_or_else(
            || (Id::new(), CommitCounter::default()),
            |card| (card.id, card.commit),
        );
        commit.increment();
        self.stage.cards.push(Waiting {
            window: window.clone(),
            space,
            display,
            picture,
            flight: from
                .filter(|_| flies)
                .map(|from| Flight { from, started: now }),
            to_stage: false,
            id,
            commit,
            stale: false,
        });
    }

    pub fn bring_on(&mut self, window: &Window, flies: bool) {
        let now = self.start_time.elapsed();
        let from = self.current_place(window, now).filter(|_| flies);
        let picture = from
            .and(self.entry_holding(window))
            .and_then(|entry| self.photograph(window, entry));
        cast(window).off_stage.set(false);
        let mut cards = self.stage.cards.iter();
        let Some(at) = cards.position(|card| card.window == *window) else {
            return;
        };
        let Some((from, picture)) = from.zip(picture) else {
            self.stage.cards.swap_remove(at);
            return;
        };
        cast(window).flying.set(true);
        let card = &mut self.stage.cards[at];
        card.picture = Some(picture);
        card.to_stage = true;
        card.stale = false;
        card.flight = Some(Flight { from, started: now });
        card.commit.increment();
    }

    pub(super) fn redraw_flying(&mut self) {
        for at in 0..self.stage.cards.len() {
            let card = &mut self.stage.cards[at];
            if !card.to_stage || !std::mem::take(&mut card.stale) {
                continue;
            }
            let window = card.window.clone();
            let entry = self.entry_holding(&window);
            if let Some(picture) = entry.and_then(|entry| self.photograph(&window, entry)) {
                self.stage.cards[at].picture = Some(picture);
            }
        }
    }

    pub(super) fn send_homes(&self) {
        for window in self.desktops.iter().flat_map(Space::elements) {
            let card = self.stage.card(window).filter(|_| off_stage(window));
            let home = card
                .and_then(|card| self.stage.rest_of(card))
                .map(|(place, _)| {
                    let size = window.geometry().size.to_f64();
                    let scale = place.size.w / size.w.max(1.0);
                    let half = size.upscale(scale / 2.0).to_point();
                    (place.centre - half, scale)
                });
            start_from(window, home);
        }
    }

    pub(super) fn land_cards(&mut self, now: Duration) -> bool {
        let mut moving = false;
        let mut at = 0;
        while at < self.stage.cards.len() {
            let card = &mut self.stage.cards[at];
            at += 1;
            let Some(flight) = &card.flight else {
                continue;
            };
            moving = true;
            if !flight.ended(now) {
                continue;
            }
            card.flight = None;
            if !card.to_stage {
                let scale = card.display.current_scale().fractional_scale();
                if let Some(picture) = card.picture.take() {
                    let small = self.shrunk(picture, scale);
                    self.stage.cards[at - 1].picture = Some(small);
                }
                continue;
            }
            at -= 1;
            let landed = self.stage.cards.swap_remove(at);
            cast(&landed.window).flying.set(false);
            if let Some(entry) = self.entry_holding(&landed.window) {
                self.follow_mains(entry);
            }
        }
        moving
    }

    pub fn redraw_card(&mut self, window: &Window) {
        if !unseen(window) {
            return;
        }
        let mut cards = self.stage.cards.iter_mut();
        let Some(card) = cards.find(|card| card.window == *window) else {
            return;
        };
        card.stale = true;
        if card.to_stage {
            return;
        }
        let (space, display) = (card.space, card.display.clone());
        let scene = self.stage.scene(space, &display);
        if scene.is_some_and(|at| self.stage.scenes[at].shown.at_least(1.0)) {
            self.refresh_cards_soon();
        }
    }

    pub(super) fn refresh_cards_soon(&mut self) {
        if std::mem::replace(&mut self.stage.refreshing, true) {
            return;
        }
        let timer = Timer::from_duration(Duration::from_millis(STAGE_REFRESH_MS));
        let armed = self.loop_handle.insert_source(timer, |_, _, state| {
            state.stage.refreshing = false;
            state.refresh_cards();
            TimeoutAction::Drop
        });
        if let Err(error) = armed {
            tracing::error!(%error, "the thumbnails timer failed");
        }
    }

    fn refresh_cards(&mut self) {
        for at in 0..self.stage.cards.len() {
            let card = &mut self.stage.cards[at];
            if !card.stale || card.flight.is_some() || !card.window.alive() {
                continue;
            }
            card.stale = false;
            let (window, space) = (card.window.clone(), card.space);
            let scale = card.display.current_scale().fractional_scale();
            let Some(entry) = self.entry_of(space) else {
                continue;
            };
            if let Some(picture) = self.photograph(&window, entry) {
                let small = self.shrunk(picture, scale);
                let card = &mut self.stage.cards[at];
                card.picture = Some(small);
                card.commit.increment();
                self.needs_redraw = true;
            }
        }
    }
}
