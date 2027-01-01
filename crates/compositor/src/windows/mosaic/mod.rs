mod groups;
mod layout;
mod lights;
mod moves;
mod tabs;

use std::cell::{Cell, OnceCell, RefCell};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use config::{AppRule, LayoutRule, NewWindows, OtherDesktops, SpaceLayout, TabBarPlace, Tiling};
use ctdesign::Rgba;
use smithay::desktop::Space;
use smithay::output::Output;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State as ToplevelState;
use smithay::utils::{IsAlive, Logical, Rectangle};

use crate::displays::{identity, output_geometry};
use crate::effects::TiledLook;
use crate::frames::Frames;
use crate::state::State;
use crate::windows::frame::{Part, Window};
use crate::windows::hide::{app_id_of, command_of};
use crate::windows::minimize::Minimized;
use crate::windows::placement::placed;
use crate::windows::sheet::{attached, drawn_before, sheet_root, skip_presenting, system_window};
use crate::windows::stage::{off_stage, unseen};
use crate::windows::tiling::{
    filled, fits, fixed_width, forget_tile, kept_inside, mark_maximized, requested_frame,
    size_limits,
};
use crate::windows::window_grab::resizing;
use crate::workspaces::desktops::{dismiss_popups_of, send_changed_state, suspend};
use crate::workspaces::full_screen::{
    desktop_of, entering_full_screen, full_screen_window, is_full_screen, waiting,
};
pub use groups::raise_tied;
use layout::Measures;
pub use lights::served;
use lights::{Dress, dress, undress, undress_in_full_screen};
pub use tabs::{Pointed, Tabs, tab_bar_below, tabs};
use tabs::{Tab, tab_of};

pub struct Mosaic {
    settings: Tiling,
    preview: Option<Tiling>,
    firefox_styled: bool,
    stale: bool,
    seen: u64,
    seated: bool,
    readings: u32,
    resizing: bool,
    desktops: Vec<usize>,
    layouts: Vec<(usize, Output, SpaceLayout)>,
    groups: u32,
    pointed: Option<Rc<Tab>>,
}

#[derive(Default)]
struct Piece {
    seat: RefCell<Option<Seat>>,
    display: RefCell<Option<Output>>,
    arranged: Cell<bool>,
    floats: Cell<bool>,
    tab: OnceCell<Rc<Tab>>,
    tabs: RefCell<Option<Rc<Tabs>>>,
    carried: Cell<bool>,
    concealed: Cell<bool>,
    bare: Cell<bool>,
    tabbed: Cell<bool>,
    plain: Cell<bool>,
    beside_tiles: Cell<bool>,
    edged: Cell<bool>,
    served: Cell<bool>,
    target: Cell<Rectangle<i32, Logical>>,
    rule: Cell<Option<(u32, Option<usize>)>>,
    border: Cell<Option<bool>>,
    border_color: Cell<Option<Rgba>>,
}

struct Seat {
    space: usize,
    display: Output,
    order: usize,
    group: Option<u32>,
    free: Free,
}

#[derive(Clone, Copy)]
struct Free {
    frame: Rectangle<i32, Logical>,
    work: Rectangle<i32, Logical>,
}

impl Seat {
    fn is_in(&self, space: usize, display: &Output) -> bool {
        self.space == space && self.display == *display
    }
}

fn order(window: &Window) -> Option<usize> {
    let seat = piece(window).seat.borrow();
    seat.as_ref().map(|seat| seat.order)
}

fn set_order(window: &Window, order: usize) {
    if let Some(seat) = &mut *piece(window).seat.borrow_mut() {
        seat.order = order;
    }
}

fn piece(window: &Window) -> &Piece {
    window.user_data().get_or_insert(Piece::default)
}

fn seated_in(window: &Window, space: usize, display: &Output) -> Option<usize> {
    let seat = piece(window).seat.borrow();
    let here = seat.as_ref().filter(|seat| seat.is_in(space, display))?;
    Some(here.order)
}

pub fn arranged(window: &Window) -> bool {
    piece(window).arranged.get()
}

