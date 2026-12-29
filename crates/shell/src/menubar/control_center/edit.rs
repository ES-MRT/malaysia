use bk::animation::{use_animated, use_animated_opacity};
use bk::gesture::{DragGesture, DragValue};
use bk::interaction::use_interaction;
use bk::menu::{CheckState, MenuItem, pop_up};
use bk::modifiers::ViewModifiers;
use bk::platform::PopupHandle;
use bk::styles::{Animation, ShadowStyle};
use bk::symbol::Symbol;
use bk::theme::{color, resolved};
use config::{ControlCenter as ControlCenterLayout, MenuBar, Module, ModuleSize, Shown};
use ctdesign::{CAPTION, Rgba, SHADOW, SHADOW_DARK};
use design::{
    CONTROL_CENTER_BADGE, CONTROL_CENTER_BADGE_FILL, CONTROL_CENTER_BADGE_INK,
    CONTROL_CENTER_BADGE_OFFSET, CONTROL_CENTER_LIFT_SCALE, CONTROL_CENTER_MODULE,
    CONTROL_CENTER_MODULE_DARK, CONTROL_CENTER_MODULE_LIGHT, CONTROL_CENTER_PADDING,
    CONTROL_CENTER_REFLOW_MS, CONTROL_CENTER_SLIDER_RADIUS,
};
use freya_core::prelude::*;
use services::backlight::Backlight;
use torin::prelude::{Area, Point2D, Position, Size, Size2D};

use super::super::status::Glyph;
use super::catalog::Control;
use super::expanded::Expanded;
use super::grid::{self, COLUMNS, Cell, FARTHEST_ROW, SPARE_ROWS};
use super::tiles::Tile;
use super::{Feeds, Glasses, OnGlass, Placed, grid_height, pitch, scheme, span, well};
use crate::localize::tr;

