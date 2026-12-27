use std::cell::{Cell, OnceCell};
use std::rc::Rc;
use std::sync::{LazyLock, Mutex, Once};

use bk::animation::use_animated;
use bk::extension::connection;
use bk::gesture::{DragGesture, DragValue, Point};
use bk::interaction::use_interaction;
use bk::modifiers::ViewModifiers;
use bk::platform::RunError;
use bk::prelude::Palette;
use bk::style::{continuous_corner, text};
use bk::styles::Animation;
use bk::symbol::{Image, Symbol};
use bk::theme::{color, resolved};
use config::{DimWidgets, ScreenTime, Widget, WidgetKind, WidgetSize, Widgets, display_identity};
use design::{
    CONTROL_CENTER_BADGE_FILL, CONTROL_CENTER_REFLOW_MS, NOTIFICATION_MARGIN, NOTIFICATION_WIDTH,
    WIDGET_GALLERY_CORNER, WIDGET_GAP, WIDGET_OUTLINE, WIDGET_RADIUS,
};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_util::StreamExt;
use limitless::client::effects::limitless_effects_v1::limitless_glass_effect_v1::Style;
use torin::prelude::{Alignment, Area, Point2D, Position, Size, Size2D, Vector2D};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer as Shelf;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use super::gallery::{Gallery, gallery_area};
use super::menu::{Choice, widget_menu};
use super::place::{flowed, index_in_flow, laid_out, nudged, settled};
use super::{WidgetView, fits_notification_center, glass_under, points, size_title, title};
use crate::haibara::place::dock_edges;
use crate::layer::{self, GLASS_OUTLINE_ROOM, Strip, StripHandle};
use crate::localize::tr;
use crate::menubar::clock::use_clock;
use crate::menubar::control_center::badge;
use crate::notifications::view::{pill, veil};
use crate::toplevels::Toplevel;

const DOMAIN: &str = "widgets";
pub(super) const BADGE_LAYER: i16 = 8;
pub(super) const GALLERY_LAYER: i16 = 2 * BADGE_LAYER;
const NAME: &str = "org.malaysia.Widgets";
const PATH: &str = "/org/malaysia/Widgets";

#[derive(Clone, Copy, PartialEq)]
pub enum Editing {
    Off,
    Desktop,
    NotificationCenter,
}

static EDITORS: Mutex<Vec<UnboundedSender<Editing>>> = Mutex::new(Vec::new());

fn ask_editors(editing: Editing) {
    EDITORS
        .lock()
        .unwrap()
        .retain(|editor| editor.unbounded_send(editing).is_ok());
}

struct Service;

#[zbus::interface(name = "org.malaysia.Widgets")]
impl Service {
    fn edit(&self) {
        ask_editors(Editing::Desktop);
    }

    fn edit_notification_center(&self) {
        ask_editors(Editing::NotificationCenter);
    }

    fn stop_editing(&self) {
        ask_editors(Editing::Off);
    }
}

async fn serve() -> zbus::Result<()> {
    let connection = connection().await?;
    connection.object_server().at(PATH, Service).await?;
    connection.request_name(NAME).await?;
    std::future::pending().await
}

pub fn edit() -> zbus::Result<()> {
    ask(Editing::Desktop)
}

pub fn ask(editing: Editing) -> zbus::Result<()> {
    let member = match editing {
        Editing::Off => "StopEditing",
        Editing::Desktop => "Edit",
        Editing::NotificationCenter => "EditNotificationCenter",
    };
    async_io::block_on(async {
        connection()
            .await?
            .call_method(Some(NAME), PATH, Some(NAME), member, &())
            .await
            .map(drop)
    })
}

fn edit_requests() -> UnboundedReceiver<Editing> {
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
                State::create_global(Editing::Off),
            )
        });
        AppComponent::new(Desktop {
            widgets,
            editing,
            toplevels: followed.toplevels,
            idle: followed.idle,
            strip,
        })
    })
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Spot {
    Desktop(usize),
    Column(usize),
}