pub fn seated(window: &Window) -> bool {
    arranged(window) || floats(window)
}

pub fn in_tiled_domain(window: &Window) -> bool {
    seated(window) || piece(window).beside_tiles.get()
}

pub fn border(window: &Window, general: TiledLook) -> Option<(u8, Option<Rgba>)> {
    let piece = piece(window);
    let shown = in_tiled_domain(window) && piece.border.get().unwrap_or(general.border);
    let color = || piece.border_color.get().or(general.border_color);
    shown.then(|| (general.border_width, color()))
}

fn opaque([r, g, b]: [f32; 3]) -> Rgba {
    Rgba { r, g, b, a: 1.0 }
}

fn floats(window: &Window) -> bool {
    piece(window).floats.get()
}

fn carried(window: &Window) -> bool {
    piece(window).carried.get()
}

pub fn tucked(window: &Window) -> bool {
    piece(window).concealed.get()
}

pub fn concealed(window: &Window) -> bool {
    tucked(window) || unseen(window)
}

pub fn bare(window: &Window) -> bool {
    piece(window).bare.get()
}

pub fn plain(window: &Window) -> bool {
    piece(window).plain.get()
}

pub fn edged(window: &Window) -> bool {
    piece(window).edged.get() && !arranged(window)
}

pub fn display_of<'a>(
    window: &Window,
    frames: &'a [Frames],
    mirrors: &[(Output, Output)],
) -> Option<&'a Output> {
    let display = piece(window).display.borrow();
    let display = display.as_ref()?;
    let mirrors = mirrors.iter().any(|(mirror, _)| mirror == display);
    let mut outputs = frames.iter().map(|frames| &frames.output);
    outputs.find(|output| *output == display && !mirrors)
}

pub fn screen_of(window: &Window) -> Option<Rectangle<i32, Logical>> {
    let display = piece(window).display.borrow();
    display.as_ref().map(output_geometry)
}

pub fn pinned(window: &Window) -> bool {
    piece(window).display.borrow().is_some()
}

pub fn front_to_back(desktop: &Space<Window>) -> impl Iterator<Item = &Window> {
    let free = desktop.elements().rev().filter(|window| !arranged(window));
    free.chain(desktop.elements().rev().filter(|window| arranged(window)))
}

pub fn stands_alone(window: &Window) -> bool {
    window.alive()
        && placed(window)
        && !is_full_screen(window)
        && !waiting(window)
        && !attached(window)
        && window.panel().is_none()
        && !system_window(window)
}

fn tiles_by_nature(window: &Window) -> bool {
    stands_alone(window) && window.resizable() && !fixed_width(window)
}

fn allowed(window: &Window, target: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
    let (min, max) = size_limits(window);
    let wanted = window.client_size(target.size);
    let within = |length: i32, min: i32, max: i32| match max {
        0 => length.max(min),
        max => length.min(max).max(min),
    };
    let bar = target.size - wanted;
    let size = (
        within(wanted.w, min.w, max.w),
        within(wanted.h, min.h, max.h),
    );
    Rectangle::new(target.loc, bar + size.into())
}

fn renumbered(rules: &[LayoutRule], before: &[usize], now: &[usize]) -> Vec<LayoutRule> {
    let removed = before.iter().filter(|space| !now.contains(space)).count() as u32;
    let moved = |number: u32| match before.get(number.checked_sub(1)? as usize) {
        Some(space) => Some(now.iter().position(|other| other == space)? as u32 + 1),
        None => Some(number - removed),
    };
    let followed = |rule: &LayoutRule| {
        let desktop = match rule.desktop {
            Some(number) => Some(moved(number)?),
            None => None,
        };
        Some(LayoutRule {
            desktop,
            ..rule.clone()
        })
    };
    rules.iter().filter_map(followed).collect()
}