type Item = (Control, ModuleSize, Option<Cell>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Held {
    Module(Control),
    New(Control),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Drag {
    held: Held,
    at: (f32, f32),
    grab: (f32, f32),
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Edit {
    pub(super) layout: State<ControlCenterLayout>,
    pub(super) editing: State<bool>,
    page: usize,
    drag: State<Option<Drag>>,
    grid: State<Area>,
    pointer: State<(f32, f32)>,
    pressed: State<(f32, f32)>,
}

pub(super) fn use_edit(
    layout: State<ControlCenterLayout>,
    editing: State<bool>,
    page: usize,
) -> Edit {
    Edit {
        layout,
        editing,
        page,
        drag: use_state(|| None),
        grid: use_state(Area::default),
        pointer: use_state(|| (0.0, 0.0)),
        pressed: use_state(|| (0.0, 0.0)),
    }
}

pub(super) fn panel_height(rows: usize) -> f32 {
    2.0 * CONTROL_CENTER_PADDING + grid_height(rows + SPARE_ROWS)
}

pub(super) fn reflow() -> Animation {
    Animation::Spring {
        duration_ms: CONTROL_CENTER_REFLOW_MS,
        bounce: 0.0,
    }
}

fn fade() -> Animation {
    Animation::Ease {
        duration_ms: CONTROL_CENTER_REFLOW_MS,
    }
}

impl Edit {
    fn items(&self) -> Vec<Item> {
        placed_items(self.layout.peek().page(self.page))
    }

    fn store(mut self, items: Vec<Item>) {
        let cells = packed(&items);
        let modules: Vec<Module> = items
            .into_iter()
            .zip(cells)
            .map(|((control, size, _), cell)| Module {
                control: control.entry().id.to_owned(),
                size,
                cell: Some(cell),
            })
            .collect();
        let mut layout = self.layout.peek().clone();
        if let Err(error) = layout.store_page(self.page, modules) {
            eprintln!("the Control Center layout was not saved: {error}");
        }
        self.layout.set(layout);
    }

    fn nudge(self, control: Control, by: (isize, isize)) {
        if let Some(items) = nudged(&self.items(), control, by) {
            self.store(items);
        }
    }

    pub(super) fn add(self, control: Control) {
        if let Some(items) = added(&self.items(), control) {
            self.store(items);
        }
    }

    fn remove(self, control: Control) {
        let mut items = self.items();
        items.retain(|(placed, ..)| *placed != control);
        self.store(items);
    }

    fn resize(self, control: Control, size: ModuleSize) {
        let mut items = self.items();
        if let Some(from) = items.iter().position(|(placed, ..)| *placed == control) {
            let item = items.remove(from);
            items.insert(0, (control, size, item.2));
        }
        self.store(items);
    }

    pub(super) fn hold(mut self, held: Held, grab: (f32, f32)) {
        let at = *self.pointer.peek();
        let drag = match *self.drag.peek() {
            Some(drag) if drag.held == held => Drag { at, ..drag },
            _ => Drag { held, at, grab },
        };
        self.drag.set(Some(drag));
    }

    pub(super) fn grab_from(self, frame: Area) -> (f32, f32) {
        let (x, y) = *self.pressed.peek();
        (x - frame.min_x(), y - frame.min_y())
    }

    pub(super) fn press(mut self, event: Event<PointerEventData>) {
        let at = event.global_location();
        self.pressed.set((at.x as f32, at.y as f32));
    }

    pub(super) fn drop(mut self) {
        let drag = *self.drag.peek();
        self.drag.set(None);
        if let Some((items, _)) =
            drag.and_then(|drag| preview(&self.items(), drag, *self.grid.peek()))
        {
            self.store(items);
        }
    }

    pub(super) fn leave(mut self) {
        self.drag.set(None);
        self.editing.set(false);
        if self.page > 0 && self.items().is_empty() {
            PopupHandle::get().close();
        }
    }
}

fn added(items: &[Item], control: Control) -> Option<Vec<Item>> {
    if items.iter().any(|(placed, ..)| *placed == control) {
        return None;
    }
    let mut items = items.to_vec();
    items.push((control, control.entry().sizes[0], None));
    Some(items)
}

fn nudged(items: &[Item], control: Control, (columns, rows): (isize, isize)) -> Option<Vec<Item>> {
    let from = items.iter().position(|(placed, ..)| *placed == control)?;
    let (column, row) = packed(items)[from];
    let mut items = items.to_vec();
    let (_, size, _) = items.remove(from);
    let column = column
        .saturating_add_signed(columns)
        .min(COLUMNS - size.cells().0);
    let row = row.saturating_add_signed(rows).min(FARTHEST_ROW);
    items.insert(0, (control, size, Some((column, row))));
    Some(items)
}

fn placed_items(page: &[Module]) -> Vec<Item> {
    let placed = Placed::of(page);
    placed
        .modules
        .into_iter()
        .zip(placed.cells)
        .map(|((control, size), cell)| (control, size, Some(cell)))
        .collect()
}

fn packed(items: &[Item]) -> Vec<Cell> {
    let spans: Vec<Cell> = items.iter().map(|(_, size, _)| size.cells()).collect();
    let wanted: Vec<Option<Cell>> = items.iter().map(|&(.., cell)| cell).collect();
    grid::pack(&spans, &wanted)
}

fn preview(items: &[Item], drag: Drag, grid: Area) -> Option<(Vec<Item>, Option<Control>)> {
    let (x, y) = lifted_at(drag, grid);
    let cell = |size: ModuleSize| -> Cell {
        let column = (x / pitch(1)).round().max(0.0) as usize;
        let row = (y / pitch(1)).round().max(0.0) as usize;
        (column.min(COLUMNS - size.cells().0), row)
    };
    let mut items = items.to_vec();
    match drag.held {
        Held::Module(control) => {
            let from = items.iter().position(|(placed, ..)| *placed == control)?;
            let (_, size, _) = items.remove(from);
            items.insert(0, (control, size, Some(cell(size))));
            Some((items, Some(control)))
        }
        Held::New(control) => {
            if !grid.contains(Point2D::new(drag.at.0, drag.at.1))
                || items.iter().any(|(placed, ..)| *placed == control)
            {
                return None;
            }
            let size = control.entry().sizes[0];
            items.insert(0, (control, size, Some(cell(size))));
            Some((items, Some(control)))
        }
    }
}

fn grabbed(items: &[Item], (x, y): (f32, f32)) -> Option<(Held, (f32, f32))> {
    items
        .iter()
        .zip(packed(items))
        .find_map(|(&(control, size, _), (column, row))| {
            let (left, top) = (pitch(column), pitch(row));
            let (columns, rows) = size.cells();
            let (right, bottom) = (left + span(columns as f32), top + span(rows as f32));
            if !((left..right).contains(&x) && (top..bottom).contains(&y)) {
                return None;
            }
            Some((Held::Module(control), (x - left, y - top)))
        })
}

fn lifted_at(drag: Drag, grid: Area) -> (f32, f32) {
    (
        drag.at.0 - grid.min_x() - drag.grab.0,
        drag.at.1 - grid.min_y() - drag.grab.1,
    )
}

fn menu_bar_shown(control: Control, bar: &MenuBar) -> Option<bool> {
    Some(match control {
        Control::Wifi => bar.wifi,
        Control::Bluetooth => bar.bluetooth,
        Control::Battery => bar.battery,
        Control::Focus => bar.focus == Shown::Always,
        Control::Display => bar.display == Shown::Always,
        Control::Sound => bar.sound == Shown::Always,
        Control::NowPlaying => bar.now_playing == Shown::Always,
        Control::Timer => bar.timer == Shown::Always,
        Control::KeyboardBrightness => bar.keyboard_brightness,
        Control::FastUserSwitching => bar.fast_user_switching,
        Control::Vpn => bar.vpn,
        _ => return None,
    })
}

fn show_in_menu_bar(control: Control, shown: bool) {
    let key = control.entry().id;
    let stored = match control {
        Control::Focus
        | Control::Display
        | Control::Sound
        | Control::NowPlaying
        | Control::Timer => {
            let shown = match shown {
                true => Shown::Always,
                false => Shown::WhenActive,
            };
            config::store("menubar", key, shown.key())
        }
        _ => config::store("menubar", key, shown),
    };
    if let Err(error) = stored {
        eprintln!("the menu bar setting was not saved: {error}");
    }
}

fn size_title(size: ModuleSize) -> &'static str {
    match size {
        ModuleSize::Small => tr!("cc-size-small"),
        ModuleSize::Medium => tr!("cc-size-medium"),
        ModuleSize::Large => tr!("cc-size-large"),
        ModuleSize::Wide => tr!("cc-size-wide"),
    }
}

fn context_menu(edit: Edit, control: Control, at: (f32, f32)) {
    let Some((_, current, _)) = edit
        .items()
        .into_iter()
        .find(|(placed, ..)| *placed == control)
    else {
        return;
    };
    let mut sizes = control.entry().sizes.to_vec();
    sizes.sort_by_key(|size| size.cells().0 * size.cells().1);
    let mut items: Vec<MenuItem> = sizes
        .iter()
        .map(|&size| {
            MenuItem::action(format!("{size:?}"), size_title(size))
                .with_check(CheckState::Checkbox(size == current))
        })
        .collect();
    items.push(MenuItem::Separator);
    let shown = menu_bar_shown(control, &MenuBar::load());
    if let Some(shown) = shown {
        items.push(MenuItem::action(
            "menu-bar",
            match shown {
                true => tr!("cc-remove-from-menu-bar"),
                false => tr!("cc-add-to-menu-bar"),
            },
        ));
    }
    items.push(MenuItem::action("remove", tr!("cc-remove")));
    let pointer = Area::new(Point2D::new(at.0, at.1), Size2D::new(1.0, 1.0));
    pop_up(items, pointer, move |id: String| match id.as_str() {
        "menu-bar" => show_in_menu_bar(control, !shown.unwrap_or(true)),
        "remove" => edit.remove(control),
        id => {
            if let Some(&size) = sizes.iter().find(|size| format!("{size:?}") == id) {
                edit.resize(control, size);
            }
        }
    });
}

pub(crate) fn badge(fill: Rgba, symbol: Symbol) -> Rect {
    inked_badge(fill, CONTROL_CENTER_BADGE_INK, symbol)
}

pub(crate) fn inked_badge(fill: Rgba, ink: Rgba, symbol: Symbol) -> Rect {
    let [x, y] = CONTROL_CENTER_BADGE_OFFSET;
    rect()
        .position(
            Position::new_absolute()
                .left(x - CONTROL_CENTER_BADGE / 2.0)
                .top(y - CONTROL_CENTER_BADGE / 2.0),
        )
        .width(Size::px(CONTROL_CENTER_BADGE))
        .height(Size::px(CONTROL_CENTER_BADGE))
        .corner_radius(CONTROL_CENTER_BADGE / 2.0)
        .background(color(fill))
        .center()
        .a11y_role(AccessibilityRole::Button)
        .child(Glyph::Symbol(symbol).image(ink, CAPTION))
}

fn lift() -> Vec<ShadowStyle> {
    let shadow = match resolved().scheme.is_dark() {
        true => SHADOW_DARK,
        false => SHADOW,
    };
    vec![shadow.ambient.into(), shadow.contact.into()]
}

#[derive(PartialEq)]
pub(super) struct Grid {
    pub(super) edit: Edit,
    pub(super) feeds: Feeds,
    pub(super) backlight: Option<Backlight>,
    pub(super) expanded: Expanded,
}

impl Component for Grid {
    fn render(&self) -> impl IntoElement {
        let edit = self.edit;
        let editing = *edit.editing.read();
        let items = placed_items(edit.layout.read().page(edit.page));
        let drag = *edit.drag.read();
        let area = *edit.grid.read();
        let floating = match drag {
            Some(Drag {
                held: Held::New(control),
                ..
            }) if !items.iter().any(|(placed, ..)| *placed == control) => Some(control),
            _ => None,
        };
        let (shown, lifted) = drag
            .and_then(|drag| preview(&items, drag, area))
            .unwrap_or((items, None));
        let spans: Vec<Cell> = shown.iter().map(|(_, size, _)| size.cells()).collect();
        let cells = packed(&shown);
        let rows = grid::rows(&spans, &cells);
        let faded = use_animated_opacity(f32::from(u8::from(editing)), fade());
        let placeholder_fill = well()
            .unwrap_or_else(|| scheme(CONTROL_CENTER_MODULE_LIGHT, CONTROL_CENTER_MODULE_DARK));
        let placeholders = grid::free(&spans, &cells, rows + SPARE_ROWS)
            .into_iter()
            .filter(|_| faded > 0.0)
            .map(|(column, row)| {
                rect()
                    .position(Position::new_absolute().left(pitch(column)).top(pitch(row)))
                    .width(Size::px(CONTROL_CENTER_MODULE))
                    .height(Size::px(CONTROL_CENTER_MODULE))
                    .corner_radius(CONTROL_CENTER_MODULE / 2.0)
                    .background(color(placeholder_fill))
                    .opacity(faded)
                    .into_element()
            });
        let lifted_at = drag.map_or((0.0, 0.0), |drag| lifted_at(drag, area));
        let slot = |control: Control, size: ModuleSize, at: Option<Cell>| {
            let is_lifted = at.is_none();
            let (left, top) = at.map_or(lifted_at, |(column, row)| (pitch(column), pitch(row)));
            Slot {
                left,
                top,
                lifted: is_lifted,
                editing,
                edit,
                tile: Tile {
                    control,
                    size,
                    feeds: self.feeds,
                    backlight: self.backlight.clone(),
                    expand: (!editing)
                        .then(|| self.expanded.opener(control, size))
                        .flatten(),
                    live: !editing,
                },
            }
            .into_element()
        };
        let slots: Vec<Element> = shown
            .iter()
            .zip(&cells)
            .map(|(&(control, size, _), &cell)| {
                slot(control, size, (lifted != Some(control)).then_some(cell))
            })
            .chain(
                floating
                    .filter(|_| lifted.is_none())
                    .map(|control| slot(control, control.entry().sizes[0], None)),
            )
            .collect();
        let (mut grid, mut pointer) = (edit.grid, edit.pointer);
        let shown_rows = match editing {
            true => rows + SPARE_ROWS,
            false => rows,
        };
        let drag = DragGesture::new()
            .on_changed(move |_: DragValue| {
                let held = match *edit.drag.peek() {
                    Some(drag) => Some((drag.held, drag.grab)),
                    None if *edit.editing.peek() => {
                        grabbed(&edit.items(), edit.grab_from(*edit.grid.peek()))
                    }
                    None => None,
                };
                if let Some((held, grab)) = held {
                    edit.hold(held, grab);
                }
            })
            .on_ended(move |_| edit.drop());
        rect()
            .width(Size::fill())
            .on_global_pointer_move(move |event: Event<PointerEventData>| {
                let at = event.global_location();
                pointer.set((at.x as f32, at.y as f32));
            })
            .on_pointer_down(move |event| edit.press(event))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(grid_height(shown_rows)))
                    .on_sized(move |event: Event<SizedEventData>| grid.set_if_modified(event.area))
                    .gesture(drag)
                    .children(placeholders)
                    .children(slots),
            )
    }
}

