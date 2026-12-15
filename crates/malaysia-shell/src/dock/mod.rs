mod badges;
mod focus;
mod geometry;
mod menu;
mod motion;
mod stack;

use std::cell::{Cell, RefCell};
use std::io;
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use async_io::Async;
use bk::app::use_animation_timeline;
use bk::platform::{RunError, Timers};
use bk::style::{continuous_corner, text};
use bk::symbol::{Image, Symbol, TemplateRenderingMode};
use bk::theme::{color, resolved};
use bk::trash::{has_items, trash_directory};
use ctappearance::watch::{AppearanceEvent, AppearanceWatch};
use ctappearance::xdg;
use ctdesign::{
    BODY, CAPTION, DOCK_BOUNCE_HEIGHT, DOCK_EDGE_GAP as EDGE_GAP, DOCK_LABEL_ARROW_FILLET,
    DOCK_LABEL_ARROW_HEIGHT, DOCK_LABEL_ARROW_TIP_RADIUS, DOCK_LABEL_ARROW_WIDTH,
    DOCK_LABEL_RADIUS,
};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use malaysia_config::{Dock as Settings, Orientation, StackView};
use torin::prelude::{Alignment, Area, Direction, Position, Size};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use crate::apps::{App as DesktopApp, FUSHI, themed_icon};
use crate::layer::{self, Followed, Strip, StripHandle};
use crate::localize::tr;
use crate::toplevels::Toplevel;
use badges::Badges;
use geometry::{Metrics, Placed, Slot, fitted_icon, layout, slot_at};
use motion::{Bounces, Slides, Tween};

const LABEL_SPACE: f32 = 56.0;
const LABEL_BOX: f32 = 480.0;
const SUBTITLE_SHARE_OF_INK: f32 = 0.6;
const MINIMIZED_BADGE_SHARE: f32 = 0.38;
const DRAG_START: f32 = 4.0;
const POOF_TIME: Duration = Duration::from_millis(400);

pub fn run() -> Result<(), RunError> {
    let settings = Settings::load();
    let icon = settings.tilesize;
    let size = match settings.orientation {
        Orientation::Bottom => (
            0,
            depth(
                &Metrics::new(icon),
                icon,
                settings.magnified_size(),
                settings.orientation,
            ),
        ),
        _ => (
            depth(
                &Metrics::new(icon),
                icon,
                settings.magnified_size(),
                settings.orientation,
            ),
            0,
        ),
    };
    let strip = Strip {
        namespace: "dock",
        layer: Layer::Top,
        anchor: anchor(settings.orientation),
        size,
        exclusive_zone: 0,
        keyboard: KeyboardInteractivity::None,
        plate: Some((0, 0)),
    };
    layer::run(strip, |Followed { toplevels, .. }, strip| {
        AppComponent::new(Dock { toplevels, strip })
    })
}

fn depth(metrics: &Metrics, icon: f32, largesize: f32, orientation: Orientation) -> u32 {
    let headroom = (largesize - icon).max(DOCK_BOUNCE_HEIGHT * icon) + label_space(orientation);
    (EDGE_GAP + metrics.thickness + headroom).ceil() as u32
}

fn label_space(orientation: Orientation) -> f32 {
    match orientation {
        Orientation::Bottom => LABEL_SPACE,
        _ => LABEL_BOX + 8.0,
    }
}

fn anchor(orientation: Orientation) -> Anchor {
    match orientation {
        Orientation::Bottom => Anchor::Bottom | Anchor::Left | Anchor::Right,
        Orientation::Left => Anchor::Left | Anchor::Top | Anchor::Bottom,
        Orientation::Right => Anchor::Right | Anchor::Top | Anchor::Bottom,
    }
}

fn edge(orientation: Orientation) -> Anchor {
    match orientation {
        Orientation::Bottom => Anchor::Bottom,
        Orientation::Left => Anchor::Left,
        Orientation::Right => Anchor::Right,
    }
}

#[derive(Default)]
struct Landing {
    target: Option<(usize, Item)>,
    paths: Vec<PathBuf>,
}

#[derive(Clone, PartialEq)]
enum Item {
    App(String),
    Separator,
    Minimized(Toplevel),
    Folder(PathBuf),
    Trash,
}

fn items(settings: &Settings, toplevels: &[Toplevel]) -> Vec<Item> {
    let running = toplevels.iter().map(|toplevel| toplevel.app_id.as_str());
    let kept = &settings.persistent_apps;
    let mut items: Vec<Item> = kept.iter().cloned().map(Item::App).collect();
    let others = shown_apps(kept, running, recents(settings));
    if settings.show_recents && !others.is_empty() {
        items.push(Item::Separator);
    }
    items.extend(others.into_iter().map(|id| Item::App(id.to_owned())));
    items.push(Item::Separator);
    items.extend(folders(settings).map(Item::Folder));
    if !settings.minimize_to_application {
        let minimized = toplevels.iter().filter(|toplevel| toplevel.minimized);
        items.extend(minimized.cloned().map(Item::Minimized));
    }
    items.push(Item::Trash);
    items
}

fn recents(settings: &Settings) -> impl Iterator<Item = &str> {
    let shown = match settings.show_recents {
        true => motion::RECENTS,
        false => 0,
    };
    settings.recent_apps.iter().map(String::as_str).take(shown)
}

fn folders(settings: &Settings) -> impl Iterator<Item = PathBuf> + '_ {
    settings
        .persistent_others
        .iter()
        .filter_map(|folder| match folder.strip_prefix("~/") {
            Some(inside) => xdg::home().map(|home| home.join(inside)),
            None => Some(PathBuf::from(folder)),
        })
        .filter(|folder| folder.is_dir())
}

