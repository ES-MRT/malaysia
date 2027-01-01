mod cards;
mod icons;
mod pointer;
mod strip;

use std::cell::Cell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use config::{AppWindows, Orientation, SpaceLayout, StageManager, WallpaperClick};
use design::{STAGE_COVERED, STAGE_STRIP_DAMPING, STAGE_STRIP_OMEGA};
use smithay::desktop::Space;
use smithay::output::Output;
use smithay::utils::{IsAlive, Logical, Rectangle, SERIAL_COUNTER, Size};

use crate::displays::output_geometry;
use crate::spring::Spring;
use crate::state::State;
use crate::windows::frame::Window;
use crate::windows::hide::app_id_of;
use crate::windows::mosaic::stands_alone;
use crate::windows::tile_drag::FREE;
use crate::windows::tiling::requested_frame;
use crate::workspaces::full_screen::{full_screen_window, is_full_screen, waiting};
use cards::Waiting;
pub use cards::{Face, Layer};
use icons::Icons;
pub use pointer::Deed;
use pointer::Press;
use strip::Strip;

#[derive(Default)]
struct Cast {
    set: Cell<u32>,
    off_stage: Cell<bool>,
    flying: Cell<bool>,
}

fn cast(window: &Window) -> &Cast {
    window.user_data().get_or_insert(Cast::default)
}

fn set_of(window: &Window) -> u32 {
    cast(window).set.get()
}

pub fn off_stage(window: &Window) -> bool {
    cast(window).off_stage.get()
}

pub fn unseen(window: &Window) -> bool {
    off_stage(window) || cast(window).flying.get()
}

pub struct Stage {
    settings: StageManager,
    scenes: Vec<Scene>,
    cards: Vec<Waiting>,
    icons: Icons,
    sets: u32,
    stale: bool,
    seen: u64,
    press: Option<Press>,
    edge: Option<Duration>,
    refreshing: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Sight {
    Own,
    Leaving,
    Behind,
}

struct Scene {
    space: usize,
    display: Output,
    sight: Sight,
    active: Option<u32>,
    recent: Vec<u32>,
    strip: Strip,
    piles: Vec<Pile>,
    shown: Glide,
    items: Glide,
    widgets: Glide,
    revealed: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Key {
    App(String),
    Set(u32),
}

struct Pile {
    key: Key,
    windows: Vec<Window>,
    apps: Vec<String>,
    height: Glide,
    faded: Glide,
    swell: Glide,
}

struct Glide {
    spring: Spring,
    target: f64,
}

impl Glide {
    fn resting(value: f64) -> Glide {
        Glide {
            spring: Spring::resting(value),
            target: value,
        }
    }

    fn value(&self) -> f64 {
        self.spring.value
    }

    fn aim(&mut self, target: f64, now: Duration) -> bool {
        if self.target == target {
            return false;
        }
        let before = std::mem::replace(&mut self.target, target);
        self.spring
            .retarget(STAGE_STRIP_OMEGA, STAGE_STRIP_DAMPING, before, now);
        true
    }

    fn advance(&mut self, now: Duration, stride: f64) -> bool {
        self.spring
            .advance(
                STAGE_STRIP_OMEGA,
                STAGE_STRIP_DAMPING,
                self.target,
                now,
                stride,
            )
            .is_some()
    }
}

impl Scene {
    fn new(space: usize, display: &Output, strip: Strip) -> Scene {
        Scene {
            space,
            display: display.clone(),
            sight: Sight::Own,
            active: None,
            recent: Vec::new(),
            strip,
            piles: Vec::new(),
            shown: Glide::resting(0.0),
            items: Glide::resting(1.0),
            widgets: Glide::resting(1.0),
            revealed: false,
        }
    }

    fn use_set(&mut self, set: u32) {
        self.recent.retain(|other| *other != set);
        self.recent.insert(0, set);
    }
}

impl Stage {
    pub fn load() -> Stage {
        Stage {
            settings: StageManager::load(),
            scenes: Vec::new(),
            cards: Vec::new(),
            icons: Icons::default(),
            sets: 0,
            stale: true,
            seen: 0,
            press: None,
            edge: None,
            refreshing: false,
        }
    }