impl Mosaic {
    pub fn load() -> Mosaic {
        Mosaic {
            settings: Tiling::load(),
            preview: None,
            firefox_styled: OtherDesktops::load().firefox_traffic_lights,
            stale: true,
            seen: 0,
            seated: false,
            readings: 0,
            resizing: false,
            desktops: Vec::new(),
            layouts: Vec::new(),
            groups: 0,
            pointed: None,
        }
    }

    pub fn settings(&self) -> &Tiling {
        &self.settings
    }

    pub fn readings(&self) -> u32 {
        self.readings
    }

    fn in_use(&self) -> bool {
        let chosen = [&self.settings.own_layouts, &self.settings.rules];
        self.seated
            || self.preview.is_some()
            || self.settings.automatic
            || chosen.iter().any(|rules| !rules.is_empty())
    }

    pub fn look(&self, unfolded: f64) -> TiledLook {
        let settings = &self.settings;
        let dim = f64::from(u8::from(settings.dim_inactive)) * (1.0 - unfolded.clamp(0.0, 1.0));
        TiledLook {
            border: settings.border,
            border_width: settings.border_width,
            border_color: settings.border_color.map(opaque),
            dim: dim as f32,
            unfolded,
        }
    }

    pub fn layout_in(&self, space: usize, display: &Output) -> SpaceLayout {
        self.layouts
            .iter()
            .find(|(known, output, _)| *known == space && output == display)
            .map_or(SpaceLayout::Floating, |(.., layout)| *layout)
    }

    pub fn rearrange(&mut self) {
        self.stale = true;
    }

    pub fn reread_apps(&mut self) {
        self.readings += 1;
        self.stale = true;
    }
}

impl State {
    pub fn reload_tiling(&mut self) {
        self.mosaic.settings = Tiling::load();
        self.mosaic.preview = None;
        self.mosaic.firefox_styled = OtherDesktops::load().firefox_traffic_lights;
        self.mosaic.desktops = self.desktops_in_order();
        self.mosaic.layouts.clear();
        self.mosaic.reread_apps();
    }

    pub fn preview_layout(&mut self, wanted: Option<(String, u32, SpaceLayout)>) {
        let mosaic = &self.mosaic;
        let preview =
            wanted
                .filter(|_| self.layout_menu_open())
                .map(|(display, desktop, layout)| {
                    mosaic.settings.with_layout(&display, desktop, layout)
                });
        if preview != self.mosaic.preview {
            self.mosaic.preview = preview;
            self.mosaic.stale = true;
        }
    }

    pub fn tiled_edge_gap(&self) -> i32 {
        let from_screen = i32::from(self.mosaic.settings.edge_gap);
        (from_screen - self.screen_frame.width()).max(0)
    }

    fn measures(&self) -> Measures {
        let settings = &self.mosaic.settings;
        Measures {
            window_gap: settings.window_gap.into(),
            edge_gap: self.tiled_edge_gap(),
            lone_without_gaps: settings.lone_window_without_gaps,
            main_width: settings.main_width,
            main_beside_tabs: settings.main_beside_tabs,
        }
    }

    pub fn unpin(&mut self, window: &Window) {
        let piece = piece(window);
        piece.arranged.set(false);
        piece.display.take();
        self.mosaic.stale = true;
    }

    fn desktops_in_order(&self) -> Vec<usize> {
        let desktops = self.desktops.iter();
        desktops
            .filter(|entry| full_screen_window(entry).is_none())
            .map(Space::id)
            .collect()
    }

    pub fn desktops_keep_their_numbers(&self) -> bool {
        self.mosaic.settings.desktops_are_numbered_by_rule()
    }

    pub fn settle_mosaic(&mut self) {
        if self.mosaic.preview.is_some() && !self.layout_menu_open() {
            self.preview_layout(None);
        }
        if !self.mosaic.in_use() {
            return;
        }
        let seen = self.mosaic_seen();
        if !std::mem::take(&mut self.mosaic.stale) && seen == self.mosaic.seen {
            return;
        }
        self.mosaic.seen = seen;
        self.follow_desktop_numbers();
        self.arrange_mosaic();
    }