fn shown_apps<'a>(
    kept: &[String],
    running: impl Iterator<Item = &'a str>,
    recent: impl Iterator<Item = &'a str>,
) -> Vec<&'a str> {
    let mut apps: Vec<&str> = Vec::new();
    for id in running.chain(recent) {
        if !id.is_empty() && !kept.iter().any(|kept| kept == id) && !apps.contains(&id) {
            apps.push(id);
        }
    }
    apps
}

fn slot(item: &Item) -> Slot {
    match item {
        Item::Separator => Slot::Separator,
        _ => Slot::Icon,
    }
}

#[derive(Clone, Copy)]
struct Frame {
    orientation: Orientation,
    depth: f32,
}

impl Frame {
    fn place(&self, main: f32, cross: f32, main_length: f32, cross_length: f32) -> [f32; 4] {
        match self.orientation {
            Orientation::Bottom => [
                main,
                self.depth - cross - cross_length,
                main_length,
                cross_length,
            ],
            Orientation::Left => [cross, main, cross_length, main_length],
            Orientation::Right => [
                self.depth - cross - cross_length,
                main,
                cross_length,
                main_length,
            ],
        }
    }

    fn main_of(&self, x: f64, y: f64) -> f32 {
        match self.orientation {
            Orientation::Bottom => x as f32,
            _ => y as f32,
        }
    }

    fn cross_of(&self, x: f64, y: f64) -> f32 {
        match self.orientation {
            Orientation::Bottom => self.depth - y as f32,
            Orientation::Left => x as f32,
            Orientation::Right => self.depth - x as f32,
        }
    }
}

fn whole([x, y, width, height]: [f32; 4]) -> [i32; 4] {
    [
        x.floor() as i32,
        y.floor() as i32,
        width.ceil() as i32,
        height.ceil() as i32,
    ]
}

#[derive(Clone, PartialEq)]
struct Drag {
    id: String,
    from: (f64, f64),
    at: (f32, f32),
    moving: bool,
}

struct Dock {
    toplevels: State<Vec<Toplevel>>,
    strip: StripHandle,
}