    pub fn toggled(&self) -> Option<bool> {
        (!self.settings.asks_first()).then_some(!self.settings.enabled)
    }

    pub fn enabled(&self) -> bool {
        self.settings.enabled
    }

    fn in_use(&self) -> bool {
        self.settings.enabled || !self.scenes.is_empty() || !self.cards.is_empty()
    }

    fn scene(&self, space: usize, display: &Output) -> Option<usize> {
        let here = |scene: &Scene| scene.space == space && scene.display == *display;
        self.scenes.iter().position(here)
    }

    fn new_set(&mut self) -> u32 {
        self.sets += 1;
        self.sets
    }

    pub fn desktop_shown(&self, space: usize, display: &Output) -> [f32; 2] {
        self.scene(space, display).map_or([1.0; 2], |at| {
            let scene = &self.scenes[at];
            [scene.items.value() as f32, scene.widgets.value() as f32]
        })
    }
}

fn rearranged<K: Clone + PartialEq>(before: &[K], recent: &[K], rows: usize) -> Vec<K> {
    let mut free = before.iter().position(|key| !recent.contains(key));
    let mut order = before.to_vec();
    order.retain(|key| recent.contains(key));
    for key in recent.iter().rev().filter(|key| !before.contains(key)) {
        let at = free.take().unwrap_or(0).min(order.len());
        order.insert(at, key.clone());
    }
    let seen = &recent[..recent.len().min(rows)];
    order.sort_by_key(|key| !seen.contains(key));
    order
}

fn main_of<'a>(desktop: &'a Space<Window>, window: &'a Window) -> &'a Window {
    let mut main = window;
    let parent_of = |window: &Window| {
        let parent = window.toplevel().unwrap().parent()?;
        desktop
            .elements()
            .find(|other| *other.toplevel().unwrap().wl_surface() == parent)
    };
    while let Some(parent) = parent_of(main) {
        main = parent;
    }
    main
}

impl State {
    pub fn reload_stage(&mut self) {
        let before = std::mem::replace(&mut self.stage.settings, StageManager::load());
        if before.app_windows != self.stage.settings.app_windows {
            for scene in &mut self.stage.scenes {
                scene.recent.clear();
            }
        }
        self.stage.stale = true;
        self.needs_redraw = true;
    }

    pub fn settle_stage(&mut self) {
        if !self.stage.in_use() {
            return;
        }
        let seen = self.stage_seen();
        let changed = self.stage.stale || seen != self.stage.seen;
        if changed && self.moved_window().is_none() {
            self.stage.stale = false;
            self.stage.seen = seen;
            match self.stage.settings.enabled {
                true => self.cast_windows(),
                false => self.clear_stage(),
            }
        }
        self.cover_strips();
    }

    fn stage_seen(&self) -> u64 {
        let mut seen = DefaultHasher::new();
        (self.dock.separate_spaces, self.mirrors.len()).hash(&mut seen);
        for output in self.outputs() {
            let work = self.work_area_of(output).unwrap_or_default();
            (work.loc.x, work.loc.y, work.size.w, work.size.h).hash(&mut seen);
            (self.dock.orientation == Orientation::Left).hash(&mut seen);
            let view = self.view(output);
            (view.current, view.slide.is_some()).hash(&mut seen);
        }
        for desktop in &self.desktops {
            (desktop.id(), desktop.elements().len()).hash(&mut seen);
            for window in desktop.elements() {
                let display = self.window_output(window);
                let at = self.frames.iter().position(|one| one.output == display);
                (window.id(), stands_alone(window), at).hash(&mut seen);
            }
        }
        seen.finish()
    }

    fn sight_of(&self, entry: usize, display: &Output) -> Sight {
        let view = self.view(display);
        match view.current != entry && self.origin_of(view.current) == entry {
            false => Sight::Own,
            true if view.slide.is_some() => Sight::Leaving,
            true => Sight::Behind,
        }
    }

