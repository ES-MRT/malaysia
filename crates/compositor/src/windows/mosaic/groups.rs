use smithay::utils::{FrameExtents, Point, SERIAL_COUNTER, Size};

use super::layout::Side;
use super::*;
use crate::windows::frame::{BAR, buttons};
use crate::windows::tiling::share_tile;
use crate::workspaces::desktops::move_window;

fn group_of(window: &Window) -> Option<u32> {
    let seat = piece(window).seat.borrow();
    seat.as_ref().and_then(|seat| seat.group)
}

fn set_group(window: &Window, group: u32) {
    if let Some(seat) = &mut *piece(window).seat.borrow_mut() {
        seat.group = Some(group);
    }
}

pub fn raise_tied(desktop: &mut Space<Window>, window: &Window) {
    let Some(tied) = tabs(window) else {
        return;
    };
    let holds = |other: &&Window| tied.place_of(other).is_some();
    let behind: Vec<Window> = desktop.elements().filter(holds).cloned().collect();
    for other in behind {
        desktop.raise_element(&other, false);
    }
}

fn split_size(size: Size<i32, Logical>) -> Size<i32, Logical> {
    size.to_f64()
        .upscale(design::TILING_SPLIT_SHARE)
        .to_i32_round()
}

impl Mosaic {
    fn new_group(&mut self) -> u32 {
        self.groups += 1;
        self.groups
    }
}

impl State {
    pub(super) fn arrange_groups(
        &mut self,
        entry: usize,
        display: &Output,
        row: Vec<Window>,
        new: Vec<Window>,
    ) {
        let space = self.desktops[entry].id();
        let (grouped, loners): (Vec<Window>, Vec<Window>) = row
            .iter()
            .cloned()
            .partition(|window| group_of(window).is_some());
        let used = self.front_of(entry, &grouped).as_ref().and_then(group_of);
        let used = used.unwrap_or_else(|| self.mosaic.new_group());
        for window in &loners {
            set_group(window, used);
        }
        let mut active = self.front_of(entry, &row);
        let mut groups: Vec<(u32, Vec<Window>)> = Vec::new();
        let members_of = |groups: &mut Vec<(u32, Vec<Window>)>, group| {
            let known = groups.iter().position(|(known, _)| *known == group);
            known.unwrap_or_else(|| {
                groups.push((group, Vec::new()));
                groups.len() - 1
            })
        };
        for window in row {
            let at = members_of(&mut groups, group_of(&window).unwrap_or(used));
            groups[at].1.push(window);
        }
        for window in new {
            let group = active.as_ref().and_then(group_of).unwrap_or(used);
            self.take_seat(&window, space, display);
            set_group(&window, group);
            let at = members_of(&mut groups, group);
            let members = &mut groups[at].1;
            let place = self.place_of_new(members, active.as_ref());
            members.insert(place, window.clone());
            active = Some(window);
        }
        let mut orders = 0..;
        for (_, members) in groups {
            for (window, order) in members.iter().zip(&mut orders) {
                set_order(window, order);
            }
            self.settle_group(entry, display, &members);
        }
    }

    fn settle_group(&mut self, entry: usize, display: &Output, members: &[Window]) {
        if members.iter().any(carried) {
            return;
        }
        let Some(shown) = self.front_of(entry, members) else {
            return;
        };
        let leads =
            |window: &&Window| members.contains(window) && floats(window) && !concealed(window);
        let leader = self.desktops[entry].elements().rev().find(leads);
        let leader = leader.unwrap_or(&shown).clone();
        let frame = match arranged(&leader) {
            true => self.free_frame(&leader, display),
            false => self.frame_of(&leader),
        };
        let Some(frame) = frame else {
            return;
        };
        let tied = self.tie(members, &shown, true);
        for window in members
            .iter()
            .filter(|window| !entering_full_screen(window))
        {
            let piece = piece(window);
            let tiled = piece.arranged.replace(false);
            let arriving = !piece.floats.replace(true) || tiled;
            piece.display.take();
            piece.tabs.replace(tied.clone());
            share_tile(&leader, window);
            let zoomed = tied.is_none() && filled(window);
            let dressed =
                self.dress(window, false) | mark_maximized(window.toplevel().unwrap(), zoomed);
            self.conceal(entry, window, *window != shown);
            let leads = *window == leader && !tiled;
            let target = match leads {
                true => frame,
                false => allowed(window, frame),
            };
            if arriving {
                self.glide(window, target);
            } else if dressed || self.frame_of(window) != Some(target) {
                if !leads {
                    self.relocate(window, target.loc);
                }
                self.move_resize(window, target);
            }
            if tied.is_some() {
                skip_presenting(window);
            }
        }
    }