    fn mosaic_seen(&self) -> u64 {
        let mut seen = DefaultHasher::new();
        (self.dock.separate_spaces, self.mirrors.len()).hash(&mut seen);
        for output in self.outputs() {
            let corner = output.current_location();
            let work = self.work_area_of(output).unwrap_or_default();
            (corner.x, corner.y, work.loc.x, work.loc.y).hash(&mut seen);
            (work.size.w, work.size.h).hash(&mut seen);
        }
        for desktop in &self.desktops {
            (desktop.id(), desktop.elements().len()).hash(&mut seen);
            for window in desktop.elements() {
                let nature = (stands_alone(window), tiles_by_nature(window));
                (window.id(), nature, window.draws_own_bar()).hash(&mut seen);
                entering_full_screen(window).hash(&mut seen);
                let leads = floats(window) && tabs::leads(window);
                let still = || !resizing(window) && requested_frame(window).is_none();
                if let Some(frame) = desktop
                    .element_geometry(window)
                    .filter(|_| leads && still())
                {
                    (frame.loc.x, frame.loc.y, frame.size.w, frame.size.h).hash(&mut seen);
                }
            }
        }
        seen.finish()
    }

    fn follow_desktop_numbers(&mut self) {
        let now = self.desktops_in_order();
        let before = std::mem::replace(&mut self.mosaic.desktops, now);
        let own = &self.mosaic.settings.own_layouts;
        if before.is_empty() || before == self.mosaic.desktops || own.is_empty() {
            return;
        }
        let followed = renumbered(own, &before, &self.mosaic.desktops);
        if followed == *own {
            return;
        }
        if let Err(error) = Tiling::store_own_layouts(&followed) {
            tracing::warn!(%error, "the layouts did not follow their desktops");
        }
        self.mosaic.settings.own_layouts = followed;
        self.mosaic.readings += 1;
    }

    fn arrange_mosaic(&mut self) {
        let displays: Vec<(Output, String)> = self
            .outputs()
            .filter(|output| self.mirror_source(output).is_none())
            .map(|output| (output.clone(), identity(output)))
            .collect();
        self.mosaic.layouts.clear();
        for entry in 0..self.desktops.len() {
            let number = desktop_of(&self.desktops, entry);
            for (display, name) in &displays {
                let tiling = self
                    .mosaic
                    .preview
                    .as_ref()
                    .unwrap_or(&self.mosaic.settings);
                let layout = number.map_or(SpaceLayout::Floating, |number| {
                    tiling.layout_of(name, number)
                });
                let space = self.desktops[entry].id();
                self.mosaic.layouts.push((space, display.clone(), layout));
                self.arrange_space(entry, display, layout);
            }
            self.follow_sheets(entry);
        }
        for minimized in &self.minimized {
            for window in minimized.windows() {
                self.conceal(minimized.entry, window, false);
            }
        }
        let minimized = self.minimized.iter().flat_map(Minimized::windows);
        let away = minimized.chain(self.hidden.iter().map(|hidden| &hidden.window));
        let mut seated = false;
        for window in away {
            let piece = piece(window);
            seated |= piece.seat.borrow().is_some() || piece.beside_tiles.get();
            piece.arranged.set(false);
            piece.floats.set(false);
            piece.concealed.set(false);
        }
        for window in self.desktops.iter().flat_map(Space::elements) {
            seated |= piece(window).seat.borrow().is_some() || piece(window).beside_tiles.get();
        }
        self.mosaic.seated = seated;
        self.needs_redraw = true;
        self.rearrange_expansion();
    }