    fn players(&self, entry: usize, display: &Output) -> Vec<Window> {
        let plays = |window: &&Window| {
            let leaving = is_full_screen(window) || waiting(window);
            self.window_output(window) == *display
                && (stands_alone(window) || leaving && set_of(window) != 0)
        };
        let windows = self.desktops[entry].elements();
        windows.filter(plays).cloned().collect()
    }

    fn cast_windows(&mut self) {
        let outputs = self.outputs();
        let displays: Vec<Output> = outputs
            .filter(|output| self.mirror_source(output).is_none())
            .cloned()
            .collect();
        let scenes = self.stage.scenes.iter();
        let before: Vec<(u32, bool)> = scenes
            .flat_map(|scene| {
                let plugged = displays.contains(&scene.display);
                scene.recent.iter().map(move |set| (*set, plugged))
            })
            .collect();
        let mut kept = Vec::new();
        for entry in 0..self.desktops.len() {
            if full_screen_window(&self.desktops[entry]).is_some() {
                continue;
            }
            let space = self.desktops[entry].id();
            for display in &displays {
                let windows = self.players(entry, display);
                kept.push((space, display.clone()));
                let Some(strip) = self.strip_on(display) else {
                    continue;
                };
                let at = match self.stage.scene(space, display) {
                    Some(at) => at,
                    None if windows.is_empty() => continue,
                    None => {
                        self.stage.scenes.push(Scene::new(space, display, strip));
                        self.stage.scenes.len() - 1
                    }
                };
                self.stage.scenes[at].strip = strip;
                let sight = self.sight_of(entry, display);
                let active = self.cast_scene(at, &windows, &before, sight);
                let scene = &mut self.stage.scenes[at];
                if sight == Sight::Behind && scene.sight != sight {
                    scene.shown = Glide::resting(0.0);
                    scene.revealed = false;
                }
                scene.sight = sight;
                let left = scene.active.is_none_or(|set| !scene.recent.contains(&set));
                self.enter(at, entry, active);
                let keyboard = self.seat.get_keyboard().unwrap();
                if left && active.is_some() && keyboard.current_focus().is_none() {
                    self.focus_top_window_on(display, SERIAL_COUNTER.next_serial());
                }
            }
        }
        self.stage
            .scenes
            .retain(|scene| kept.contains(&(scene.space, scene.display.clone())));
    }

    fn cast_scene(
        &mut self,
        at: usize,
        windows: &[Window],
        before: &[(u32, bool)],
        sight: Sight,
    ) -> Option<u32> {
        let fresh = self.stage.scenes[at].recent.is_empty();
        let together = self.stage.settings.app_windows == AppWindows::AllAtOnce;
        let mut entered = None;
        let mut moved: Vec<(u32, u32)> = Vec::new();
        for window in windows {
            let set = set_of(window);
            let scene = &self.stage.scenes[at];
            if scene.recent.contains(&set) {
                if scene.active != Some(set) && !off_stage(window) && stands_alone(window) {
                    entered = Some(set);
                }
                continue;
            }
            let came = before.iter().find(|(known, _)| *known == set);
            if came.is_some_and(|(_, plugged)| fresh || off_stage(window) || !plugged) {
                let known = moved.iter().find(|(former, _)| *former == set);
                let own = known.map(|(_, own)| *own).unwrap_or_else(|| {
                    let own = self.stage.new_set();
                    self.stage.scenes[at].recent.push(own);
                    moved.push((set, own));
                    own
                });
                cast(window).set.set(own);
                continue;
            }
            let recent = &self.stage.scenes[at].recent;
            let cast_here = |other: &&Window| *other != window && recent.contains(&set_of(other));
            let active = self.stage.scenes[at].active;
            let app = app_id_of(window);
            let of_app = || {
                let same = |other: &&Window| cast_here(other) && app_id_of(other) == app;
                let mut same: Vec<u32> = windows.iter().filter(same).map(set_of).collect();
                same.sort_by_key(|set| Some(*set) != active);
                same.first().copied()
            };
            let tied = self.tied_to(window);
            let tied = tied.iter().find(cast_here).map(set_of);
            let joined = match came {
                Some(_) => active,
                None => tied.or_else(|| of_app().filter(|_| together)),
            };
            let set = joined.unwrap_or_else(|| self.stage.new_set());
            cast(window).set.set(set);
            self.stage.scenes[at].use_set(set);
            entered = Some(set);
        }
        let scene = &mut self.stage.scenes[at];
        let present = |set: &u32| windows.iter().any(|window| set_of(window) == *set);
        scene.recent.retain(present);
        if sight == Sight::Behind {
            return None;
        }
        if fresh {
            let mut fronted = windows.iter().rev();
            let on_stage = fronted.find(|window| !off_stage(window));
            return on_stage.map(set_of);
        }
        match scene.active {
            _ if entered.is_some() => entered,
            Some(set) if !present(&set) => {
                let next = scene.recent.first().copied();
                next.filter(|_| sight == Sight::Own)
            }
            None if sight == Sight::Own && scene.sight != sight => scene.recent.first().copied(),
            active => active,
        }
    }