impl App for Dock {
    fn render(&self) -> impl IntoElement {
        let mut settings = use_state(Settings::load);
        use_hook(|| {
            spawn(async move {
                if let Err(error) = follow_settings(settings).await {
                    eprintln!("the Dock's settings are not followed: {error}");
                }
            })
        });
        let badges = use_state(Badges::new);
        use_hook(|| {
            spawn(async move {
                if let Err(error) = badges::follow(badges).await {
                    eprintln!("the Dock's badges are not followed: {error}");
                }
            })
        });
        let mut screen = use_state(|| (0.0f32, 0.0f32));
        let mut pointer = use_state(|| None::<(f32, f32)>);
        let mut magnify = use_state(|| Tween::at(0.0));
        let mut reveal = use_state(|| Tween::at(1.0));
        let mut drag = use_state(|| None::<Drag>);
        let mut dropped = use_state(|| false);
        let mut poof = use_state(|| None::<((f32, f32), Instant)>);
        let mut armed = use_state(|| false);
        let menu_open = use_state(|| false);
        let bounces = use_state(Bounces::default);
        let slides = use_hook(|| Rc::new(RefCell::new(Slides::default())));
        let landing = use_hook(|| Rc::new(RefCell::new(Landing::default())));
        let mut stack = use_state(|| None::<stack::Opened>);
        let mut focused = use_state(|| None::<usize>);
        let mut confirming = use_state(|| false);
        use_hook(|| focus::follow(focused));
        let now = Instant::now();

        let current = settings.read().clone();
        let toplevels = self.toplevels.read().clone();
        bounces.read().settle(&toplevels, now);
        let items = items(&current, &toplevels);
        let slots: Vec<Slot> = items.iter().map(slot).collect();
        let frame_size = *screen.read();
        let main_length = match current.orientation {
            Orientation::Bottom => frame_size.0,
            _ => frame_size.1,
        };
        let icon = fitted_icon(current.tilesize, main_length, &slots);
        let metrics = Metrics::new(icon);
        let largesize = match current.magnification {
            true => current.magnified_size().max(icon),
            false => icon,
        };
        let stack_extent = stack.read().as_ref().map_or(0.0, stack::extent);
        let depth = depth(&metrics, icon, largesize, current.orientation) as f32 + stack_extent;
        let whole_screen = *confirming.read() || stack.read().is_some();
        let depth = match whole_screen {
            true if current.orientation == Orientation::Bottom => frame_size.1.max(depth),
            true => frame_size.0.max(depth),
            false => depth,
        };
        let frame = Frame {
            orientation: current.orientation,
            depth,
        };
        let hovering = (pointer.read().is_some() || *menu_open.read())
            && drag.read().as_ref().is_none_or(|drag| !drag.moving);
        let shown_target = !current.autohide
            || *armed.read()
            || *menu_open.read()
            || drag.read().is_some()
            || focused.read().is_some();
        let hide_time = motion::hide_time(current.autohide_time_modifier);
        motion::aim(&mut reveal, shown_target, now, hide_time);
        let shown = reveal.read().value(now, hide_time);
        motion::aim(
            &mut magnify,
            hovering && current.magnification,
            now,
            motion::MAGNIFY,
        );
        let magnified = magnify.read().value(now, motion::MAGNIFY);
        let pointer_main = (*pointer.read()).map(|(main, _)| main).filter(|_| hovering);
        let lens = use_hook(|| Rc::new(Cell::new(None::<f32>)));
        if pointer_main.is_some() {
            lens.set(pointer_main);
        }
        let mut placed = Vec::with_capacity(slots.len());
        let (bar_start, bar_length) = layout(
            &slots,
            &metrics,
            largesize,
            main_length / 2.0,
            lens.get(),
            magnified,
            &mut placed,
        );
        let slide = -(EDGE_GAP + metrics.thickness) * (1.0 - shown);
        let poofing = (*poof.read()).filter(|(_, at)| now.duration_since(*at) < POOF_TIME);
        let animating = poofing.is_some()
            || bounces.peek().active()
            || reveal.read().moving(now, hide_time)
            || magnify.read().moving(now, motion::MAGNIFY);

        let exclusive = match current.autohide {
            true => motion::REVEAL_STRIP.ceil() as i32,
            false => (EDGE_GAP + metrics.thickness).round() as i32,
        };
        let strip = self.strip.clone();
        let size = match current.orientation {
            Orientation::Bottom => (0, depth as u32),
            _ => (depth as u32, 0),
        };
        use_side_effect_with_deps(&current.orientation, {
            let mut pointer = pointer;
            move |_| pointer.set(None)
        });
        use_side_effect_with_deps(&(current.orientation, size, exclusive, whole_screen), {
            let strip = strip.clone();
            move |(orientation, size, exclusive, whole_screen)| match whole_screen {
                true => strip.place(Anchor::all(), (0, 0), (*exclusive, edge(*orientation))),
                false => strip.place(
                    anchor(*orientation),
                    *size,
                    (*exclusive, edge(*orientation)),
                ),
            }
        });
        let bar = frame.place(bar_start, EDGE_GAP + slide, bar_length, metrics.thickness);
        let separators: Vec<[i32; 4]> = placed
            .iter()
            .zip(&slots)
            .filter(|(_, slot)| **slot == Slot::Separator)
            .map(|(placed, _)| {
                let cross = EDGE_GAP + slide + (metrics.thickness - metrics.separator_length) / 2.0;
                whole(frame.place(
                    placed.center().floor(),
                    cross,
                    1.0,
                    metrics.separator_length,
                ))
            })
            .collect();
        let reach = match (shown > 0.0, hovering) {
            (false, _) => motion::REVEAL_STRIP,
            (true, true) => EDGE_GAP + metrics.thickness + largesize - icon,
            (true, false) => EDGE_GAP + metrics.thickness,
        };
        let input = match (*menu_open.read(), drag.read().is_some()) {
            _ if stack.read().is_some() || whole_screen => {
                [0, 0, frame_size.0 as i32, frame_size.1 as i32]
            }
            (true, _) => [0; 4],
            (false, true) => [0, 0, frame_size.0 as i32, frame_size.1 as i32],
            (false, false) => whole(frame.place(bar_start, 0.0, bar_length, reach)),
        };
        let shape = (
            metrics.radius.round() as u32,
            whole(bar),
            separators.clone(),
            input,
        );
        use_side_effect_with_deps(&shape, move |(radius, bar, separators, input)| {
            strip.shape(*radius, *bar, separators, *input)
        });
        let rest_placed = {
            let mut rest = Vec::with_capacity(slots.len());
            layout(
                &slots,
                &metrics,
                icon,
                main_length / 2.0,
                None,
                0.0,
                &mut rest,
            );
            rest
        };
        set_minimize_targets(
            &items,
            &rest_placed,
            &metrics,
            &frame,
            &toplevels,
            &self.strip,
            &current,
        );

        let resolved = resolved();
        let palette = resolved.shell;
        let separator_fill = match resolved.reduce_transparency {
            true => ctdesign::Rgba::TRANSPARENT,
            false => palette.tile,
        };
        let dragged = drag.read().clone().filter(|drag| drag.moving);
        let off = dragged
            .as_ref()
            .is_some_and(|drag| off_dock(drag, &metrics));
        let order = reordered(&items, &rest_placed, dragged.as_ref(), off);
        let hovered = pointer_main
            .and_then(|main| slot_at(&placed, main))
            .or(*focused.read());
        let mut children: Vec<Element> = Vec::with_capacity(items.len() * 2 + 2);
        let mut slides = slides.borrow_mut();
        let share = slides.step(now);
        let mut separators_seen = 0;
        for (index, item) in order.iter().enumerate() {
            let at = placed[index];
            let key = match item {
                Item::App(id) => id.clone(),
                Item::Minimized(toplevel) => toplevel.key(),
                Item::Folder(folder) => folder.display().to_string(),
                Item::Trash => "trash".to_owned(),
                Item::Separator => {
                    separators_seen += 1;
                    format!("separator {separators_seen}")
                }
            };
            let held = match (&dragged, item) {
                (Some(drag), Item::App(id)) if &drag.id == id => Some(drag.at.0),
                _ => None,
            };
            let center = match held {
                Some(at) => {
                    slides.hold(&key, at);
                    at
                }
                None => at.center() + slides.offset(&key, rest_placed[index].center(), share),
            };
            match item {
                Item::Separator => {
                    let cross =
                        EDGE_GAP + slide + (metrics.thickness - metrics.separator_length) / 2.0;
                    let [x, y, width, height] =
                        frame.place(center.floor(), cross, 1.0, metrics.separator_length);
                    let [hit_x, hit_y, hit_width, hit_height] = frame.place(
                        center - at.length / 2.0,
                        EDGE_GAP + slide,
                        at.length,
                        metrics.thickness,
                    );
                    let hit = Area::new((hit_x, hit_y).into(), (hit_width, hit_height).into());
                    let (toplevels, strip) = (self.toplevels, self.strip.clone());
                    children.push(
                        rect()
                            .position(Position::new_absolute().left(hit_x).top(hit_y))
                            .width(Size::px(hit_width))
                            .height(Size::px(hit_height))
                            .on_pointer_down(move |event: Event<PointerEventData>| {
                                if let PointerEventData::Mouse(mouse) = &*event
                                    && mouse.button == Some(MouseButton::Right)
                                {
                                    menu::pop_up(
                                        &Item::Separator,
                                        hit,
                                        toplevels,
                                        strip.clone(),
                                        (menu_open, confirming),
                                    );
                                }
                            })
                            .child(
                                rect()
                                    .position(
                                        Position::new_absolute().left(x - hit_x).top(y - hit_y),
                                    )
                                    .width(Size::px(width))
                                    .height(Size::px(height))
                                    .background(color(separator_fill)),
                            )
                            .into(),
                    );
                }
                item => {
                    let lift = match item {
                        Item::App(id) if current.launchanim => {
                            bounces.peek().lift(id, now) * DOCK_BOUNCE_HEIGHT * icon
                        }
                        _ => 0.0,
                    };
                    let base = EDGE_GAP + slide + (metrics.thickness - icon) / 2.0 + metrics.dot;
                    let running = match item {
                        Item::App(id) => {
                            id == FUSHI || toplevels.iter().any(|toplevel| &toplevel.app_id == id)
                        }
                        _ => false,
                    };
                    let size = at.size * slides.growth(&key, share);
                    let (main, cross) = match (&dragged, item) {
                        (Some(drag), Item::App(id)) if &drag.id == id => {
                            (drag.at.0 - size / 2.0, (drag.at.1 - size / 2.0).max(base))
                        }
                        _ => (center - size / 2.0, base + lift),
                    };
                    let [x, y, width, height] = frame.place(main, cross, size, size);
                    children.push(
                        Tile {
                            item: (*item).clone(),
                            size,
                            origin: (x, y),
                            extent: (width, height),
                            toplevels: self.toplevels,
                            strip: self.strip.clone(),
                            settings,
                            bounces,
                            drag,
                            dropped,
                            menu_open,
                            stack,
                            confirming,
                            badge: match item {
                                Item::App(id) => badges::count_of(&badges.read(), id),
                                _ => None,
                            },
                        }
                        .into_element(),
                    );
                    if running && current.show_process_indicators {
                        let dot_cross =
                            EDGE_GAP + slide + (metrics.thickness - icon) / 2.0 - metrics.dot;
                        let [x, y, ..] = frame.place(
                            center - metrics.dot / 2.0,
                            dot_cross.max(EDGE_GAP + slide + 2.0),
                            metrics.dot,
                            metrics.dot,
                        );
                        children.push(
                            rect()
                                .position(Position::new_absolute().left(x).top(y))
                                .width(Size::px(metrics.dot))
                                .height(Size::px(metrics.dot))
                                .corner_radius(metrics.dot / 2.0)
                                .background(color(palette.text))
                                .into(),
                        );
                    }
                }
            }
        }
        use_animation_timeline(animating || slides.sliding());
        drop(slides);
        if let Some(((main, cross), at)) = poofing {
            let cross = cross.min(depth - icon / 2.0);
            let [x, y, ..] = frame.place(main, cross, 0.0, 0.0);
            children.push(motion::poof(
                (x, y),
                icon,
                now.duration_since(at).as_secs_f32() / POOF_TIME.as_secs_f32(),
                palette.text,
            ));
        }
        let opened = stack.read().clone();
        let stack_folder = opened.as_ref().and_then(|opened| {
            order
                .iter()
                .position(|item| matches!(item, Item::Folder(folder) if *folder == opened.folder))
                .map(|index| (opened, placed[index].center()))
        });
        if let Some((opened, anchor)) = stack_folder {
            let folder = opened.folder.clone();
            children.push(stack::view(
                opened,
                anchor,
                depth - EDGE_GAP - slide - metrics.thickness,
                frame_size.0,
                (palette.dock, palette.text),
                move |chosen: Option<PathBuf>| {
                    if let Some(chosen) = chosen {
                        menu::open_from_stack(&folder, &chosen);
                    }
                    let mut stack = stack;
                    stack.set(None);
                },
            ));
        }
        let stack_open = opened.is_some();
        let keys_wanted = stack_open || whole_screen || focused.read().is_some();
        if *confirming.read() {
            children.push(menu::empty_trash_alert(confirming));
        }
        use_side_effect_with_deps(&keys_wanted, {
            let strip = self.strip.clone();
            move |wanted| strip.take_keys(*wanted)
        });
        if let Some(index) = *focused.read()
            && let Some(at) = placed.get(index)
        {
            let base = EDGE_GAP + slide + (metrics.thickness - icon) / 2.0 + metrics.dot;
            let [x, y, width, height] =
                frame.place(at.center() - at.size / 2.0, base, at.size, at.size);
            children.insert(
                0,
                rect()
                    .position(Position::new_absolute().left(x - 4.0).top(y - 4.0))
                    .width(Size::px(width + 8.0))
                    .height(Size::px(height + 8.0))
                    .corner_radius(continuous_corner((at.size + 8.0) * 0.225))
                    .background(color(palette.tile))
                    .into(),
            );
        }
        if let Some(index) = hovered.filter(|_| !*menu_open.read() && !stack_open)
            && let Some(name) = label_of(order[index])
        {
            let at = placed[index];
            let lift =
                EDGE_GAP + slide + (metrics.thickness - icon) / 2.0 + metrics.dot + at.size + 6.0;
            let in_background = match order[index] {
                Item::App(id) => {
                    id == FUSHI && !toplevels.iter().any(|toplevel| toplevel.app_id == *id)
                }
                _ => false,
            };
            children.push(label(
                name,
                in_background.then(|| tr!("running-in-background")),
                &frame,
                at.center(),
                lift,
                resolved
                    .scheme
                    .pick([
                        ctdesign::SHELL_LIGHT,
                        ctdesign::SHELL_DARK,
                        ctdesign::SHELL_DARK_TINT,
                    ])
                    .dock,
                palette.text,
            ));
        }

        rect()
            .a11y_role(AccessibilityRole::Toolbar)
            .a11y_alt(tr!("dock"))
            .width(Size::fill())
            .height(Size::fill())
            .on_sized(move |event: Event<SizedEventData>| {
                let area = event.area;
                screen.set_if_modified((area.width(), area.height()));
            })
            .on_mouse_move(move |event: Event<MouseEventData>| {
                let location = event.element_location;
                let main = frame.main_of(location.x, location.y);
                let cross = frame.cross_of(location.x, location.y);
                pointer.set_if_modified(Some((main, cross)));
                if !*armed.peek() {
                    let delay = Duration::from_secs_f32(settings.peek().autohide_delay);
                    Timers::get().after(delay, move || {
                        let mut armed = armed;
                        if pointer.peek().is_some() {
                            armed.set(true);
                        }
                    });
                }
            })
            .on_pointer_leave(move |_| {
                if drag.peek().is_none() {
                    pointer.set(None);
                    armed.set(false);
                }
            })
            .on_global_pointer_move(move |event: Event<PointerEventData>| {
                let location = event.global_location();
                let Some(mut moving) = drag.peek().clone() else {
                    return;
                };
                let at = (
                    frame.main_of(location.x, location.y),
                    frame.cross_of(location.x, location.y),
                );
                let travelled = (location.x - moving.from.0).hypot(location.y - moving.from.1);
                moving.moving |= travelled as f32 > DRAG_START;
                if moving.moving && !*dropped.peek() {
                    dropped.set(true);
                }
                moving.at = at;
                drag.set(Some(moving));
            })
            .on_file_drop({
                let landing = landing.clone();
                let (placed, items) = (placed.clone(), items.clone());
                move |event: Event<FileEventData>| {
                    let main = frame.main_of(event.cursor.x, event.cursor.y);
                    let mut landing = landing.borrow_mut();
                    landing.target =
                        slot_at(&placed, main).map(|index| (index, items[index].clone()));
                    landing.paths.extend(event.file_paths.iter().cloned());
                }
            })
            .on_global_file_hover_cancelled(move |_| {
                let landed = std::mem::take(&mut *landing.borrow_mut());
                if !landed.paths.is_empty() {
                    menu::drop_files(landed, &settings.peek());
                    settings.set(Settings::load());
                }
            })
            .on_global_key_down({
                let order: Vec<Item> = order.iter().map(|item| (*item).clone()).collect();
                let separators: Vec<bool> =
                    order.iter().map(|item| *item == Item::Separator).collect();
                let (toplevels, seat) = (self.toplevels, self.strip.seat.clone());
                move |event: Event<KeyboardEventData>| {
                    let at = *focused.peek();
                    let orientation = settings.peek().orientation;
                    let (back, forward) = match orientation {
                        Orientation::Bottom => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
                        _ => (NamedKey::ArrowUp, NamedKey::ArrowDown),
                    };
                    match (&event.key, at) {
                        (Key::Named(NamedKey::Escape), _) if *confirming.peek() => {
                            confirming.set(false)
                        }
                        (Key::Named(NamedKey::Escape), _) if stack.peek().is_some() => {
                            stack.set(None)
                        }
                        (Key::Named(NamedKey::Escape), Some(_)) => focused.set(None),
                        (Key::Named(key), Some(at)) if *key == back => {
                            focused.set(Some(focus::stepped(&separators, at, false)))
                        }
                        (Key::Named(key), Some(at)) if *key == forward => {
                            focused.set(Some(focus::stepped(&separators, at, true)))
                        }
                        (Key::Named(NamedKey::Enter), Some(at)) | (Key::Character(_), Some(at))
                            if event.key == Key::Named(NamedKey::Enter)
                                || event.key == Key::Character(" ".into()) =>
                        {
                            focused.set(None);
                            match &order[at] {
                                Item::Folder(folder) => {
                                    let current = settings.peek();
                                    let entries = stack::entries(folder, current.stack_sort);
                                    match stack::shown_as(
                                        current.stack_view,
                                        entries.len(),
                                        orientation,
                                    ) {
                                        StackView::List => menu::open_from_stack(folder, folder),
                                        view => stack.set(Some(stack::Opened {
                                            folder: folder.clone(),
                                            entries,
                                            view,
                                        })),
                                    }
                                }
                                item => menu::open_item(
                                    item,
                                    &toplevels.peek(),
                                    &seat,
                                    &settings.peek(),
                                    bounces,
                                ),
                            }
                        }
                        _ => {}
                    }
                }
            })
            .on_global_pointer_up(move |_| {
                let Some(ended) = drag.peek().clone() else {
                    return;
                };
                drag.set(None);
                dropped.set(ended.moving);
                if ended.moving {
                    let kept = settings.peek().persistent_apps.clone();
                    let off = off_dock(&ended, &metrics);
                    if let Some(kept) = kept_after_drop(&ended, &kept, &items, &rest_placed, off) {
                        if off {
                            poof.set(Some((ended.at, Instant::now())));
                        }
                        if let Err(error) = Settings::store("persistent-apps", kept) {
                            eprintln!("the Dock's order is not saved: {error}");
                        }
                    }
                    settings.set(Settings::load());
                    pointer.set(None);
                }
            })
            .children(children)
    }
}