#[derive(Clone, Copy, PartialEq)]
struct Drag {
    from: Option<Spot>,
    start: Point,
    widget: Widget,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Edit {
    widgets: State<Widgets>,
    editing: State<Editing>,
    display: State<String>,
    screen: State<Size2D>,
    scrolled: State<f32>,
    drag: State<Option<Drag>>,
}

fn area_of(widget: &Widget) -> Area {
    Area::new(Point2D::from(widget.at), points(widget.size))
}

fn moved_to(place: Area, widget: &Widget) -> Widget {
    Widget {
        at: place.origin.to_tuple(),
        ..*widget
    }
}

static FIRST_WIDGETS: LazyLock<Vec<Widget>> = LazyLock::new(|| {
    let widgets = [
        Widget::new(WidgetKind::Calendar, WidgetSize::Small),
        Widget::new(WidgetKind::Forecast, WidgetSize::Small),
        Widget::new(WidgetKind::Photos, WidgetSize::Medium),
    ];
    let sizes = widgets.map(|widget| points(widget.size));
    flowed(&sizes, points(WidgetSize::Medium).width)
        .into_iter()
        .zip(&widgets)
        .map(|(area, widget)| moved_to(area.translate(Vector2D::splat(WIDGET_GAP)), widget))
        .collect()
});

fn report(saved: std::io::Result<()>) {
    if let Err(error) = saved {
        eprintln!("the widgets were not saved: {error}");
    }
}

impl Edit {
    fn list(self) -> Vec<Widget> {
        let widgets = self.widgets.peek();
        widgets
            .displays
            .get(&*self.display.peek())
            .unwrap_or(&FIRST_WIDGETS)
            .clone()
    }

    fn column(self) -> Vec<Widget> {
        self.widgets.peek().notification_center.clone()
    }

    fn column_left(self) -> f32 {
        self.screen.peek().width - NOTIFICATION_MARGIN - NOTIFICATION_WIDTH
    }

    fn in_column(self, widgets: &[Widget]) -> Vec<Widget> {
        let sizes: Vec<Size2D> = widgets.iter().map(|widget| points(widget.size)).collect();
        let top = NOTIFICATION_MARGIN - *self.scrolled.peek();
        let corner = Vector2D::new(self.column_left(), top);
        flowed(&sizes, NOTIFICATION_WIDTH)
            .into_iter()
            .zip(widgets)
            .map(|(area, widget)| moved_to(area.translate(corner), widget))
            .collect()
    }

    fn shown(self) -> Vec<Widget> {
        let widgets = self.list();
        let areas = laid_out(widgets.iter().map(area_of), *self.screen.peek());
        widgets
            .iter()
            .zip(areas)
            .map(|(widget, area)| moved_to(area, widget))
            .collect()
    }

    fn others(self, index: Option<usize>) -> Vec<Area> {
        self.shown()
            .iter()
            .enumerate()
            .filter(|(other, _)| Some(*other) != index)
            .map(|(_, other)| area_of(other))
            .collect()
    }

    fn settle(self, index: Option<usize>, widget: &Widget) -> Option<Widget> {
        let others = self.others(index);
        let place = settled(area_of(widget), &others, *self.screen.peek())?;
        Some(moved_to(place, widget))
    }