    fn enter(&mut self, at: usize, entry: usize, active: Option<u32>) {
        let scene = &mut self.stage.scenes[at];
        scene.active = active;
        if let Some(set) = active {
            scene.use_set(set);
        }
        let (space, display) = (scene.space, scene.display.clone());
        let flies =
            self.at_rest(entry) && !self.expansion.open && self.expansion.progress.value <= 0.0;
        for window in self.players(entry, &display) {
            self.stage.move_card(&window, space, &display);
            match (active == Some(set_of(&window)), off_stage(&window)) {
                (false, false) if stands_alone(&window) => self.send_off(&window, entry, flies),
                (true, true) => self.bring_on(&window, flies),
                _ => {}
            }
        }
        self.follow_mains(entry);
        self.pile_up(at, entry);
        self.mosaic.rearrange();
        self.needs_redraw = true;
    }

    fn at_rest(&self, entry: usize) -> bool {
        let mut views = self.views();
        views.any(|view| view.current == entry && view.slide.is_none())
    }

    fn follow_mains(&self, entry: usize) {
        let desktop = &self.desktops[entry];
        for window in desktop.elements().filter(|window| !stands_alone(window)) {
            let main = main_of(desktop, window);
            if main != window {
                let (own, main) = (cast(window), cast(main));
                own.off_stage.set(main.off_stage.get());
                own.flying.set(main.flying.get());
            }
        }
    }

    fn clear_stage(&mut self) {
        for entry in 0..self.desktops.len() {
            let waiting: Vec<Window> = self.desktops[entry]
                .elements()
                .filter(|window| off_stage(window))
                .cloned()
                .collect();
            let flies = self.shown(entry) && !self.expansion.open;
            for window in waiting {
                self.bring_on(&window, flies);
            }
            for window in self.desktops[entry].elements() {
                cast(window).set.set(0);
            }
            self.follow_mains(entry);
        }
        self.stage.scenes.clear();
        self.stage.press = None;
        self.mosaic.rearrange();
        self.needs_redraw = true;
    }

    fn only_app(&self, windows: &[Window], set: u32) -> Option<String> {
        let mut apps = windows
            .iter()
            .filter(|window| set_of(window) == set)
            .map(app_id_of);
        let first = apps.next()??;
        apps.all(|app| app.as_ref() == Some(&first))
            .then_some(first)
    }