fn off_dock(drag: &Drag, metrics: &Metrics) -> bool {
    drag.at.1 > EDGE_GAP + 2.0 * metrics.thickness
}

fn reordered<'a>(
    items: &'a [Item],
    rest: &[Placed],
    drag: Option<&Drag>,
    off: bool,
) -> Vec<&'a Item> {
    let mut order: Vec<&Item> = items.iter().collect();
    let Some(drag) = drag.filter(|_| !off) else {
        return order;
    };
    let kept = items
        .iter()
        .take_while(|item| matches!(item, Item::App(_)))
        .count();
    let Some(from) = order
        .iter()
        .position(|item| matches!(item, Item::App(id) if *id == drag.id))
    else {
        return order;
    };
    let to = slot_at(rest, drag.at.0).unwrap_or(from);
    let to = match from < kept {
        true => to.min(kept - 1),
        false if to <= kept => to,
        false => return order,
    };
    let moved = order.remove(from);
    order.insert(to, moved);
    order
}

fn kept_after_drop(
    drag: &Drag,
    kept: &[String],
    items: &[Item],
    rest: &[Placed],
    off: bool,
) -> Option<Vec<String>> {
    if off && (drag.id == FUSHI || !kept.contains(&drag.id)) {
        return None;
    }
    let pinned: Vec<String> = reordered(items, rest, Some(drag), off)
        .into_iter()
        .map_while(|item| match item {
            Item::App(id) => Some(id),
            _ => None,
        })
        .filter(|id| !(off && **id == drag.id))
        .cloned()
        .collect();
    (pinned != kept).then_some(pinned)
}