    pub fn size_tab_ahead(&self, window: &Window) {
        let display = self.active_output();
        let settings = &self.mosaic.settings;
        let in_group = |other: &&Window| match self.layout_on(&display) {
            SpaceLayout::FloatingTabs => floats(other),
            SpaceLayout::Tabs if settings.main_beside_tabs => {
                settings.new_windows != NewWindows::AsMain
                    && arranged(other)
                    && order(other) > Some(0)
            }
            SpaceLayout::Tabs => arranged(other),
            _ => false,
        };
        let toplevel = window.toplevel().unwrap();
        let mut others = self.desktops[self.current_on(&display)].elements().rev();
        let Some(front) = others.find(in_group).filter(|_| {
            toplevel.parent().is_none()
                && window.panel().is_none()
                && window.resizable()
                && !fixed_width(window)
                && !self.stays_loose(window)
        }) else {
            return;
        };
        if let Some(frame) = self.frame_of(front) {
            let size = frame.size - Size::from((0, BAR));
            toplevel.with_pending_state(|state| state.size = Some(size));
        }
    }

    pub fn tied_to(&self, window: &Window) -> Vec<Window> {
        let Some(tabs) = tabs(window) else {
            return vec![window.clone()];
        };
        let tabs = tabs.list.iter();
        tabs.filter_map(|tab| self.window_for_surface(&tab.surface).cloned())
            .collect()
    }

    pub fn tab_window(&self, window: &Window, index: usize) -> Option<Window> {
        let tabs = tabs(window)?;
        self.window_for_surface(&tabs.list.get(index)?.surface)
            .cloned()
    }

    fn place_tab(&mut self, window: &Window, to: usize) {
        let mut tied = self.tied_to(window);
        tied.sort_by_key(order);
        let orders: Vec<usize> = tied.iter().filter_map(order).collect();
        tied.retain(|other| other != window);
        tied.insert(to.min(tied.len()), window.clone());
        for (window, order) in tied.iter().zip(orders) {
            set_order(window, order);
        }
        self.mosaic.stale = true;
    }

    pub fn slide_tab(&mut self, window: &Window, at: Point<f64, Logical>) -> bool {
        let frame = self
            .shown_desktop_of(window)
            .and_then(|desktop| desktop.element_geometry(window));
        let Some((tabs, frame)) = tabs(window).zip(frame) else {
            return false;
        };
        let strip = window.bar_in(frame);
        let reach = (strip + FrameExtents::new(0, 0, BAR / 2, BAR / 2)).to_f64();
        if !(reach.loc.y..reach.loc.y + reach.size.h).contains(&at.y) {
            return false;
        }
        let row = tabs.row(reach.size.w, buttons(window, &self.button_layout));
        let to = row.nearest(at.x - reach.loc.x);
        if tabs.place_of(window) != Some(to) {
            self.place_tab(window, to);
        }
        true
    }

    pub fn pull_tab(
        &mut self,
        window: &Window,
        from: Point<f64, Logical>,
        at: Point<f64, Logical>,
    ) -> Option<Rectangle<i32, Logical>> {
        let entry = self.entry_holding(window)?;
        let frame = self.desktops[entry].element_geometry(window)?;
        let pulled = match floats(window) {
            true => {
                let held = Point::from((design::TILING_TAB_WIDTH / 2, BAR / 2));
                self.split_off(window);
                Rectangle::new(at.to_i32_round() - held, split_size(frame.size))
            }
            false => Rectangle::new(frame.loc + (at - from).to_i32_round(), frame.size),
        };
        self.conceal(entry, window, false);
        self.carry(window);
        Some(pulled)
    }

    fn split_off(&mut self, window: &Window) {
        set_group(window, self.mosaic.new_group());
        piece(window).tabs.take();
        forget_tile(window);
        self.mosaic.stale = true;
    }