    fn pile_up(&mut self, at: usize, entry: usize) {
        let scene = &self.stage.scenes[at];
        let strip = scene.strip;
        let windows = self.players(entry, &scene.display);
        let mut recent: Vec<(Key, Vec<Window>)> = Vec::new();
        for set in scene
            .recent
            .iter()
            .filter(|set| Some(**set) != scene.active)
        {
            let key = self
                .only_app(&windows, *set)
                .map_or(Key::Set(*set), Key::App);
            let members = windows
                .iter()
                .rev()
                .filter(|window| set_of(window) == *set)
                .cloned();
            match recent.iter_mut().find(|(known, _)| *known == key) {
                Some((_, held)) => held.extend(members),
                None => recent.push((key, members.collect())),
            }
        }
        let now = self.start_time.elapsed();
        let keys: Vec<Key> = recent.iter().map(|(key, _)| key.clone()).collect();
        let scene = &mut self.stage.scenes[at];
        let before: Vec<Key> = scene.piles.iter().map(|pile| pile.key.clone()).collect();
        let order = rearranged(&before, &keys, strip.rows());
        let shown = order.len().min(strip.rows());
        let mut former = std::mem::take(&mut scene.piles);
        for (slot, key) in order.into_iter().enumerate() {
            let height = strip.height_of(slot, shown);
            let seen = f64::from(u8::from(slot < shown));
            let mut pile = match former.iter().position(|pile| pile.key == key) {
                Some(at) => former.swap_remove(at),
                None => Pile {
                    key: key.clone(),
                    windows: Vec::new(),
                    apps: Vec::new(),
                    height: Glide::resting(height),
                    faded: Glide::resting(seen),
                    swell: Glide::resting(1.0),
                },
            };
            pile.height.aim(height, now);
            pile.faded.aim(seen, now);
            if let Some(held) = recent.iter().position(|(known, _)| *known == key) {
                pile.windows = recent.swap_remove(held).1;
            }
            pile.apps.clear();
            for app in pile.windows.iter().filter_map(app_id_of) {
                if !pile.apps.contains(&app) {
                    pile.apps.push(app);
                }
            }
            scene.piles.push(pile);
        }
        self.ask_icons(at);
    }

    fn strip_on(&self, display: &Output) -> Option<Strip> {
        Some(Strip {
            work: self.work_area_of(display)?.to_f64(),
            at_right: self.dock.orientation == Orientation::Left,
        })
    }

    fn entry_of(&self, space: usize) -> Option<usize> {
        self.desktops.iter().position(|entry| entry.id() == space)
    }

    fn scene_on(&self, display: &Output) -> Option<usize> {
        let entry = self.origin_of(self.current_on(display));
        self.stage.scene(self.desktops[entry].id(), display)
    }

    fn cover_strips(&mut self) {
        let now = self.start_time.elapsed();
        for at in 0..self.stage.scenes.len() {
            let wanted = self.strip_wanted(at);
            let settings = self.stage.settings;
            let scene = &mut self.stage.scenes[at];
            let empty = scene.active.is_none() || self.expansion.revealed;
            let as_wanted = |shown: bool| f64::from(u8::from(shown));
            let moved = scene.shown.aim(as_wanted(wanted), now)
                | scene
                    .items
                    .aim(as_wanted(empty || settings.desktop_items), now)
                | scene.widgets.aim(as_wanted(empty || settings.widgets), now);
            self.needs_redraw |= moved;
            if wanted && self.stage.cards.iter().any(|card| card.stale) {
                self.refresh_cards_soon();
            }
        }
    }

    fn strip_wanted(&self, at: usize) -> bool {
        let scene = &self.stage.scenes[at];
        if scene.piles.is_empty() {
            return false;
        }
        let dragging = self.stage.press.as_ref().is_some_and(|press| press.moved);
        scene.revealed
            || dragging
            || self.stage.settings.recent_apps
                && scene.sight != Sight::Behind
                && !self.strip_covered(scene, self.moved_window())
    }