fn set_minimize_targets(
    items: &[Item],
    rest: &[Placed],
    metrics: &Metrics,
    frame: &Frame,
    toplevels: &[Toplevel],
    strip: &StripHandle,
    settings: &Settings,
) {
    let base = EDGE_GAP + (metrics.thickness - metrics.icon) / 2.0 + metrics.dot;
    for (item, at) in items.iter().zip(rest) {
        let rect = whole(frame.place(
            at.center() - metrics.icon / 2.0,
            base,
            metrics.icon,
            metrics.icon,
        ));
        match item {
            Item::Minimized(toplevel) => toplevel.set_slot(&strip.surface, rect),
            Item::App(id) if settings.minimize_to_application => toplevels
                .iter()
                .filter(|toplevel| &toplevel.app_id == id)
                .for_each(|toplevel| toplevel.set_slot(&strip.surface, rect)),
            _ => {}
        }
    }
}

fn label_of(item: &Item) -> Option<String> {
    match item {
        Item::App(id) => Some(DesktopApp::find(id).map_or_else(|| id.clone(), |app| app.name)),
        Item::Minimized(toplevel) => Some(toplevel.title()),
        Item::Folder(folder) => folder
            .file_name()
            .map(|name| name.to_string_lossy().into_owned()),
        Item::Trash => Some(tr!("trash").to_owned()),
        Item::Separator => None,
    }
}