    fn landing(self, drag: &Drag) -> Option<(Spot, Widget)> {
        let area = area_of(&drag.widget);
        let over_column = *self.editing.peek() == Editing::NotificationCenter
            && fits_notification_center(drag.widget.size)
            && area.center().x > self.column_left() - NOTIFICATION_MARGIN;
        if !over_column {
            let index = match drag.from {
                Some(Spot::Desktop(index)) => index,
                _ => self.list().len(),
            };
            let place = self.settle(Some(index), &drag.widget)?;
            return Some((Spot::Desktop(index), place));
        }
        let mut column = self.column();
        if let Some(Spot::Column(index)) = drag.from
            && index < column.len()
        {
            column.remove(index);
        }
        let sizes: Vec<Size2D> = column.iter().map(|widget| points(widget.size)).collect();
        let top = NOTIFICATION_MARGIN - *self.scrolled.peek();
        let inside = area.translate(Vector2D::new(-self.column_left(), -top));
        let index = index_in_flow(inside, &sizes, NOTIFICATION_WIDTH);
        column.insert(index, drag.widget);
        Some((Spot::Column(index), self.in_column(&column)[index]))
    }

    fn nudge(self, spot: Spot, widget: &Widget, toward: (f32, f32)) {
        match spot {
            Spot::Desktop(index) => {
                let others = self.others(Some(index));
                let place = nudged(area_of(widget), &others, toward, *self.screen.peek());
                if let Some(place) = place {
                    self.keep(index, moved_to(place, widget));
                }
            }
            Spot::Column(index) => {
                let mut column = self.column();
                let next = index.saturating_add_signed((toward.0 + toward.1) as isize);
                if next < column.len() {
                    column.swap(index, next);
                    self.store_column(column);
                }
            }
        }
    }

    fn store(mut self, list: Vec<Widget>) {
        let display = self.display.peek().clone();
        report(Widgets::store_display(&display, &list));
        self.widgets.write().displays.insert(display, list);
    }

    fn store_column(mut self, mut column: Vec<Widget>) {
        for widget in &mut column {
            widget.at = (0.0, 0.0);
        }
        report(Widgets::store_notification_center(&column));
        self.widgets.write().notification_center = column;
    }

    fn keep(self, index: usize, widget: Widget) {
        let mut list = self.list();
        match list.get_mut(index) {
            Some(kept) => *kept = widget,
            None => list.push(widget),
        }
        self.store(list);
    }

    fn change(self, spot: Spot, widget: Widget) {
        match spot {
            Spot::Desktop(index) => {
                if let Some(widget) = self.settle(Some(index), &widget) {
                    self.keep(index, widget);
                }
            }
            Spot::Column(index) => {
                let mut column = self.column();
                if let Some(kept) = column.get_mut(index) {
                    *kept = widget;
                    self.store_column(column);
                }
            }
        }
    }

    pub(super) fn add(mut self, widget: Widget) {
        if *self.editing.peek() == Editing::NotificationCenter {
            let mut column = self.column();
            column.push(widget);
            self.store_column(column);
            return;
        }
        let corner = Widget {
            at: (WIDGET_GAP, WIDGET_GAP),
            ..widget
        };
        if let Some(widget) = self.settle(None, &corner) {
            self.keep(self.list().len(), widget);
        }
        self.show_on_desktop();
    }

    fn show_on_desktop(&mut self) {
        if self.widgets.peek().on_desktop {
            return;
        }
        report(config::store(DOMAIN, "on-desktop", true));
        self.widgets.write().on_desktop = true;
    }

    fn remove(self, spot: Spot) {
        let (Spot::Desktop(index) | Spot::Column(index)) = spot;
        let mut list = match spot {
            Spot::Desktop(_) => self.list(),
            Spot::Column(_) => self.column(),
        };
        if index >= list.len() {
            return;
        }
        list.remove(index);
        match spot {
            Spot::Desktop(_) => self.store(list),
            Spot::Column(_) => self.store_column(list),
        }
    }

    pub(super) fn hold(mut self, from: Option<Spot>, widget: Widget, by: Point) {
        let start = self.drag.peek().map_or(widget.at, |drag| drag.start);
        self.drag.set(Some(Drag {
            from,
            start,
            widget: Widget {
                at: (start.0 + by.0, start.1 + by.1),
                ..widget
            },
        }));
    }

