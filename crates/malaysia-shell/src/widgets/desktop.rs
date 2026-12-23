use std::cell::{Cell, OnceCell};
use std::rc::Rc;
use std::sync::{LazyLock, Mutex, Once};

use bk::animation::use_animated;
use bk::extension::connection;
use bk::gesture::{DragGesture, DragValue, Point};
use bk::interaction::use_interaction;
use bk::menu::{CheckState, MenuItem, pop_up_tracking};
use bk::modifiers::ViewModifiers;
use bk::platform::RunError;
use bk::prelude::Palette;
use bk::style::continuous_corner;
use bk::styles::Animation;
use bk::symbol::Symbol;
use bk::theme::{color, resolved};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_util::StreamExt;
use malaysia_config::{DimWidgets, Widget, WidgetKind, WidgetSize, Widgets, display_identity};
use malaysia_design::{
    CONTROL_CENTER_BADGE_FILL, CONTROL_CENTER_REFLOW_MS, WIDGET_GAP, WIDGET_OUTLINE, WIDGET_RADIUS,
};
use torin::prelude::{Area, Point2D, Position, Size, Size2D};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer as Shelf;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use super::gallery::Gallery;
use super::place::{laid_out, nudged, settled};
use super::{WidgetView, keeps_one_color, points, size_title, title};
use crate::layer::{self, Strip, StripHandle};
use crate::localize::tr;
use crate::menubar::control_center::badge;
use crate::toplevels::Toplevel;

const DOMAIN: &str = "widgets";
const BADGE_LAYER: i16 = 8;
pub(super) const GALLERY_LAYER: i16 = 2 * BADGE_LAYER;
const NAME: &str = "org.malaysia.Widgets";
const PATH: &str = "/org/malaysia/Widgets";

static EDITORS: Mutex<Vec<UnboundedSender<()>>> = Mutex::new(Vec::new());

struct Service;

#[zbus::interface(name = "org.malaysia.Widgets")]
impl Service {
    fn edit(&self) {
        EDITORS
            .lock()
            .unwrap()
            .retain(|editor| editor.unbounded_send(()).is_ok());
    }
}

async fn serve() -> zbus::Result<()> {
    let connection = connection().await?;
    connection.object_server().at(PATH, Service).await?;
    connection.request_name(NAME).await?;
    std::future::pending().await
}

pub fn edit() -> zbus::Result<()> {
    async_io::block_on(async {
        connection()
            .await?
            .call_method(Some(NAME), PATH, Some(NAME), "Edit", &())
            .await
            .map(drop)
    })
}

fn edit_requests() -> UnboundedReceiver<()> {
    static SERVED: Once = Once::new();
    let (editor, requests) = unbounded();
    EDITORS.lock().unwrap().push(editor);
    SERVED.call_once(|| {
        std::thread::spawn(|| {
            if let Err(error) = async_io::block_on(serve()) {
                eprintln!("the widgets cannot be edited by other programs: {error}");
            }
        });
    });
    requests
}

pub fn run() -> Result<(), RunError> {
    let strip = Strip {
        namespace: "widgets",
        layer: Shelf::Bottom,
        anchor: Anchor::Top | Anchor::Left,
        size: (1, 1),
        exclusive_zone: 0,
        keyboard: KeyboardInteractivity::None,
        plate: None,
        glass: true,
    };
    let shared = OnceCell::new();
    layer::run_on_every_output(strip, move |followed, strip| {
        let (widgets, editing) = *shared.get_or_init(|| {
            (
                State::create_global(Widgets::load()),
                State::create_global(false),
            )
        });
        AppComponent::new(Desktop {
            widgets,
            editing,
            toplevels: followed.toplevels,
            strip,
        })
    })
}

#[derive(Clone, Copy, PartialEq)]
struct Drag {
    index: Option<usize>,
    from: Point,
    widget: Widget,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Edit {
    widgets: State<Widgets>,
    editing: State<bool>,
    display: State<String>,
    screen: State<Size2D>,
    drag: State<Option<Drag>>,
}

fn area_of(widget: &Widget) -> Area {
    Area::new(Point2D::from(widget.at), points(widget.size))
}

fn moved_to(place: Area, widget: &Widget) -> Widget {
    Widget {
        at: (place.min_x(), place.min_y()),
        ..*widget
    }
}

fn offered(kind: WidgetKind) -> bool {
    static HAS_BATTERY: LazyLock<bool> = LazyLock::new(cursetools::power::has_battery);
    kind != WidgetKind::Battery || *HAS_BATTERY
}

pub(super) fn offers() -> impl Iterator<Item = (WidgetKind, WidgetSize)> {
    WidgetKind::ALL
        .into_iter()
        .filter(|kind| offered(*kind))
        .flat_map(|kind| kind.sizes().iter().map(move |size| (kind, *size)))
}

impl Edit {
    fn list(self) -> Vec<Widget> {
        let widgets = self.widgets.peek();
        widgets
            .displays
            .get(&*self.display.peek())
            .cloned()
            .unwrap_or_default()
    }