fn label(
    name: String,
    subtitle: Option<&'static str>,
    frame: &Frame,
    main: f32,
    cross: f32,
    fill: ctdesign::Rgba,
    ink: ctdesign::Rgba,
) -> Element {
    let capsule = rect()
        .padding((4.0, 10.0))
        .corner_radius(continuous_corner(DOCK_LABEL_RADIUS))
        .background(color(fill))
        .cross_align(Alignment::Center)
        .child(text(name, BODY, ink))
        .children(subtitle.map(|subtitle| {
            let faint = ctdesign::Rgba {
                a: ink.a * SUBTITLE_SHARE_OF_INK,
                ..ink
            };
            text(subtitle, CAPTION, faint)
        }));
    let (x, y, width, height, align) = match frame.orientation {
        Orientation::Bottom => {
            let [x, y, width, height] =
                frame.place(main - LABEL_BOX / 2.0, cross, LABEL_BOX, LABEL_SPACE - 8.0);
            (x, y, width, height, Alignment::End)
        }
        side => {
            let [x, y, width, height] =
                frame.place(main - LABEL_SPACE / 2.0, cross, LABEL_SPACE, LABEL_BOX);
            let align = match side {
                Orientation::Left => Alignment::Start,
                _ => Alignment::End,
            };
            (x, y, width, height, align)
        }
    };
    let (main_align, cross_align) = match frame.orientation {
        Orientation::Bottom => (align, Alignment::Center),
        _ => (Alignment::Center, align),
    };
    let tail = tail(frame.orientation, fill);
    let callout = match frame.orientation {
        Orientation::Bottom => rect()
            .cross_align(Alignment::Center)
            .children([capsule.into(), tail]),
        Orientation::Left => rect()
            .direction(Direction::Horizontal)
            .cross_align(Alignment::Center)
            .children([tail, capsule.into()]),
        Orientation::Right => rect()
            .direction(Direction::Horizontal)
            .cross_align(Alignment::Center)
            .children([capsule.into(), tail]),
    };
    rect()
        .position(Position::new_absolute().left(x).top(y))
        .width(Size::px(width))
        .height(Size::px(height))
        .main_align(main_align)
        .cross_align(cross_align)
        .child(callout)
        .into()
}

fn tail(orientation: Orientation, fill: ctdesign::Rgba) -> Element {
    let depth = DOCK_LABEL_ARROW_HEIGHT;
    let (index, width, height, left) = match orientation {
        Orientation::Bottom => (0, TAIL_SPAN, depth, 0.0),
        Orientation::Left => (1, depth, TAIL_SPAN, depth - TAIL_SPAN),
        Orientation::Right => (2, depth, TAIL_SPAN, 0.0),
    };
    rect()
        .width(Size::px(width))
        .height(Size::px(height))
        .overflow(Overflow::Clip)
        .child(
            rect()
                .position(Position::new_absolute().left(left).top(0.0))
                .child(
                    Image::data(TAILS[index].as_bytes())
                        .rendering_mode(TemplateRenderingMode::Template)
                        .color(fill)
                        .frame(TAIL_SPAN, TAIL_SPAN),
                ),
        )
        .into()
}

const TAIL_SPAN: f32 = DOCK_LABEL_ARROW_WIDTH + DOCK_LABEL_ARROW_FILLET;

static TAILS: LazyLock<[String; 3]> = LazyLock::new(|| {
    let span = TAIL_SPAN;
    let path = tail_path();
    [
        String::new(),
        format!(" transform=\"matrix(0 1 -1 0 {span} 0)\""),
        " transform=\"matrix(0 1 1 0 0 0)\"".to_owned(),
    ]
    .map(|turn| {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {span} {span}\"><path{turn} d=\"{path}\"/></svg>"
        )
    })
});