    pub(super) fn drop(mut self) {
        let drag = *self.drag.peek();
        let landing = drag.and_then(|drag| Some((drag.from, self.landing(&drag)?)));
        self.drag.set(None);
        let Some((from, (spot, widget))) = landing else {
            return;
        };
        let stays = matches!((from, spot), (Some(Spot::Desktop(_)), Spot::Desktop(_)));
        if let Some(from) = from.filter(|_| !stays) {
            self.remove(from);
        }
        match spot {
            Spot::Desktop(index) => {
                self.keep(index, widget);
                self.show_on_desktop();
            }
            Spot::Column(index) => {
                let mut column = self.column();
                column.insert(index, widget);
                self.store_column(column);
            }
        }
    }

    fn scroll(mut self, by: f32) {
        let bottom = self.in_column(&self.column());
        let bottom = bottom.last().map_or(0.0, |last| area_of(last).max_y());
        let scrolled = *self.scrolled.peek();
        let hidden = bottom + scrolled + 4.0 * WIDGET_GAP - self.screen.peek().height;
        self.scrolled
            .set_if_modified((scrolled - by).clamp(0.0, hidden.max(0.0)));
    }

    pub(super) fn leave(mut self) {
        if self.drag.peek().is_none() {
            self.editing.set(Editing::Off);
        }
    }
}

fn context_menu(edit: Edit, spot: Spot, widget: Widget, at: Point) {
    let mut editing = edit.editing;
    let chosen = move |choice| match choice {
        Choice::Edit => editing.set(Editing::Desktop),
        Choice::Remove => edit.remove(spot),
        Choice::Change(widget) => edit.change(spot, widget),
    };
    let edited = *editing.peek() != Editing::Off;
    let in_column = matches!(spot, Spot::Column(_));
    widget_menu(widget, in_column, edited, at, chosen);
}

fn beside_gallery(card: Area, gallery: Area) -> Option<Area> {
    if !card.intersects(&gallery) {
        return Some(card);
    }
    let above = Size2D::new(card.width(), gallery.min_y() - card.min_y());
    let left = Size2D::new(gallery.min_x() - card.min_x(), card.height());
    let right = Size2D::new(card.max_x() - gallery.max_x(), card.height());
    let beyond = Point2D::new(gallery.max_x(), card.min_y());
    [(card.origin, above), (card.origin, left), (beyond, right)]
        .into_iter()
        .map(|(at, size)| Area::new(at, size))
        .filter(|part| !part.is_empty())
        .max_by(|one, other| one.size.area().total_cmp(&other.size.area()))
}

fn edges(area: Area) -> [i32; 4] {
    [area.min_x(), area.min_y(), area.width(), area.height()].map(|edge| edge.round() as i32)
}

fn show(strip: &StripHandle, full: bool, covers_dock: bool, editing: bool, was_editing: bool) {
    strip.move_to(match editing {
        true => Shelf::Overlay,
        false => Shelf::Bottom,
    });
    if let Some(expansion) = strip.expansion.as_ref().filter(|_| editing != was_editing) {
        expansion.edit_controls(u32::from(editing));
    }
    strip.cover_screen(full);
    strip.cover_dock(covers_dock);
    strip.take_keys(editing);
}

#[derive(PartialEq)]
struct Desktop {
    widgets: State<Widgets>,
    editing: State<Editing>,
    toplevels: State<Vec<Toplevel>>,
    idle: State<bool>,
    strip: StripHandle,
}

impl App for Desktop {
    fn render(&self) -> impl IntoElement {
        let edit = Edit {
            widgets: self.widgets,
            editing: self.editing,
            display: use_state(|| display_identity(&self.strip.display)),
            screen: use_state(Size2D::default),
            scrolled: use_state(|| 0.0),
            drag: use_state(|| None),
        };
        let (mut widgets, mut editing) = (self.widgets, self.editing);
        let mut app_activity = use_state(|| ScreenTime::load().app_activity);
        use_hook(|| {
            spawn(async move {
                let mut changes = crate::domain_changes("screen-time");
                while changes.next().await.is_some() {
                    app_activity.set_if_modified(ScreenTime::load().app_activity);
                }
            });
            spawn(async move {
                let mut changes = crate::domain_changes(DOMAIN);
                while changes.next().await.is_some() {
                    widgets.set_if_modified(Widgets::load());
                }
            });
            spawn(async move {
                let mut requests = edit_requests();
                while let Some(asked) = requests.next().await {
                    editing.set_if_modified(asked);
                }
            })
        });
        let (toplevels, idle) = (self.toplevels, self.idle);
        let window_focused = use_memo(move || toplevels.read().iter().any(|window| window.active));
        let clock = use_clock();
        use_side_effect(move || {
            clock.read();
            super::usage::warn_of_time_limit();
            let watched = *app_activity.read() && !*idle.read();
            let toplevels = toplevels.read();
            let front = toplevels.iter().find(|window| window.active && watched);
            super::usage::front(front.map(|window| window.app_id.clone()));
        });
        let mode = *editing.read();
        let editing = mode != Editing::Off;
        edit.scrolled.read();
        let drag = *edit.drag.read();
        let screen = *edit.screen.read();
        let mut measured = use_state(Size2D::default);
        let surface = *measured.read();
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
        let full = editing || !shown.is_empty();
        let edited = use_hook(|| Rc::new(Cell::new(false)));
        let covers_dock = editing || gallery > 0.0;
        use_side_effect_with_deps(&(full || covers_dock, covers_dock, editing), {
            let strip = self.strip.clone();
            move |(full, covers_dock, editing)| {
                show(
                    &strip,
                    *full,
                    *covers_dock,
                    *editing,
                    edited.replace(*editing),
                )
            }
        });
        let ready = full && screen.width > WIDGET_GAP;
        let landing = drag.and_then(|drag| edit.landing(&drag));
        let column = match mode {
            Editing::NotificationCenter => edit.column(),
            _ => Vec::new(),
        };
        let held = |spot: Spot| drag.filter(|drag| drag.from == Some(spot));
        let mut flow: Vec<(Option<Spot>, Widget)> = column
            .iter()
            .enumerate()
            .map(|(index, widget)| (Some(Spot::Column(index)), *widget))
            .filter(|(spot, _)| spot.and_then(held).is_none())
            .collect();
        if let Some((Spot::Column(index), place)) = landing {
            flow.insert(index, (None, place));
        }
        let (spots, widgets): (Vec<Option<Spot>>, Vec<Widget>) = flow.into_iter().unzip();
        let column = edit.in_column(&widgets);
        let column_bottom = column.last().map_or(0.0, |last| area_of(last).max_y());
        let in_column = spots
            .into_iter()
            .zip(column)
            .filter_map(|(spot, widget)| Some((Some(spot?), widget)));
        let placed: Vec<(Option<Spot>, Widget)> = shown
            .into_iter()
            .enumerate()
            .map(|(index, widget)| (Some(Spot::Desktop(index)), widget))
            .filter(|(spot, _)| spot.and_then(held).is_none())
            .chain(in_column)
            .chain(drag.map(|drag| (drag.from, drag.widget)))
            .filter(|_| ready)
            .collect();
        let gallery_right = match mode {
            Editing::NotificationCenter => edit.column_left() - NOTIFICATION_MARGIN,
            _ => screen.width,
        };
        let gallery_open = ready && covers_dock;
        let gallery_over = gallery_open.then(|| gallery_area(surface, gallery_right, gallery));
        let gallery_edges = gallery_over.map(edges);
        let rects: Vec<[i32; 4]> = placed
            .iter()
            .map(|(_, widget)| edges(area_of(widget)))
            .collect();
        let veiled = !current.reduce_transparency;
        let resting = placed.len() - usize::from(drag.is_some() && ready);
        let glass: Vec<Option<(Style, [i32; 4])>> = placed
            .iter()
            .enumerate()
            .map(|(index, (_, widget))| {
                let room = GLASS_OUTLINE_ROOM as f32;
                let card = area_of(widget).inflate(room, room);
                let clip = match gallery_over.filter(|_| index < resting) {
                    Some(gallery) => beside_gallery(card, gallery)?,
                    None => card,
                };
                Some((glass_under(widget.kind, dimmed, &current)?, edges(clip)))
            })
            .collect();
        let whole = edges(Area::from(surface));
        use_side_effect_with_deps(&(rects, glass, veiled, editing, whole, gallery_edges), {
            let strip = self.strip.clone();
            move |(rects, glass, veiled, editing, whole, gallery)| {
                let shapes: Vec<([i32; 4], u32)> = rects
                    .iter()
                    .zip(glass)
                    .filter(|(_, glass)| glass.is_some())
                    .map(|(&rect, _)| (rect, WIDGET_RADIUS as u32))
                    .collect();
                strip.tinted_glass(-1.0, &shapes);
                let (styles, clips): (Vec<Style>, Vec<[i32; 4]>) =
                    glass.iter().flatten().copied().unzip();
                strip.glass_clips(&clips);
                strip.glass_styles(styles.into_iter());
                let (behind, opacity) = gallery
                    .filter(|_| *veiled)
                    .map_or(([0; 4], 0.0), |rect| (rect, 1.0));
                strip.backdrop(behind, WIDGET_GALLERY_CORNER as u32, opacity);
                strip.input(match editing {
                    true => std::slice::from_ref(whole),
                    false => rects,
                });
            }
        });
        let outline = landing.map(|(_, place)| {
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
        let column = (ready && mode == Editing::NotificationCenter).then(|| {
            let left = edit.column_left() - NOTIFICATION_MARGIN;
            rect()
                .position(Position::new_absolute().left(left).top(0.0))
                .width(Size::px(screen.width - left))
                .height(Size::px(surface.height))
                .on_wheel(move |event: Event<WheelEventData>| edit.scroll(event.delta_y as f32))
                .child(
                    rect()
                        .position(
                            Position::new_absolute()
                                .left(0.0)
                                .top(column_bottom + WIDGET_GAP),
                        )
                        .width(Size::px(screen.width - left))
                        .cross_align(Alignment::Center)
                        .spacing(WIDGET_GAP)
                        .child(
                            Image::system(Symbol::SquareGrid)
                                .font(ctdesign::LARGE_TITLE)
                                .color(Palette::system().on_accent),
                        )
                        .child(
                            text(
                                tr!("widgets-drag-to-notification-center"),
                                ctdesign::HEADLINE,
                                Palette::system().on_accent,
                            )
                            .width(Size::px(NOTIFICATION_WIDTH))
                            .text_align(TextAlign::Center)
                            .max_lines(2),
                        ),
                )
                .child(
                    rect()
                        .position(
                            Position::new_absolute()
                                .left(0.0)
                                .bottom(surface.height - screen.height + WIDGET_GAP),
                        )
                        .width(Size::px(screen.width - left))
                        .cross_align(Alignment::Center)
                        .child(pill(
                            tr!("cc-done"),
                            veil(),
                            Callback::new(move |()| edit.leave()),
                        )),
                )
        });
        let mut usable = edit.screen;
        rect()
            .expanded()
            .on_sized(move |event: Event<SizedEventData>| {
                let mut size = event.area.size;
                measured.set_if_modified(size);
                if covers_dock {
                    size.height -= dock_edges()[2];
                }
                usable.set_if_modified(size);
            })
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if editing && event.key == Key::Named(NamedKey::Escape) {
                    edit.leave();
                }
            })
            .maybe_child(editing.then(|| {
                rect()
                    .position(Position::new_absolute().left(0.0).top(0.0))
                    .width(Size::px(gallery_right))
                    .height(Size::px(surface.height))
                    .on_pointer_down(move |_| edit.leave())
            }))
            .maybe_child(column)
            .maybe_child(outline)
            .children(placed.into_iter().map(|(spot, widget)| {
                Slot {
                    spot,
                    widget,
                    lifted: drag.is_some_and(|drag| drag.from == spot),
                    editing,
                    dimmed,
                    edit,
                }
                .into_element()
            }))
            .maybe_child(gallery_open.then_some(Gallery {
                edit,
                shown: gallery,
                screen: surface,
                right: gallery_right,
                editing: mode,
            }))
    }
}

#[derive(PartialEq)]
struct Slot {
    spot: Option<Spot>,
    widget: Widget,
    lifted: bool,
    editing: bool,
    dimmed: f32,
    edit: Edit,
}

impl Component for Slot {
    fn render_key(&self) -> DiffKey {
        DiffKey::U64(match self.spot {
            Some(Spot::Desktop(index)) => 2 * index as u64,
            Some(Spot::Column(index)) => 2 * index as u64 + 1,
            None => u64::MAX,
        })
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
            widget,
            dimmed: self.dimmed,
            previewed: false,
        };
        let Some(spot) = self.spot else {
            return slot.child(view);
        };
        let center = (left + width / 2.0, top + height / 2.0);
        let nudge = move |x: f32, y: f32| edit.nudge(spot, &widget, (x, y));
        let keys = move |event: Event<KeyboardEventData>| match &event.key {
            Key::Named(NamedKey::ArrowLeft) => nudge(-1.0, 0.0),
            Key::Named(NamedKey::ArrowRight) => nudge(1.0, 0.0),
            Key::Named(NamedKey::ArrowUp) => nudge(0.0, -1.0),
            Key::Named(NamedKey::ArrowDown) => nudge(0.0, 1.0),
            Key::Named(NamedKey::Delete | NamedKey::Backspace) => edit.remove(spot),
            Key::Named(NamedKey::ContextMenu) => context_menu(edit, spot, widget, center),
            Key::Character(typed) if typed == " " => context_menu(edit, spot, widget, center),
            _ => {}
        };
        let drag = DragGesture::new()
            .on_changed(move |value: DragValue| edit.hold(Some(spot), widget, value.translation))
            .on_ended(move |_| edit.drop());
        let slot = slot.child(
            rect()
                .on_secondary_down(move |event: Event<PressEventData>| {
                    if let PressEventData::Mouse(mouse) = event.data() {
                        let at = mouse.global_location;
                        context_menu(edit, spot, widget, (at.x as f32, at.y as f32));
                    }
                })
                .child(
                    rect()
                        .gesture(drag)
                        .child(rect().interactive(!self.editing).child(view)),
                ),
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
                    .on_press(move |_| edit.remove(spot))
            }));
        interaction.focus_ring(slot, WIDGET_RADIUS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_under_the_gallery_keeps_the_glass_of_the_largest_part_that_shows() {
        let area = |x, y, width, height| Area::new(Point2D::new(x, y), Size2D::new(width, height));
        let gallery = area(100.0, 100.0, 200.0, 200.0);
        let seen = |card| beside_gallery(card, gallery);
        let apart = area(0.0, 0.0, 50.0, 50.0);
        assert_eq!(seen(apart), Some(apart));
        assert_eq!(
            seen(area(150.0, 60.0, 80.0, 80.0)),
            Some(area(150.0, 60.0, 80.0, 40.0))
        );
        assert_eq!(
            seen(area(260.0, 90.0, 80.0, 80.0)),
            Some(area(300.0, 90.0, 40.0, 80.0))
        );
        assert_eq!(seen(area(150.0, 150.0, 80.0, 80.0)), None);
    }
}