    fn arrange_space(&mut self, entry: usize, display: &Output, layout: SpaceLayout) {
        let space = self.desktops[entry].id();
        let (mut row, mut new, mut leaving) = (Vec::new(), Vec::new(), Vec::new());
        let mut loose = Vec::new();
        for window in self.desktops[entry].elements() {
            if off_stage(window) || self.window_output(window) != *display {
                continue;
            }
            let tiles = layout != SpaceLayout::Floating
                && tiles_by_nature(window)
                && !self.stays_loose(window);
            match seated_in(window, space, display) {
                Some(_) if tiles => row.push(window.clone()),
                _ if piece(window).carried.get() || entering_full_screen(window) => {}
                _ if tiles => new.push(window.clone()),
                _ => {
                    if piece(window).seat.borrow().is_some() {
                        leaving.push(window.clone());
                    }
                    loose.push(window.clone());
                }
            }
        }
        for window in row.iter().chain(&new) {
            piece(window).beside_tiles.set(false);
        }
        for window in leaving {
            self.leave_seat(&window, display);
        }
        for window in loose {
            self.put_beside_tiles(&window, layout != SpaceLayout::Floating);
        }
        let mut active = row.last().cloned();
        row.sort_by_key(|window| (seated_in(window, space, display), arranged(window)));
        new.sort_by_key(|window| window.id());
        if layout == SpaceLayout::FloatingTabs {
            return self.arrange_groups(entry, display, row, new);
        }
        for window in new {
            self.take_seat(&window, space, display);
            let at = self.place_of_new(&row, active.as_ref());
            active = Some(window.clone());
            row.insert(at, window);
        }
        let work = self.tiled_area_of(entry, display);
        let Some(work) = work.filter(|_| !row.is_empty()) else {
            return;
        };
        let group = match layout {
            SpaceLayout::Tabs => &row[usize::from(self.mosaic.settings.main_beside_tabs)..],
            SpaceLayout::OneAtATime => &row[..],
            _ => &[],
        };
        let shown = self.front_of(entry, group);
        let front = self.desktops[entry]
            .elements()
            .rev()
            .find_map(|window| row.iter().position(|seated| seated == window))
            .unwrap_or(0);
        let tabs = shown
            .as_ref()
            .filter(|_| layout == SpaceLayout::Tabs)
            .and_then(|shown| self.tie(group, shown, false));
        let frames = layout::frames(layout, work, row.len(), front, self.measures());
        for (order, (window, frame)) in row.iter().zip(frames).enumerate() {
            let piece = piece(window);
            if piece.floats.replace(false) {
                self.stop_floating(window, display);
            }
            set_order(window, order);
            if piece.carried.get() {
                continue;
            }
            let grouped = group.contains(window);
            piece.display.replace(Some(display.clone()));
            piece.tabs.replace(tabs.clone().filter(|_| grouped));
            self.conceal(entry, window, grouped && shown.as_ref() != Some(window));
            self.seat_at(window, frame);
            if piece.tabs.borrow().is_some() {
                skip_presenting(window);
            }
        }
    }

    fn place_of_new(&self, row: &[Window], active: Option<&Window>) -> usize {
        match self.mosaic.settings.new_windows {
            NewWindows::AtTheEnd => row.len(),
            NewWindows::AsMain => 0,
            NewWindows::AfterActive => row
                .iter()
                .position(|other| active == Some(other))
                .map_or(row.len(), |active| active + 1),
        }
    }

    fn front_of(&self, entry: usize, group: &[Window]) -> Option<Window> {
        let mut windows = self.desktops[entry].elements().rev();
        windows
            .find(|window| !carried(window) && group.contains(window))
            .cloned()
    }

    fn tie(&self, group: &[Window], shown: &Window, floating: bool) -> Option<Rc<Tabs>> {
        let tied = || group.iter().filter(|window| !carried(window));
        let shown = tied().position(|window| window == shown)?;
        (tied().count() > 1).then(|| {
            Rc::new(Tabs {
                below: self.mosaic.settings.tab_bar == TabBarPlace::Below,
                floating,
                shown,
                buttons: self.mosaic.settings.tab_buttons,
                list: tied().map(tab_of).collect(),
            })
        })
    }

    fn app_rule(&self, window: &Window) -> Option<&AppRule> {
        let Tiling { apps, .. } = &self.mosaic.settings;
        if apps.is_empty() {
            return None;
        }
        let known = &piece(window).rule;
        let read = known.get().filter(|(at, _)| *at == self.mosaic.readings);
        let (_, rule) = read.unwrap_or_else(|| {
            let app_id = app_id_of(window).unwrap_or_default();
            let rule = self.mosaic.settings.rule_of(&app_id, &command_of(window));
            (self.mosaic.readings, rule)
        });
        known.set(Some((self.mosaic.readings, rule)));
        apps.get(rule?)
    }