fn tail_path() -> String {
    let (half, depth) = (DOCK_LABEL_ARROW_WIDTH / 2.0, DOCK_LABEL_ARROW_HEIGHT);
    let fillet = DOCK_LABEL_ARROW_FILLET / 2.0;
    let centre = TAIL_SPAN / 2.0;
    let length = half.hypot(depth);
    let (along_x, along_y) = (half / length, depth / length);
    let tip = DOCK_LABEL_ARROW_TIP_RADIUS * depth / half;
    let (corner, end) = (centre - half, TAIL_SPAN);
    format!(
        "M0 0Q{corner} 0 {} {}L{} {}Q{centre} {depth} {} {}L{} {}Q{} 0 {end} 0Z",
        corner + fillet * along_x,
        fillet * along_y,
        centre - tip * along_x,
        depth - tip * along_y,
        centre + tip * along_x,
        depth - tip * along_y,
        end - corner - fillet * along_x,
        fillet * along_y,
        end - corner,
    )
}

async fn follow_settings(mut settings: State<Settings>) -> io::Result<()> {
    let mut watch = AppearanceWatch::new()?;
    let changes = Async::new(watch.as_fd().try_clone_to_owned()?)?;
    loop {
        changes.readable().await?;
        let events = watch.drain()?;
        if events
            .iter()
            .any(|event| matches!(event, AppearanceEvent::Defaults(_)))
        {
            settings.set_if_modified(Settings::load());
        }
    }
}

#[derive(PartialEq)]
struct Tile {
    item: Item,
    size: f32,
    origin: (f32, f32),
    extent: (f32, f32),
    toplevels: State<Vec<Toplevel>>,
    strip: StripHandle,
    settings: State<Settings>,
    bounces: State<Bounces>,
    drag: State<Option<Drag>>,
    dropped: State<bool>,
    menu_open: State<bool>,
    stack: State<Option<stack::Opened>>,
    confirming: State<bool>,
    badge: Option<i64>,
}

impl Component for Tile {
    fn render(&self) -> impl IntoElement {
        let item = self.item.clone();
        let icon = use_hook({
            let item = item.clone();
            move || Rc::new(icon_of(&item))
        });
        let full = use_state(|| trash_directory().as_deref().is_some_and(has_items));
        use_hook(|| {
            if let (Item::Trash, Some(trash)) = (&self.item, trash_directory()) {
                spawn(async move {
                    if let Err(error) = follow_trash(trash, full).await {
                        eprintln!("the Trash is not followed: {error}");
                    }
                });
            }
        });
        let picture: Element = match (&item, icon.as_ref()) {
            (Item::Folder(folder), _)
                if self
                    .stack
                    .read()
                    .as_ref()
                    .is_some_and(|opened| opened.folder == *folder) =>
            {
                rect()
                    .width(Size::px(self.size))
                    .height(Size::px(self.size))
                    .corner_radius(continuous_corner(self.size * 0.225))
                    .background(color(resolved().shell.dock))
                    .center()
                    .child(
                        Image::system(Symbol::ChevronDown)
                            .size(self.size / 2.0)
                            .color(resolved().shell.text),
                    )
                    .into()
            }
            (Item::Trash, _) => trash_icon(*full.read(), self.size),
            (Item::Minimized(_), icon) => rect()
                .width(Size::px(self.size))
                .height(Size::px(self.size))
                .children(icon.clone().map(|icon| {
                    let badge = self.size * MINIMIZED_BADGE_SHARE;
                    rect()
                        .position(
                            Position::new_absolute()
                                .left(self.size - badge)
                                .top(self.size - badge),
                        )
                        .child(Image::contents_of_file(icon).size(badge).app_icon())
                }))
                .into(),
            (_, Some(icon)) => Image::contents_of_file(icon)
                .size(self.size)
                .app_icon()
                .into(),
            (Item::Folder(_), None) => Image::system(Symbol::Folder).size(self.size / 2.0).into(),
            (_, None) => Image::system(Symbol::QuestionMark)
                .size(self.size / 2.0)
                .into(),
        };
        let mut area = use_state(torin::prelude::Area::default);
        let name = label_of(&item).unwrap_or_default();
        let (toplevels, seat) = (self.toplevels, self.strip.seat.clone());
        let (settings, bounces, mut drag, menu_open) =
            (self.settings, self.bounces, self.drag, self.menu_open);
        let mut dropped = self.dropped;
        let pressed = item.clone();
        let strip = self.strip.clone();
        let stacked = self.strip.clone();
        let mut stack = self.stack;
        let confirming = self.confirming;
        rect()
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(name)
            .position(
                Position::new_absolute()
                    .left(self.origin.0)
                    .top(self.origin.1),
            )
            .width(Size::px(self.extent.0))
            .height(Size::px(self.extent.1))
            .center()
            .on_sized(move |event: Event<SizedEventData>| area.set_if_modified(event.area))
            .on_pointer_down(move |event: Event<PointerEventData>| {
                let PointerEventData::Mouse(mouse) = &*event else {
                    return;
                };
                match (mouse.button, &item) {
                    (Some(MouseButton::Right), _) => menu::pop_up(
                        &item,
                        *area.peek(),
                        toplevels,
                        strip.clone(),
                        (menu_open, confirming),
                    ),
                    (Some(MouseButton::Left), Item::App(id)) => {
                        dropped.set(false);
                        let location = mouse.global_location;
                        drag.set(Some(Drag {
                            id: id.clone(),
                            from: (location.x, location.y),
                            at: (0.0, 0.0),
                            moving: false,
                        }));
                    }
                    _ => {}
                }
            })
            .on_press(move |_| match &pressed {
                _ if *dropped.peek() => {}
                Item::Folder(folder)
                    if stack
                        .peek()
                        .as_ref()
                        .is_some_and(|opened| opened.folder == *folder) =>
                {
                    stack.set(None)
                }
                Item::Folder(folder) => {
                    let current = settings.peek();
                    let entries = stack::entries(folder, current.stack_sort);
                    match stack::shown_as(current.stack_view, entries.len(), current.orientation) {
                        StackView::List => menu::open_stack(
                            folder,
                            &entries,
                            *area.peek(),
                            stacked.clone(),
                            menu_open,
                        ),
                        view => stack.set(Some(stack::Opened {
                            folder: folder.clone(),
                            entries,
                            view,
                        })),
                    }
                }
                pressed => {
                    menu::open_item(pressed, &toplevels.peek(), &seat, &settings.peek(), bounces)
                }
            })
            .child(picture)
            .children(self.badge.map(|count| badges::badge(count, self.size)))
    }