#[derive(PartialEq)]
struct Slot {
    left: f32,
    top: f32,
    lifted: bool,
    editing: bool,
    edit: Edit,
    tile: Tile,
}

impl Component for Slot {
    fn render_key(&self) -> DiffKey {
        DiffKey::U64(self.tile.control as u64)
    }

    fn render(&self) -> impl IntoElement {
        let motion = match self.lifted {
            true => Animation::None,
            false => reflow(),
        };
        let (columns, rows) = self.tile.size.cells();
        let left = use_animated(self.left, motion);
        let top = use_animated(self.top, motion);
        let width = use_animated(span(columns as f32), reflow());
        let height = use_animated(span(rows as f32), reflow());
        let badges = use_animated_opacity(f32::from(u8::from(self.editing)), fade());
        let glasses = use_consume::<Glasses>();
        let key = self.tile.control as u64;
        use_provide_context(|| OnGlass);
        use_drop(move || glasses.place(key, None));
        let interaction = use_interaction();
        let (edit, control, size) = (self.edit, self.tile.control, self.tile.size);
        let row = (self.top / pitch(1)).round() as u64 + 1;
        let column = (self.left / pitch(1)).round() as u64 + 1;
        let place = tr!(
            "cc-module-place",
            control = control.title(),
            size = size_title(size),
            row = row,
            column = column
        );
        let menu_at = move || {
            let grid = *edit.grid.peek();
            (
                grid.min_x() + left + width / 2.0,
                grid.min_y() + top + height / 2.0,
            )
        };
        let keys = move |event: Event<KeyboardEventData>| match &event.key {
            Key::Named(NamedKey::ArrowLeft) => edit.nudge(control, (-1, 0)),
            Key::Named(NamedKey::ArrowRight) => edit.nudge(control, (1, 0)),
            Key::Named(NamedKey::ArrowUp) => edit.nudge(control, (0, -1)),
            Key::Named(NamedKey::ArrowDown) => edit.nudge(control, (0, 1)),
            Key::Named(NamedKey::Delete | NamedKey::Backspace) => edit.remove(control),
            Key::Named(NamedKey::ContextMenu) => context_menu(edit, control, menu_at()),
            Key::Character(typed) if typed == " " => context_menu(edit, control, menu_at()),
            _ => {}
        };
        let radius = match self.tile.size {
            ModuleSize::Wide => CONTROL_CENTER_SLIDER_RADIUS,
            _ => CONTROL_CENTER_MODULE / 2.0,
        };
        let overlay = rect()
            .position(Position::new_absolute().left(0.0).top(0.0))
            .width(Size::px(width))
            .height(Size::px(height))
            .layer(8)
            .child(
                badge(CONTROL_CENTER_BADGE_FILL, Symbol::Minus)
                    .opacity(badges)
                    .a11y_alt(tr!("cc-remove"))
                    .on_press(move |_| edit.remove(control)),
            );
        let slot = rect()
            .position(Position::new_absolute().left(left).top(top))
            .width(Size::px(width))
            .height(Size::px(height))
            .corner_radius(radius)
            .on_sized(glasses.measure(key))
            .on_secondary_down(move |event: Event<PressEventData>| {
                if let PressEventData::Mouse(mouse) = event.data() {
                    let at = mouse.global_location;
                    context_menu(edit, control, (at.x as f32, at.y as f32));
                }
            })
            .maybe(self.editing, |slot| {
                interaction
                    .attach(slot, true)
                    .a11y_role(AccessibilityRole::Button)
                    .a11y_alt(place)
                    .a11y_builder(|node| node.add_action(AccessibilityAction::Click))
                    .on_accessibility_action(move |event: Event<AccessibilityActionEventData>| {
                        if event.action == AccessibilityAction::Click {
                            context_menu(edit, control, menu_at())
                        }
                    })
                    .on_key_down(keys)
            })
            .maybe(self.lifted, |slot| {
                slot.layer(Layer::Overlay)
                    .scale(CONTROL_CENTER_LIFT_SCALE)
                    .shadows(lift())
            })
            .child(
                rect()
                    .width(Size::px(width))
                    .height(Size::px(height))
                    .interactive(!self.editing)
                    .child(self.tile.clone()),
            )
            .maybe_child((badges > 0.0).then_some(overlay));
        interaction.focus_ring(slot, radius)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_added_control_goes_last_so_it_packs_into_the_first_hole_and_a_present_one_is_ignored() {
        let items = [
            (Control::DarkMode, ModuleSize::Small, Some((0, 0))),
            (Control::Sound, ModuleSize::Wide, Some((0, 1))),
        ];
        assert_eq!(added(&items, Control::DarkMode), None);
        let items = added(&items, Control::Camera).unwrap();
        assert_eq!(packed(&items)[2], (1, 0));
    }

    #[test]
    fn a_held_module_takes_the_cell_it_hovers_and_a_gallery_control_dropped_outside_is_cancelled() {
        let items = [
            (Control::DarkMode, ModuleSize::Small, Some((0, 0))),
            (Control::Camera, ModuleSize::Small, Some((1, 0))),
            (Control::Wifi, ModuleSize::Medium, Some((2, 0))),
        ];
        let grid = Area::new(Point2D::new(100.0, 50.0), Size2D::new(292.0, 140.0));
        let hold = |held, at: (f32, f32)| Drag {
            held,
            at,
            grab: (0.0, 0.0),
        };
        let (moved, lifted) = preview(
            &items,
            hold(Held::Module(Control::Wifi), (100.0, 50.0)),
            grid,
        )
        .unwrap();
        assert_eq!(moved[0].0, Control::Wifi);
        assert_eq!(packed(&moved), [(0, 0), (2, 0), (3, 0)]);
        assert_eq!(lifted, Some(Control::Wifi));
        assert_eq!(
            preview(&items, hold(Held::New(Control::Home), (20.0, 60.0)), grid),
            None
        );
        let (inserted, _) =
            preview(&items, hold(Held::New(Control::Home), (176.0, 50.0)), grid).unwrap();
        assert_eq!(inserted[0].0, Control::Home);
        assert_eq!(packed(&inserted), [(1, 0), (0, 0), (2, 0), (0, 1)]);
    }

    #[test]
    fn an_arrow_moves_a_module_one_cell_within_the_grid_and_the_modules_it_displaces_move_on() {
        let items = [
            (Control::DarkMode, ModuleSize::Small, Some((0, 0))),
            (Control::Camera, ModuleSize::Small, Some((1, 0))),
            (Control::Wifi, ModuleSize::Medium, Some((2, 0))),
        ];
        let moved = nudged(&items, Control::DarkMode, (1, 0)).unwrap();
        assert_eq!(moved[0].0, Control::DarkMode);
        assert_eq!(packed(&moved), [(1, 0), (2, 0), (0, 1)]);
        let kept = nudged(&items, Control::Wifi, (1, -1)).unwrap();
        assert_eq!(packed(&kept), [(2, 0), (0, 0), (1, 0)]);
        let lowered = nudged(&items, Control::Camera, (0, 1)).unwrap();
        assert_eq!(packed(&lowered), [(1, 1), (0, 0), (2, 0)]);
        assert_eq!(nudged(&items, Control::Home, (1, 0)), None);
    }

    #[test]
    fn a_press_grabs_the_module_under_it_and_a_press_between_modules_grabs_nothing() {
        let items = [
            (Control::DarkMode, ModuleSize::Small, None),
            (Control::Wifi, ModuleSize::Medium, None),
        ];
        assert_eq!(
            grabbed(&items, (80.0, 10.0)),
            Some((Held::Module(Control::Wifi), (4.0, 10.0)))
        );
        assert_eq!(grabbed(&items, (70.0, 30.0)), None);
    }
}