    fn stays_loose(&self, window: &Window) -> bool {
        self.app_rule(window).is_some_and(|rule| rule.loose)
    }

    fn free_now(&self, window: &Window, display: &Output) -> Free {
        let corner = output_geometry(display).loc;
        let from_corner =
            |area: Rectangle<i32, Logical>| Rectangle::new(area.loc - corner, area.size);
        Free {
            frame: from_corner(self.frame_of(window).unwrap_or_default()),
            work: from_corner(self.work_area_of(display).unwrap_or_default()),
        }
    }

    fn remember_place(&self, window: &Window, display: &Output) {
        if let Some(seat) = &mut *piece(window).seat.borrow_mut() {
            seat.free = self.free_now(window, display);
        }
    }

    fn stop_floating(&self, window: &Window, display: &Output) {
        match piece(window).tabs.take() {
            Some(_) => forget_tile(window),
            None => self.remember_place(window, display),
        }
    }

    fn take_seat(&self, window: &Window, space: usize, display: &Output) {
        let mut seat = piece(window).seat.borrow_mut();
        let free = seat.take().map(|seat| seat.free);
        *seat = Some(Seat {
            space,
            display: display.clone(),
            order: 0,
            group: None,
            free: free.unwrap_or_else(|| self.free_now(window, display)),
        });
    }

    fn frame_of(&self, window: &Window) -> Option<Rectangle<i32, Logical>> {
        let mut entries = self.desktops.iter();
        requested_frame(window).or_else(|| entries.find_map(|entry| entry.element_geometry(window)))
    }

    fn free_frame(&self, window: &Window, display: &Output) -> Option<Rectangle<i32, Logical>> {
        let free = piece(window).seat.borrow().as_ref()?.free;
        let corner = output_geometry(display).loc;
        let on_display =
            |area: Rectangle<i32, Logical>| Rectangle::new(area.loc + corner, area.size);
        let before = on_display(free.frame);
        let work = self.work_area_of(display).unwrap_or_default();
        let kept = kept_inside(before, on_display(free.work), work);
        let size = match fits(window, window.client_size(kept.size)) {
            true => kept.size,
            false => before.size,
        };
        Some(Rectangle::new(kept.loc, size))
    }

    fn leave_seat(&mut self, window: &Window, display: &Output) {
        let piece = piece(window);
        piece.arranged.set(false);
        let floated = piece.floats.replace(false);
        if is_full_screen(window) || waiting(window) {
            piece.tabs.take();
            if undress_in_full_screen(window) {
                send_changed_state(window);
            }
            return;
        }
        undress(window);
        if floated {
            self.stop_floating(window, display);
        }
        piece.tabs.take();
        let free = self.free_frame(window, display);
        piece.seat.take();
        mark_maximized(window.toplevel().unwrap(), filled(window));
        if let Some(free) = free {
            self.glide(window, free);
        }
    }

    fn put_beside_tiles(&self, window: &Window, in_tiled_domain: bool) {
        let beside = in_tiled_domain && stands_alone(window);
        let was = piece(window).beside_tiles.replace(beside);
        let changed = match (was, beside) {
            (_, true) => self.dress(window, true),
            (true, false) if is_full_screen(window) || waiting(window) => {
                undress_in_full_screen(window)
            }
            (true, false) => {
                undress(window);
                true
            }
            (false, false) => false,
        };
        if changed {
            send_changed_state(window);
        }
    }