    fn render_key(&self) -> DiffKey {
        match &self.item {
            Item::App(id) => DiffKey::from(id),
            Item::Minimized(toplevel) => DiffKey::from(&toplevel.key()),
            Item::Folder(folder) => DiffKey::from(&folder.display().to_string()),
            Item::Trash => DiffKey::from(&"trash".to_owned()),
            Item::Separator => DiffKey::from(&"separator".to_owned()),
        }
    }
}

fn icon_of(item: &Item) -> Option<PathBuf> {
    match item {
        Item::App(id) => DesktopApp::find(id).and_then(|app| {
            app.icon_document()
                .or_else(|| app.icon())
                .or_else(|| themed_icon("application-x-executable"))
        }),
        Item::Minimized(toplevel) => DesktopApp::find(&toplevel.app_id)
            .and_then(|app| app.icon_document().or_else(|| app.icon())),
        Item::Folder(folder) => match xdg::home().map(|home| home.join("Downloads")) {
            Some(downloads) if *folder == downloads => themed_icon("folder-download"),
            _ => themed_icon("folder"),
        },
        _ => None,
    }
}

fn trash_icon(full: bool, size: f32) -> Element {
    match themed_icon(["user-trash", "user-trash-full"][usize::from(full)]) {
        Some(path) => Image::contents_of_file(path).size(size).into(),
        None => Image::system(Symbol::Trash)
            .size(size / 2.0)
            .color(resolved().shell.text)
            .into(),
    }
}

async fn follow_trash(trash: PathBuf, mut full: State<bool>) -> io::Result<()> {
    let mut watch = AppearanceWatch::new()?;
    watch.watch_app_folder(&trash)?;
    let changes = Async::new(watch.as_fd().try_clone_to_owned()?)?;
    loop {
        changes.readable().await?;
        watch.drain()?;
        full.set_if_modified(has_items(&trash));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dragged(id: &str, main: f32, cross: f32) -> Drag {
        Drag {
            id: id.to_owned(),
            from: (0.0, 0.0),
            at: (main, cross),
            moving: true,
        }
    }

    fn dock_of(kept: &[String], running: &[&str]) -> (Vec<Item>, Vec<Placed>) {
        let mut items: Vec<Item> = kept.iter().cloned().map(Item::App).collect();
        items.push(Item::Separator);
        items.extend(running.iter().map(|id| Item::App((*id).to_owned())));
        items.extend([Item::Separator, Item::Trash]);
        let slots: Vec<Slot> = items.iter().map(slot).collect();
        let mut rest = Vec::new();
        layout(
            &slots,
            &Metrics::new(48.0),
            48.0,
            500.0,
            None,
            0.0,
            &mut rest,
        );
        (items, rest)
    }

    #[test]
    fn an_icon_dropped_on_another_slot_is_kept_there_a_running_one_dropped_among_them_is_pinned_and_one_dragged_off_leaves()
     {
        let kept = [FUSHI, "mail", "notes"].map(str::to_owned);
        let (items, rest) = dock_of(&kept, &["foot"]);
        let first = rest[0].center();
        assert_eq!(
            kept_after_drop(&dragged("notes", first, 30.0), &kept, &items, &rest, false),
            Some(["notes", FUSHI, "mail"].map(str::to_owned).into())
        );
        assert_eq!(
            kept_after_drop(&dragged("mail", first, 400.0), &kept, &items, &rest, true),
            Some([FUSHI, "notes"].map(str::to_owned).into())
        );
        assert_eq!(
            kept_after_drop(&dragged(FUSHI, first, 400.0), &kept, &items, &rest, true),
            None
        );
        assert_eq!(
            kept_after_drop(&dragged("other", first, 30.0), &kept, &items, &rest, false),
            None
        );
        assert_eq!(
            kept_after_drop(
                &dragged("foot", rest[1].center(), 30.0),
                &kept,
                &items,
                &rest,
                false
            ),
            Some([FUSHI, "foot", "mail", "notes"].map(str::to_owned).into())
        );
        assert_eq!(
            kept_after_drop(&dragged("foot", first, 400.0), &kept, &items, &rest, true),
            None
        );
    }

    #[test]
    fn a_label_tail_runs_from_edge_to_edge_of_its_span_and_never_below_its_depth() {
        let path = tail_path();
        assert!(path.starts_with("M0 0") && path.ends_with(&format!("{TAIL_SPAN} 0Z")));
        let deepest = path
            .split(|character: char| character.is_ascii_alphabetic())
            .filter_map(|points| {
                let numbers: Vec<f32> = points
                    .split_whitespace()
                    .filter_map(|number| number.parse().ok())
                    .collect();
                numbers.chunks(2).map(|point| point[1]).reduce(f32::max)
            })
            .fold(0.0, f32::max);
        assert!(deepest > 0.0 && deepest <= DOCK_LABEL_ARROW_HEIGHT);
    }

    #[test]
    fn kept_apps_keep_their_place_and_each_other_running_or_recent_app_follows_once() {
        let kept = ["files".to_owned(), "terminal".to_owned()];
        let running = ["mail", "terminal", "", "mail"];
        let recent = ["notes", "mail"];
        assert_eq!(
            shown_apps(&kept, running.into_iter(), recent.into_iter()),
            ["mail", "notes"]
        );
    }
}