    fn shown(self) -> Vec<(usize, Widget)> {
        let (indexes, widgets): (Vec<usize>, Vec<Widget>) = self
            .list()
            .into_iter()
            .enumerate()
            .filter(|(_, widget)| offered(widget.kind))
            .unzip();
        let areas = laid_out(widgets.iter().map(area_of), *self.screen.peek());
        let placed = widgets
            .iter()
            .zip(areas)
            .map(|(widget, area)| moved_to(area, widget));
        indexes.into_iter().zip(placed).collect()
    }

    fn others(self, index: Option<usize>) -> Vec<Area> {
        self.shown()
            .iter()
            .filter(|(other, _)| Some(*other) != index)
            .map(|(_, other)| area_of(other))
            .collect()
    }

    fn settle(self, index: Option<usize>, widget: &Widget) -> Option<Widget> {
        let others = self.others(index);
        let place = settled(area_of(widget), &others, *self.screen.peek())?;
        Some(moved_to(place, widget))
    }

    fn nudge(self, index: usize, widget: &Widget, toward: (f32, f32)) {
        let others = self.others(Some(index));
        if let Some(place) = nudged(area_of(widget), &others, toward, *self.screen.peek()) {
            self.keep(Some(index), moved_to(place, widget));
        }
    }

    fn store(mut self, list: Vec<Widget>) {
        let display = self.display.peek().clone();
        if let Err(error) = Widgets::store_display(&display, &list) {
            eprintln!("the desktop's widgets were not saved: {error}");
        }
        self.widgets.write().displays.insert(display, list);
    }

    fn put(self, index: Option<usize>, widget: Widget) {
        if let Some(widget) = self.settle(index, &widget) {
            self.keep(index, widget);
        }
    }

    fn keep(self, index: Option<usize>, widget: Widget) {
        let mut list = self.list();
        match index {
            Some(index) => match list.get_mut(index) {
                Some(kept) => *kept = widget,
                None => return,
            },
            None => list.push(widget),
        }
        self.store(list);
    }

    pub(super) fn add(mut self, kind: WidgetKind, size: WidgetSize) {
        self.put(
            None,
            Widget {
                kind,
                size,
                at: (WIDGET_GAP, WIDGET_GAP),
            },
        );
        self.show_on_desktop();
    }

    fn show_on_desktop(&mut self) {
        if self.widgets.peek().on_desktop {
            return;
        }
        if let Err(error) = malaysia_config::store(DOMAIN, "on-desktop", true) {
            eprintln!("the widgets setting was not saved: {error}");
        }
        self.widgets.write().on_desktop = true;
    }

    fn remove(self, index: usize) {
        let mut list = self.list();
        if index < list.len() {
            list.remove(index);
            self.store(list);
        }
    }

    pub(super) fn hold(mut self, index: Option<usize>, widget: Widget, by: Point) {
        let from = self.drag.peek().map_or(widget.at, |drag| drag.from);
        self.drag.set(Some(Drag {
            index,
            from,
            widget: Widget {
                at: (from.0 + by.0, from.1 + by.1),
                ..widget
            },
        }));
    }

    pub(super) fn drop(mut self) {
        let drag = *self.drag.peek();
        self.drag.set(None);
        if let Some(drag) = drag {
            self.put(drag.index, drag.widget);
            self.show_on_desktop();
        }
    }