    fn dress(&self, window: &Window, title_bar: bool) -> bool {
        let rule = self.app_rule(window);
        let chosen = |own: fn(&AppRule) -> Option<bool>| rule.and_then(own);
        let window_buttons = self.mosaic.settings.window_buttons;
        let piece = piece(window);
        piece.border.set(chosen(|rule| rule.border));
        let color = rule.and_then(|rule| rule.border_color);
        piece.border_color.set(color.map(opaque));
        let with = Dress {
            bare: !chosen(|rule| rule.title_bar).unwrap_or(title_bar),
            buttons: chosen(|rule| rule.window_buttons).unwrap_or(window_buttons),
            firefox_styled: self.mosaic.firefox_styled,
        };
        dress(window, with)
    }

    fn seat_at(&mut self, window: &Window, target: Rectangle<i32, Logical>) {
        if entering_full_screen(window) {
            return;
        }
        if self.mosaic.resizing && requested_frame(window).is_some() {
            self.mosaic.stale = true;
            return;
        }
        let piece = piece(window);
        let fresh = !piece.arranged.replace(true);
        let dressed = self.dress(window, self.mosaic.settings.title_bars);
        if fresh {
            mark_maximized(window.toplevel().unwrap(), false);
        }
        let same = piece.target.replace(target) == target;
        let there = self.frame_of(window).map(|frame| frame.loc) == Some(target.loc);
        if fresh || dressed || !same || !there {
            self.glide(window, allowed(window, target));
        }
    }

    fn glide(&mut self, window: &Window, target: Rectangle<i32, Logical>) {
        let mut entries = self.desktops.iter();
        let Some(from) = entries.find_map(|entry| entry.element_geometry(window)) else {
            return;
        };
        if self.mosaic.resizing {
            return self.move_resize(window, target);
        }
        let seen = self.shows(window) && !concealed(window);
        if !seen || !drawn_before(window) {
            let free = target.size - from.size;
            let loc = match seen {
                true => target.loc + free.downscale(2).to_point(),
                false => target.loc,
            };
            self.relocate(window, loc);
            return self.move_resize(window, target);
        }
        match requested_frame(window).is_none() && target.size == from.size {
            true => {
                self.relocate(window, target.loc);
                send_changed_state(window);
            }
            false => self.move_resize(window, target),
        }
        self.animate_frame(window, from, false);
    }

    fn follow_sheets(&self, entry: usize) {
        let desktop = &self.desktops[entry];
        for window in desktop.elements().filter(|window| !seated(window)) {
            let parent = sheet_root(desktop, window);
            let display = match arranged(parent) {
                true => piece(parent).display.borrow().clone(),
                false => None,
            };
            self.conceal(entry, window, seated(parent) && tucked(parent));
            piece(window).display.replace(display);
        }
    }

    fn conceal(&self, entry: usize, window: &Window, hide: bool) {
        if piece(window).concealed.replace(hide) == hide {
            return;
        }
        let toplevel = window.toplevel().unwrap();
        if hide {
            dismiss_popups_of(toplevel.wl_surface());
            if !self.recorded_windows().any(|recorded| recorded == window) {
                suspend(window, &self.output);
            }
        } else if self.shown(entry) {
            toplevel.with_pending_state(|state| {
                state.states.unset(ToplevelState::Suspended);
            });
            send_changed_state(window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_follows_its_desktop_goes_away_with_it_and_waits_for_one_that_is_not_there_yet() {
        let rule = |desktop, layout| LayoutRule {
            display: Some("one".to_owned()),
            desktop: Some(desktop),
            layout,
        };
        let rules = [
            rule(1, SpaceLayout::Grid),
            rule(2, SpaceLayout::Ribbon),
            rule(5, SpaceLayout::Columns),
        ];
        let followed = |before: &[usize], now: &[usize]| renumbered(&rules, before, now);
        assert_eq!(
            followed(&[7, 8, 9], &[8, 9, 7]),
            [
                rule(3, SpaceLayout::Grid),
                rule(1, SpaceLayout::Ribbon),
                rule(5, SpaceLayout::Columns)
            ]
        );
        assert_eq!(
            followed(&[7, 8], &[8]),
            [rule(1, SpaceLayout::Ribbon), rule(4, SpaceLayout::Columns)]
        );
        assert_eq!(followed(&[7], &[7, 8]), rules);
    }
}