    fn strip_covered(&self, scene: &Scene, except: Option<Window>) -> bool {
        let strip = scene.strip;
        let Some(entry) = self.entry_of(scene.space) else {
            return false;
        };
        let desktop = &self.desktops[entry];
        let zone = scene
            .piles
            .iter()
            .filter(|pile| pile.faded.target > 0.0)
            .filter_map(|pile| {
                let front = pile.windows.first()?;
                let place = strip.place(front.geometry().size, pile.height.target, 0);
                Some(place.bounds())
            })
            .reduce(Rectangle::merge);
        let Some(zone) = zone.map(|zone| zone.to_i32_round::<i32>()) else {
            return false;
        };
        let covers = |frame: Rectangle<i32, Logical>| {
            frame.intersection(zone).is_some_and(|shared| {
                shared.size.w > STAGE_COVERED && shared.size.h > STAGE_COVERED
            })
        };
        desktop
            .elements()
            .filter(|window| !off_stage(window) && Some(*window) != except.as_ref())
            .filter(|window| self.window_output(window) == scene.display)
            .any(|window| {
                let frame = requested_frame(window).or_else(|| desktop.element_geometry(window));
                frame.is_some_and(covers)
            })
    }

    pub fn tiled_area_of(&self, entry: usize, display: &Output) -> Option<Rectangle<i32, Logical>> {
        let space = self.desktops[entry].id();
        let scene = self.stage.scene(space, display);
        let held = scene.is_some_and(|at| !self.stage.scenes[at].piles.is_empty());
        let fills = self.mosaic.layout_in(space, display) == SpaceLayout::OneAtATime;
        match held && self.stage.settings.recent_apps && !fills {
            true => self.strip_on(display).map(|strip| strip.beside()),
            false => self.work_area_of(display),
        }
    }

    pub fn area_for_new(
        &self,
        entry: usize,
        display: &Output,
        window: &Window,
        size: Size<i32, Logical>,
    ) -> Option<Rectangle<i32, Logical>> {
        let settings = &self.stage.settings;
        let others = || {
            let mut windows = self.desktops[entry].elements();
            windows.any(|other| other != window && stands_alone(other))
        };
        let beside = self.strip_on(display).map(|strip| strip.beside());
        beside
            .filter(|free| settings.enabled && settings.recent_apps && size.w <= free.size.w)
            .filter(|_| FREE.contains(&self.layout_on(display)) && others())
            .or_else(|| self.work_area_of(display))
    }

    fn scene_of(&self, window: &Window) -> Option<(usize, usize, Window)> {
        if !self.stage.settings.enabled {
            return None;
        }
        let entry = self.entry_holding(window)?;
        let main = main_of(&self.desktops[entry], window);
        let set = set_of(main);
        let mut scenes = self.stage.scenes.iter();
        let at = scenes.position(|scene| scene.recent.contains(&set))?;
        Some((at, entry, main.clone()))
    }

    pub fn bring_to_stage(&mut self, window: &Window) {
        if let Some((at, entry, main)) = self.scene_of(window)
            && off_stage(&main)
        {
            self.choose(at, entry, set_of(&main));
        }
    }

    fn choose(&mut self, at: usize, entry: usize, set: u32) {
        let scene = &self.stage.scenes[at];
        let windows = self.players(entry, &scene.display);
        let before = scene.active;
        let app = self.only_app(&windows, set);
        let same_app = |other: &u32| app.is_some() && self.only_app(&windows, *other) == app;
        let kin: Vec<u32> = scene
            .recent
            .iter()
            .copied()
            .filter(|other| *other != set && same_app(other))
            .collect();
        let from_kin = before.filter(|before| kin.contains(before));
        if self.stage.settings.app_windows == AppWindows::AllAtOnce {
            let joined = from_kin.unwrap_or(set);
            for window in &windows {
                if set_of(window) == set || kin.contains(&set_of(window)) {
                    cast(window).set.set(joined);
                }
            }
            let scene = &mut self.stage.scenes[at];
            scene
                .recent
                .retain(|other| *other == joined || *other != set && !kin.contains(other));
            return self.enter(at, entry, Some(joined));
        }
        if let Some(left) = from_kin {
            let recent = &mut self.stage.scenes[at].recent;
            recent.retain(|other| *other != left);
            let last = recent.iter().rposition(|other| kin.contains(other));
            recent.insert(last.map_or(recent.len(), |last| last + 1), left);
        }
        self.enter(at, entry, Some(set));
    }