    pub fn separate_tab(&mut self) {
        let active = self.active_float(&self.active_output());
        let Some(window) = active.filter(|window| tabs(window).is_some()) else {
            return;
        };
        let Some(frame) = self.frame_of(&window) else {
            return;
        };
        let step = Point::from((design::TILING_SPLIT_STEP, design::TILING_SPLIT_STEP));
        self.split_off(&window);
        let apart = Rectangle::new(frame.loc + step, split_size(frame.size));
        self.move_resize(&window, apart);
        self.animate_frame(&window, frame, false);
    }

    pub fn merge_windows(&mut self) {
        let display = self.active_output();
        let groups = || self.floats_on(&display);
        let Some(used) = groups().next().and_then(group_of) else {
            return;
        };
        let mut row: Vec<&Window> = groups().collect();
        row.sort_by_key(|window| {
            let group = group_of(window);
            (group != Some(used), group, order(window))
        });
        for (order, window) in row.into_iter().enumerate() {
            set_order(window, order);
            set_group(window, used);
        }
        self.mosaic.stale = true;
    }

    fn floats_on(&self, display: &Output) -> impl Iterator<Item = &Window> {
        let desktop = &self.desktops[self.current_on(display)];
        let here = move |window: &&Window| {
            floats(window) && seated_in(window, desktop.id(), display).is_some()
        };
        desktop.elements().rev().filter(here)
    }

    pub(super) fn active_float(&self, display: &Output) -> Option<Window> {
        let top = self.top_window_on(display)?;
        let root = sheet_root(&self.desktops[self.current_on(display)], &top);
        floats(root).then(|| root.clone())
    }

    pub(super) fn group_beside(
        &self,
        display: &Output,
        window: &Window,
        side: Side,
    ) -> Option<Window> {
        let centre = |window: &Window| {
            let frame = self.frame_of(window)?;
            Some(2 * frame.loc.x + frame.size.w)
        };
        let from = centre(window)?;
        let ahead = |other: &Window| match side {
            Side::Left => Some(from - centre(other)?),
            _ => Some(centre(other)? - from),
        };
        let others = self.floats_on(display).filter(|other| !concealed(other));
        others
            .filter_map(|other| Some((other, ahead(other).filter(|ahead| *ahead > 0)?)))
            .min_by_key(|(_, ahead)| *ahead)
            .map(|(other, _)| other.clone())
    }

    pub(super) fn slot_under(
        &self,
        window: &Window,
        at: Point<f64, Logical>,
    ) -> Option<(Window, usize, Rectangle<i32, Logical>)> {
        let display = self.output_at(at)?;
        let grouped = [SpaceLayout::Tabs, SpaceLayout::FloatingTabs];
        if self.expansion.open
            || !grouped.contains(&self.layout_on(display))
            || !tiles_by_nature(window)
            || self.stays_loose(window)
        {
            return None;
        }
        let desktop = &self.desktops[self.current_on(display)];
        let (other, frame) = front_to_back(desktop)
            .filter(|other| *other != window && !carried(other) && !concealed(other))
            .find_map(|other| {
                let frame = desktop.element_geometry(other)?;
                frame.to_f64().contains(at).then_some((other, frame))
            })?;
        let tied = tabs(other);
        let strip = match tied.is_some() {
            true => other.bar_in(frame),
            false if floats(other) => Rectangle::new(frame.loc, (frame.size.w, BAR).into()),
            false => return None,
        };
        if !strip.to_f64().contains(at) {
            return None;
        }
        let whole = tabs(window).is_some();
        let place = match tied {
            Some(tied) if !whole => {
                let layout = buttons(other, &self.button_layout);
                let row = tied.row(f64::from(strip.size.w), layout);
                row.gap_at(at.x - f64::from(strip.loc.x))
            }
            Some(tied) => tied.list.len(),
            None => 1,
        };
        Some((other.clone(), place, strip))
    }

    pub(super) fn bring_tied(&mut self, window: &Window, display: &Output) -> Vec<Window> {
        let tied = self.tied_to(window);
        let to = self.current_on(display);
        let mut moved = false;
        for mate in &tied {
            piece(mate).display.replace(Some(display.clone()));
            let Some(from) = self.entry_holding(mate).filter(|from| *from != to) else {
                continue;
            };
            let [source, target] = self.desktops.get_disjoint_mut([from, to]).unwrap();
            move_window(mate, source, target);
            moved = true;
        }
        if moved {
            self.toplevels_changed = true;
            self.focus_window(window, SERIAL_COUNTER.next_serial());
        }
        tied
    }