    pub(super) fn leave(mut self) {
        if self.drag.peek().is_none() {
            self.editing.set(false);
        }
    }
}

fn context_menu(mut edit: Edit, index: usize, widget: Widget, at: Point) {
    let mut items: Vec<MenuItem> = widget
        .kind
        .sizes()
        .iter()
        .map(|&size| {
            MenuItem::action(format!("{size:?}"), size_title(size))
                .with_check(CheckState::Checkbox(size == widget.size))
        })
        .collect();
    items.push(MenuItem::Separator);
    if !*edit.editing.peek() {
        items.push(MenuItem::action("edit", tr!("widgets-edit")));
    }
    items.push(MenuItem::action("remove", tr!("widgets-remove")));
    let pointer = Area::new(Point2D::from(at), Size2D::new(1.0, 1.0));
    let chosen = move |id: String| match id.as_str() {
        "edit" => edit.editing.set(true),
        "remove" => edit.remove(index),
        id => {
            let sizes = widget.kind.sizes().iter();
            if let Some(&size) = sizes.into_iter().find(|size| format!("{size:?}") == id) {
                edit.put(Some(index), Widget { size, ..widget });
            }
        }
    };
    pop_up_tracking(items, pointer, chosen, move || {
        let mut drag = edit.drag;
        drag.set(None);
    });
}

fn edges(area: Area) -> [i32; 4] {
    [area.min_x(), area.min_y(), area.width(), area.height()].map(|edge| edge.round() as i32)
}

fn show(strip: &StripHandle, full: bool, editing: bool, was_editing: bool) {
    strip.move_to(match editing {
        true => Shelf::Overlay,
        false => Shelf::Bottom,
    });
    if let Some(expansion) = strip.expansion.as_ref().filter(|_| editing != was_editing) {
        expansion.edit_controls(u32::from(editing));
    }
    let (anchor, size) = match full {
        true => (Anchor::all(), (0, 0)),
        false => (Anchor::Top | Anchor::Left, (1, 1)),
    };
    strip.place(anchor, size, (0, Anchor::empty()));
    strip.take_keys(editing);
}

#[derive(PartialEq)]
struct Desktop {
    widgets: State<Widgets>,
    editing: State<bool>,
    toplevels: State<Vec<Toplevel>>,
    strip: StripHandle,
}

impl App for Desktop {
    fn render(&self) -> impl IntoElement {
        let edit = Edit {
            widgets: self.widgets,
            editing: self.editing,
            display: use_state(|| display_identity(&self.strip.display)),
            screen: use_state(Size2D::default),
            drag: use_state(|| None),
        };
        let (mut widgets, mut editing) = (self.widgets, self.editing);
        use_hook(|| {
            spawn(async move {
                let mut changes = crate::domain_changes(DOMAIN);
                while changes.next().await.is_some() {
                    widgets.set_if_modified(Widgets::load());
                }
            });
            spawn(async move {
                let mut requests = edit_requests();
                while requests.next().await.is_some() {
                    editing.set_if_modified(true);
                }
            })
        });
        let toplevels = self.toplevels;
        let window_focused = use_memo(move || toplevels.read().iter().any(|window| window.active));
        let editing = *editing.read();
        let drag = *edit.drag.read();
        let screen = *edit.screen.read();
        let (on_desktop, dim) = {
            let widgets = widgets.read();
            (widgets.on_desktop, widgets.dim)
        };
        let shown = match on_desktop || editing {
            true => edit.shown(),
            false => Vec::new(),
        };
        let dimmed = !editing
            && match dim {
                DimWidgets::Automatically => *window_focused.read(),
                DimWidgets::Always => true,
                DimWidgets::Never => false,
            };
        let dimmed = use_animated(
            f32::from(u8::from(dimmed)),
            Animation::Ease {
                duration_ms: ctdesign::DURATION_BASE,
            },
        );
        let gallery = use_animated(
            f32::from(u8::from(editing && drag.is_none())),
            Animation::Spring {
                duration_ms: CONTROL_CENTER_REFLOW_MS,
                bounce: 0.0,
            },
        );
        let current = resolved();
        let glass =
            !current.reduce_transparency && (dimmed > 0.0 || keeps_one_color(current.icon_style));
        let full = editing || !shown.is_empty();
        let edited = use_hook(|| Rc::new(Cell::new(false)));
        use_side_effect_with_deps(&(full, editing), {
            let strip = self.strip.clone();
            move |(full, editing)| show(&strip, *full, *editing, edited.replace(*editing))
        });
        let ready = full && screen.width > WIDGET_GAP;
        let held = |index: usize| drag.filter(|drag| drag.index == Some(index));
        let placed: Vec<(Option<usize>, Widget)> = shown
            .into_iter()
            .map(|(index, widget)| {
                let widget = held(index).map_or(widget, |drag| drag.widget);
                (Some(index), widget)
            })
            .chain(
                drag.filter(|drag| drag.index.is_none())
                    .map(|drag| (None, drag.widget)),
            )
            .filter(|_| ready)
            .collect();
        let rects: Vec<[i32; 4]> = placed
            .iter()
            .map(|(_, widget)| edges(area_of(widget)))
            .collect();
        use_side_effect_with_deps(&(rects, glass, editing, edges(Area::from(screen))), {
            let strip = self.strip.clone();
            move |(rects, glass, editing, whole)| {
                let shapes: Vec<([i32; 4], u32)> = rects
                    .iter()
                    .filter(|_| *glass)
                    .map(|rect| (*rect, WIDGET_RADIUS as u32))
                    .collect();
                strip.tinted_glass(-1.0, &shapes);
                strip.input(match editing {
                    true => std::slice::from_ref(whole),
                    false => rects,
                });
            }
        });
        let outline = drag
            .and_then(|drag| edit.settle(drag.index, &drag.widget))
            .map(|place| {
                let Size2D { width, height, .. } = points(place.size);
                rect()
                    .position(Position::new_absolute().left(place.at.0).top(place.at.1))
                    .width(Size::px(width))
                    .height(Size::px(height))
                    .corner_radius(continuous_corner(WIDGET_RADIUS))
                    .border(
                        Border::new()
                            .width(WIDGET_OUTLINE)
                            .alignment(BorderAlignment::Inner)
                            .fill(color(Palette::system().on_accent)),
                    )
            });
        let mut measured = edit.screen;
        rect()
            .expanded()
            .on_sized(move |event: Event<SizedEventData>| {
                measured.set_if_modified(event.area.size);
            })
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if editing && event.key == Key::Named(NamedKey::Escape) {
                    edit.leave();
                }
            })
            .maybe_child(editing.then(|| {
                rect()
                    .position(Position::new_absolute().left(0.0).top(0.0))
                    .width(Size::px(screen.width))
                    .height(Size::px(screen.height))
                    .on_pointer_down(move |_| edit.leave())
            }))
            .maybe_child(outline)
            .children(placed.into_iter().map(|(index, widget)| {
                Slot {
                    index,
                    widget,
                    lifted: drag.is_some_and(|drag| drag.index == index),
                    editing,
                    dimmed,
                    edit,
                }
                .into_element()
            }))
            .maybe_child((ready && (editing || gallery > 0.0)).then_some(Gallery {
                edit,
                shown: gallery,
                screen,
            }))
    }
}