    fn join_stage(&mut self, at: usize, entry: usize, windows: &[Window]) {
        let scene = &self.stage.scenes[at];
        let Some(active) = scene.active else {
            if let Some(window) = windows.first() {
                self.choose(at, entry, set_of(window));
            }
            return;
        };
        for window in windows {
            cast(window).set.set(active);
        }
        let held = self.players(entry, &self.stage.scenes[at].display);
        self.stage.scenes[at]
            .recent
            .retain(|set| held.iter().any(|window| set_of(window) == *set));
        self.enter(at, entry, Some(active));
    }

    pub fn send_to_strip(&mut self, window: &Window) -> bool {
        let Some((at, entry, main)) = self.scene_of(window) else {
            return false;
        };
        if off_stage(&main) {
            return true;
        }
        let set = set_of(&main);
        let gone = self.tied_to(&main);
        let held = self.players(entry, &self.stage.scenes[at].display);
        let stays = held
            .iter()
            .any(|other| set_of(other) == set && !gone.contains(other));
        if stays {
            let apart = self.stage.new_set();
            for window in &gone {
                cast(window).set.set(apart);
            }
            self.stage.scenes[at].use_set(apart);
        }
        self.enter(at, entry, stays.then_some(set));
        self.focus_top_window(SERIAL_COUNTER.next_serial());
        true
    }

    pub fn click_wallpaper(&mut self) {
        let display = self.pointed_output().clone();
        if !self.stage.settings.enabled {
            if self.stage.settings.wallpaper_click == WallpaperClick::Always {
                self.toggle_reveal();
            }
            return;
        }
        let Some(at) = self.scene_on(&display) else {
            return;
        };
        let entry = self.current_on(&display);
        let scene = &self.stage.scenes[at];
        match scene.active {
            Some(_) => self.enter(at, entry, None),
            None => match scene.recent.first() {
                Some(set) => self.choose(at, entry, *set),
                None => return,
            },
        }
        self.focus_top_window_on(&display, SERIAL_COUNTER.next_serial());
    }

    pub fn advance_stage(&mut self, now: Duration) {
        if !self.stage.in_use() {
            return;
        }
        let pixels = f64::from(output_geometry(&self.output).size.w);
        let mut moving = false;
        for scene in &mut self.stage.scenes {
            moving |= scene.shown.advance(now, pixels);
            for shade in [&mut scene.items, &mut scene.widgets] {
                moving |= shade.advance(now, f64::from(u8::MAX));
            }
            for pile in &mut scene.piles {
                moving |= pile.height.advance(now, 1.0);
                moving |= pile.faded.advance(now, f64::from(u8::MAX));
                moving |= pile.swell.advance(now, pixels);
            }
        }
        moving |= self.stage.press.as_ref().is_some_and(|press| press.moved);
        self.stage.cards.retain(|card| card.window.alive());
        if self.expansion.open || self.expansion.progress.value > 0.0 {
            self.send_homes();
        }
        moving |= self.land_cards(now);
        self.redraw_flying();
        if moving {
            for card in &mut self.stage.cards {
                card.commit.increment();
            }
            self.needs_redraw = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_leaves_the_stage_takes_the_row_of_what_comes_to_it() {
        assert_eq!(
            rearranged(&["a", "b", "c"], &["stage", "a", "c"], 6),
            ["a", "stage", "c"]
        );
    }

    #[test]
    fn a_new_window_pushes_the_former_one_to_the_top_and_the_least_used_out_of_sight() {
        assert_eq!(
            rearranged(&["a", "b", "c"], &["stage", "c", "a", "b"], 3),
            ["stage", "a", "c", "b"]
        );
        assert_eq!(
            rearranged(&[], &["first", "second"], 3),
            ["first", "second"]
        );
    }

    #[test]
    fn a_closed_pile_leaves_no_gap() {
        assert_eq!(rearranged(&["a", "b", "c"], &["c", "a"], 6), ["a", "c"]);
    }
}