    pub(super) fn set_down(&mut self, window: &Window, display: &Output) {
        let space = self.desktops[self.current_on(display)].id();
        let tied = self.bring_tied(window, display);
        let floated = floats(window);
        if floated && seated_in(window, space, display).is_some() {
            return;
        }
        let tiled = !floated && piece(window).seat.borrow().is_some();
        let group = self.mosaic.new_group();
        for (order, mate) in tied.iter().enumerate() {
            self.take_seat(mate, space, display);
            set_group(mate, group);
            set_order(mate, order);
        }
        piece(window).arranged.set(tiled);
    }

    pub(super) fn join(&mut self, window: &Window, other: &Window, at: usize) {
        let display = self.window_output(other);
        let space = self.desktops[self.current_on(&display)].id();
        let tied = self.tied_to(other);
        let joining = self.bring_tied(window, &display);
        for mate in &joining {
            if piece(mate).floats.replace(false) {
                self.stop_floating(mate, &display);
            }
            self.take_seat(mate, space, &display);
        }
        let group = group_of(other).filter(|_| floats(other));
        let desktop = &self.desktops[self.current_on(&display)];
        let in_row = |window: &&Window| {
            seated_in(window, space, &display).is_some()
                && !joining.contains(window)
                && (group.is_none() || group_of(window) == group)
        };
        let mut row: Vec<Window> = desktop.elements().filter(in_row).cloned().collect();
        row.sort_by_key(order);
        let next = tied.get(at).or(tied.last());
        let place = row.iter().position(|window| Some(window) == next);
        let place = place.map_or(row.len(), |place| place + usize::from(at >= tied.len()));
        let first = usize::from(group.is_none() && self.mosaic.settings.main_beside_tabs);
        let place = place.max(first).min(row.len());
        row.splice(place..place, joining);
        for (order, window) in row.iter().enumerate() {
            set_order(window, order);
            if let Some(group) = group {
                set_group(window, group);
            }
        }
        self.mosaic.stale = true;
    }

    pub fn point_at_tab(&mut self, under: Option<&(Window, Part)>) {
        let at = under.and_then(|(window, part)| {
            let (index, pointed) = match part {
                Part::Tab(index) => (*index, Pointed::Tab),
                Part::CloseTab(index) => (*index, Pointed::Close),
                _ => return None,
            };
            Some((tabs(window)?.list.get(index)?.clone(), pointed))
        });
        let before = self.mosaic.pointed.take();
        let same = |tab: &Rc<Tab>| {
            before
                .as_ref()
                .is_some_and(|before| Rc::ptr_eq(tab, before))
        };
        let stays = at.as_ref().is_some_and(|(tab, _)| same(tab));
        if let Some(before) = before.as_ref().filter(|_| !stays) {
            self.needs_redraw |= before.pointed.replace(Pointed::Away) != Pointed::Away;
        }
        let Some((tab, pointed)) = at else {
            return;
        };
        let held = tab.pointed.get() == Pointed::Pressed && pointed == Pointed::Close;
        if !held {
            self.needs_redraw |= tab.pointed.replace(pointed) != pointed;
        }
        self.mosaic.pointed = Some(tab);
    }

    pub fn press_tab_close(&mut self, window: &Window, index: usize) {
        let Some(tab) = tabs(window).and_then(|tabs| tabs.list.get(index).cloned()) else {
            return;
        };
        let pressed = self.window_for_surface(&tab.surface);
        if pressed.is_some_and(|window| !window.close_blocked().get()) {
            tab.pointed.set(Pointed::Pressed);
            self.mosaic.pointed = Some(tab);
            self.needs_redraw = true;
        }
    }

    pub fn release_tab_close(&mut self) {
        let pointed = self.mosaic.pointed.as_ref();
        let Some(tab) = pointed.filter(|tab| tab.pointed.get() == Pointed::Pressed) else {
            return;
        };
        tab.pointed.set(Pointed::Close);
        if let Some(window) = self.window_for_surface(&tab.surface).cloned() {
            self.close_window(&window);
        }
        self.needs_redraw = true;
    }
}