#[derive(PartialEq)]
struct Slot {
    index: Option<usize>,
    widget: Widget,
    lifted: bool,
    editing: bool,
    dimmed: f32,
    edit: Edit,
}

impl Component for Slot {
    fn render_key(&self) -> DiffKey {
        DiffKey::U64(self.index.map_or(u64::MAX, |index| index as u64))
    }

    fn render(&self) -> impl IntoElement {
        let (edit, widget) = (self.edit, self.widget);
        let interaction = use_interaction();
        let (left, top) = widget.at;
        let Size2D { width, height, .. } = points(widget.size);
        let slot = rect()
            .position(Position::new_absolute().left(left).top(top))
            .width(Size::px(width))
            .height(Size::px(height))
            .corner_radius(continuous_corner(WIDGET_RADIUS))
            .maybe(self.lifted, |slot| slot.layer(Layer::Overlay));
        let view = WidgetView {
            kind: widget.kind,
            size: widget.size,
            dimmed: self.dimmed,
            plate: None,
            radius: WIDGET_RADIUS,
        };
        let Some(index) = self.index else {
            return slot.child(view);
        };
        let center = (left + width / 2.0, top + height / 2.0);
        let nudge = move |x: f32, y: f32| edit.nudge(index, &widget, (x, y));
        let keys = move |event: Event<KeyboardEventData>| match &event.key {
            Key::Named(NamedKey::ArrowLeft) => nudge(-1.0, 0.0),
            Key::Named(NamedKey::ArrowRight) => nudge(1.0, 0.0),
            Key::Named(NamedKey::ArrowUp) => nudge(0.0, -1.0),
            Key::Named(NamedKey::ArrowDown) => nudge(0.0, 1.0),
            Key::Named(NamedKey::Delete | NamedKey::Backspace) => edit.remove(index),
            Key::Named(NamedKey::ContextMenu) => context_menu(edit, index, widget, center),
            Key::Character(typed) if typed == " " => context_menu(edit, index, widget, center),
            _ => {}
        };
        let drag = DragGesture::new()
            .on_changed(move |value: DragValue| edit.hold(Some(index), widget, value.translation))
            .on_ended(move |_| edit.drop());
        let slot = slot.child(
            rect()
                .on_secondary_down(move |event: Event<PressEventData>| {
                    if let PressEventData::Mouse(mouse) = event.data() {
                        let at = mouse.global_location;
                        context_menu(edit, index, widget, (at.x as f32, at.y as f32));
                    }
                })
                .child(rect().gesture(drag).child(view)),
        );
        if !self.editing {
            return slot;
        }
        let slot = interaction
            .attach(slot, true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(format!(
                "{}, {}",
                title(widget.kind),
                size_title(widget.size)
            ))
            .on_key_down(keys)
            .maybe_child((!self.lifted).then(|| {
                badge(CONTROL_CENTER_BADGE_FILL, Symbol::Minus)
                    .layer(BADGE_LAYER)
                    .a11y_alt(tr!("widgets-remove"))
                    .on_press(move |_| edit.remove(index))
            }));
        interaction.focus_ring(slot, WIDGET_RADIUS)
    }
}
