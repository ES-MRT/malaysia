mod arrange;
mod badges;
mod focus;
mod geometry;
mod menu;
mod motion;
mod moved;
mod stack;

use std::cell::{Cell, RefCell};
use std::io;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use async_io::Async;
use bk::app::{use_animation_timeline, use_watched};
use bk::menu::measure_text_weight;
use bk::platform::{
    PopoverShape, PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupId, PopupSpec, Popups,
    RunError, Timers,
};
use bk::prelude::Bytes;
use bk::style::{continuous_corner, text};
use bk::symbol::{Image, Symbol};
use bk::theme::{color, over_glass, popover_palette, resolved};
use bk::trash::{has_items, trash_directory};
use config::{Dock as Settings, Notifications, Orientation, StackDisplay, StackSort, StackView};
use ctappearance::{appearance_path, load_appearance, xdg};
use ctdesign::{BODY, CAPTION, POPOVER, PopoverMetrics};
use design::{
    DOCK_ATTENTION_HOPS, DOCK_DOT_CENTER_INSET, DOCK_EDGE_GAP as EDGE_GAP, DOCK_LABEL,
    DOCK_LABEL_ARROW_HEIGHT, DOCK_LABEL_GAP, DOCK_LABEL_PADDING_X, DOCK_LABEL_PADDING_Y,
    DOCK_LABEL_SUBTITLE_PADDING_Y, DOCK_MENU, SCREEN_FRAME_INDICATOR_OPACITY,
    SCREEN_FRAME_SEPARATOR_OPACITY, shell_palette,
};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use futures_util::StreamExt;
use nix::sys::inotify::{AddWatchFlags, InitFlags, Inotify};
use services::bus::on_a_thread;
use torin::prelude::{Alignment, Area, Direction, Gaps, Position, Size};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use crate::localize::tr;
use crate::shared::base::apps::{
    App as DesktopApp, FUSHI, colored_folder, generic_icon, themed_icon,
};
use crate::shared::base::bus::domain_changes;
use crate::shared::base::layer::{self, Followed, Strip, StripHandle};
use crate::shared::base::thumbnails::use_made;
use crate::shared::base::toplevels::Toplevel;
use crate::shared::look::ink::{
    ink_over_wallpaper, screen_frame_luma, use_bar_luma, use_screen_frame,
};
use arrange::{Landing, Load};
use badges::Badges;
use geometry::{Metrics, Placed, Slot, fitted_icon, layout, slot_at};
use motion::{Bounces, Rise, Slides, Tween};

pub(super) fn popover_metrics(shape: PopoverShape) -> PopoverMetrics {
    match shape {
        PopoverShape::Menu => DOCK_MENU,
        PopoverShape::Label => DOCK_LABEL,
        PopoverShape::Popover => POPOVER,
    }
}

const DARK_PLATE: ctdesign::Rgba = ctdesign::Rgba {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.55,
};
const LABEL_SPACE: f32 = 56.0;
const LABEL_BOX: f32 = 480.0;
const SUBTITLE_SHARE_OF_INK: f32 = 0.6;
const MINIMIZED_BADGE_SHARE: f32 = 0.38;
const DRAG_START: f32 = 4.0;
const POOF_TIME: Duration = Duration::from_millis(400);

pub fn run() -> Result<(), RunError> {
    if let Err(error) = Settings::migrate() {
        eprintln!("the Dock keeps its old Expansion id: {error}");
    }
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
        glass: false,
    };
    layer::run(strip, |Followed { toplevels, .. }, strip| {
        AppComponent::new(Dock { toplevels, strip })
    })
}

fn depth(metrics: &Metrics, icon: f32, largesize: f32, orientation: Orientation) -> u32 {
    let [[_, _, highest_hop], _] = DOCK_ATTENTION_HOPS;
    let headroom = (largesize - icon).max(highest_hop * icon) + label_space(orientation);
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

#[derive(Clone, PartialEq)]
enum Item {
    App(String),
    Separator,
    Minimized(Toplevel),
    Folder(PathBuf),
    Trash,
    Gap,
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
        .filter_map(|folder| folder_path(&folder.path))
}

fn folder_options(settings: &Settings, folder: &Path) -> (StackSort, StackDisplay, StackView) {
    settings
        .persistent_others
        .iter()
        .find(|kept| arrange::is_at(kept, folder))
        .map(|kept| (kept.sort, kept.display_as, kept.view))
        .unwrap_or_default()
}

pub fn folder_path(stored: &str) -> Option<PathBuf> {
    let downloads = (stored == "~/Downloads")
        .then(|| user_dir("DOWNLOAD"))
        .flatten();
    match (downloads, stored.strip_prefix("~/")) {
        (Some(downloads), _) => Some(downloads),
        (None, Some(inside)) => xdg::home().map(|home| home.join(inside)),
        (None, None) => Some(PathBuf::from(stored)),
    }
}

pub fn stored_folder(folder: &Path) -> String {
    match xdg::home().and_then(|home| folder.strip_prefix(home).ok().map(Path::to_owned)) {
        Some(inside) => format!("~/{}", inside.display()),
        None => folder.display().to_string(),
    }
}

thread_local! {
    static USER_DIRS: Vec<(String, PathBuf)> = xdg::user_dirs();
}

fn user_dir(kind: &str) -> Option<PathBuf> {
    USER_DIRS.with(|dirs| {
        dirs.iter()
            .find(|(name, _)| name == kind)
            .map(|(_, path)| path.clone())
    })
}

fn folder_figure(folder: &Path) -> &'static str {
    let kind = USER_DIRS.with(|dirs| {
        dirs.iter()
            .find(|(_, path)| path == folder)
            .map(|(name, _)| name.clone())
    });
    match kind.as_deref() {
        _ if xdg::home().as_deref() == Some(folder) => "user-home",
        Some("DOWNLOAD") => "folder-download",
        Some("DOCUMENTS") => "folder-documents",
        Some("DESKTOP") => "user-desktop",
        Some("PICTURES") => "folder-pictures",
        Some("MUSIC") => "folder-music",
        Some("VIDEOS") => "folder-videos",
        Some("PUBLICSHARE") => "folder-publicshare",
        Some("TEMPLATES") => "folder-templates",
        _ => "folder",
    }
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
    item: Item,
    from: (f64, f64),
    at: (f32, f32),
    moving: bool,
}

fn at_rest(items: &[Item], tilesize: f32, length: f32) -> (Vec<Slot>, Metrics, Vec<Placed>) {
    let slots: Vec<Slot> = items.iter().map(slot).collect();
    let icon = fitted_icon(tilesize, length, &slots);
    let metrics = Metrics::new(icon);
    let mut rest = Vec::with_capacity(slots.len());
    layout(&slots, &metrics, icon, length / 2.0, None, 0.0, &mut rest);
    (slots, metrics, rest)
}

struct Dock {
    toplevels: State<Vec<Toplevel>>,
    strip: StripHandle,
}

impl App for Dock {
    fn render(&self) -> impl IntoElement {
        let mut settings = use_state(Settings::load);
        use_hook(|| spawn(follow_settings(settings)));
        motion::use_recent_apps(self.toplevels, settings);
        let badges = use_state(Badges::new);
        use_hook(|| {
            spawn(async move {
                if let Err(error) = badges::follow(badges).await {
                    eprintln!("the Dock's badges are not followed: {error}");
                }
            })
        });
        let mut notifying = use_state(Notifications::load);
        use_hook(|| {
            spawn(async move {
                let mut changes = domain_changes("notifications");
                while changes.next().await.is_some() {
                    notifying.set_if_modified(Notifications::load());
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
        let open_menu = use_state(|| None::<PopupId>);
        let bounces = use_state(Bounces::default);
        let expansion = use_state(|| false);
        let rise = use_hook(|| Rc::new(RefCell::new(Rise::default())));
        let slides = use_hook(|| Rc::new(RefCell::new(Slides::default())));
        let mut incoming = use_state(|| None::<(f32, Load)>);
        let landed = use_hook(|| Rc::new(RefCell::new(Vec::<PathBuf>::new())));
        let mut stack = use_state(|| None::<stack::Opened>);
        let mut focused = use_state(|| None::<usize>);
        let label_popup = use_hook(|| Rc::new(RefCell::new(None::<(Shown, PopupId)>)));
        let label_name = use_hook(|| Rc::new(RefCell::new(None::<(Item, Option<String>)>)));
        let label_text = use_state(LabelText::default);
        let stack_popups = use_hook(|| Rc::new(stack::Shown::default()));
        use_hook(|| focus::follow(focused, expansion, bounces));
        use_made(stack::forget_pictures).read();
        let now = Instant::now();
        let bar_luma = use_bar_luma();
        let screen_frame = use_screen_frame();
        let screen_frame = screen_frame.read().clone();
        let inset = screen_frame.dock_inset() as f32;
        let edge_gap = EDGE_GAP + inset;

        let current = settings.read().clone();
        let toplevels = self.toplevels.read().clone();
        bounces.read().settle(&toplevels, now);
        let mut items = items(&current, &toplevels);
        let frame_size = *screen.read();
        let main_length = match current.orientation {
            Orientation::Bottom => frame_size.0,
            _ => frame_size.1,
        };
        let (mut slots, mut metrics, mut rest_placed) =
            at_rest(&items, current.tilesize, main_length);
        let kept = &current.persistent_apps;
        let landing = (*incoming.read())
            .and_then(|(main, load)| arrange::landing(&items, &rest_placed, kept, load, main));
        let settled = Rc::new((items.clone(), rest_placed.clone()));
        if let Some(Landing::Gap(at)) = landing {
            items.insert(at, Item::Gap);
            (slots, metrics, rest_placed) = at_rest(&items, current.tilesize, main_length);
        }
        let icon = metrics.icon;
        let largesize = match current.magnification {
            true => current.magnified_size().max(icon),
            false => icon,
        };
        let wanted_depth = depth(&metrics, icon, largesize, current.orientation) as f32 + inset;
        let stack_shown = stack.read().is_some();
        let off = drag
            .read()
            .as_ref()
            .is_some_and(|drag| drag.moving && off_dock(drag, &metrics));
        let whole_screen = stack_shown || off;
        let depth = match current.orientation {
            Orientation::Bottom => frame_size.1.max(wanted_depth),
            _ => frame_size.0.max(wanted_depth),
        };
        let frame = Frame {
            orientation: current.orientation,
            depth,
        };
        let keyed = focused
            .read()
            .and_then(|at| rest_placed.get(at))
            .map(Placed::center)
            .filter(|_| largesize > icon);
        let hovering = (pointer.read().is_some()
            || keyed.is_some()
            || open_menu.read().is_some()
            || stack_shown)
            && drag.read().as_ref().is_none_or(|drag| !drag.moving);
        let shown_target = !current.autohide
            || *armed.read()
            || open_menu.read().is_some()
            || drag.read().is_some()
            || incoming.read().is_some()
            || focused.read().is_some();
        let hide_time = motion::hide_time(current.autohide_time_modifier);
        match open_menu.read().is_some() {
            true => {
                motion::hold(&mut reveal, now, hide_time);
                motion::hold(&mut magnify, now, motion::MAGNIFY);
            }
            false => {
                motion::aim(&mut reveal, shown_target, now, hide_time);
                motion::aim(
                    &mut magnify,
                    hovering && current.magnification,
                    now,
                    motion::MAGNIFY,
                );
            }
        }
        let mut rise = rise.borrow_mut();
        let shown = reveal
            .read()
            .value(now, hide_time)
            .max(rise.step(*expansion.read() && current.autohide, now));
        let magnified = magnify.read().value(now, motion::MAGNIFY);
        let pointer_main = keyed
            .or((*pointer.read()).map(|(main, _)| main))
            .filter(|_| hovering);
        let lens = use_hook(|| Rc::new(Cell::new(None::<f32>)));
        let arming = use_hook(|| Rc::new(Cell::new(false)));
        let hop_armed = use_hook(|| Rc::new(Cell::new(false)));
        if pointer_main.is_some() && !stack_shown {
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
        let slide = -(edge_gap + metrics.thickness) * (1.0 - shown);
        let poofing = (*poof.read()).filter(|(_, at)| now.duration_since(*at) < POOF_TIME);
        let animating = poofing.is_some()
            || bounces.peek().active(now)
            || rise.moving()
            || reveal.read().moving(now, hide_time)
            || magnify.read().moving(now, motion::MAGNIFY);
        if let Some(wait) = bounces.peek().next_hop(now).filter(|_| !animating)
            && !hop_armed.replace(true)
        {
            Timers::get().after(wait, move || {
                hop_armed.set(false);
                let mut bounces = bounces;
                bounces.write();
            });
        }

        let exclusive = match current.autohide {
            true => motion::REVEAL_STRIP.ceil() as i32,
            false => (edge_gap + metrics.thickness).round() as i32,
        };
        let strip = self.strip.clone();
        let size = match current.orientation {
            Orientation::Bottom => (0, wanted_depth as u32),
            _ => (wanted_depth as u32, 0),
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
        let bar = frame.place(bar_start, edge_gap + slide, bar_length, metrics.thickness);
        let separators: Vec<[i32; 4]> = placed
            .iter()
            .zip(&slots)
            .filter(|(_, slot)| **slot == Slot::Separator)
            .map(|(placed, _)| {
                let cross = edge_gap + slide + (metrics.thickness - metrics.separator_length) / 2.0;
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
            (true, true) => edge_gap + metrics.thickness + largesize - icon,
            (true, false) => edge_gap + metrics.thickness,
        };
        let input = match stack_shown || drag.read().is_some() {
            true => [0, 0, frame_size.0 as i32, frame_size.1 as i32],
            false => whole(frame.place(bar_start, 0.0, bar_length, reach)),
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
        let resolved = resolved();
        let palette = shell_palette(&resolved);
        let (separator_fill, indicator_fill) = match screen_frame.holds_dock() {
            true => {
                let luma = screen_frame_luma(&screen_frame, &resolved, *bar_luma.read());
                let ink = ink_over_wallpaper(Some(luma)).map_or(palette.text, |(ink, _)| ink);
                let faded = |opacity: f32| ctdesign::Rgba {
                    a: ink.a * opacity,
                    ..ink
                };
                (
                    faded(SCREEN_FRAME_SEPARATOR_OPACITY),
                    faded(SCREEN_FRAME_INDICATOR_OPACITY),
                )
            }
            false if resolved.reduce_transparency => {
                (ctdesign::Rgba::TRANSPARENT, palette.indicator)
            }
            false => (palette.separator, palette.indicator),
        };
        let dragged = drag.read().clone().filter(|drag| drag.moving);
        let order = arrange::reordered(&items, &rest_placed, kept.len(), dragged.as_ref(), off);
        let onto = match landing {
            Some(Landing::Onto(at)) => Some(at),
            _ => None,
        };
        set_minimize_targets(
            order.iter().copied().zip(&placed),
            &frame,
            &toplevels,
            &self.strip,
            &current,
            edge_gap + slide + (metrics.thickness - icon) / 2.0 + metrics.dot,
        );
        let hovered = pointer_main
            .and_then(|main| slot_at(&placed, main))
            .or(onto)
            .or(focused.read().filter(|at| *at < items.len()));
        let mut children: Vec<Element> = Vec::with_capacity(items.len() * 2 + 2);
        let mut slides = slides.borrow_mut();
        let share = slides.step(now);
        let bounce_lift = |item: &Item| match item {
            Item::App(id) => bounces.peek().lift(id, now) * icon,
            _ => 0.0,
        };
        let drawn = match magnified > 0.0 {
            true => largesize,
            false => icon,
        };
        let mut separators_seen = 0;
        for (index, item) in order.iter().enumerate() {
            let at = placed[index];
            let key = match item {
                Item::App(id) => id.clone(),
                Item::Minimized(toplevel) => toplevel.key(),
                Item::Folder(folder) => folder.display().to_string(),
                Item::Trash => "trash".to_owned(),
                Item::Gap => continue,
                Item::Separator => {
                    separators_seen += 1;
                    format!("separator {separators_seen}")
                }
            };
            let held = dragged.as_ref().filter(|drag| drag.item == **item);
            let center = match held {
                Some(drag) => {
                    slides.hold(&key, drag.at.0);
                    drag.at.0
                }
                None => at.center() + slides.offset(&key, rest_placed[index].center(), share),
            };
            match item {
                Item::Separator => {
                    let cross =
                        edge_gap + slide + (metrics.thickness - metrics.separator_length) / 2.0;
                    let [x, y, width, height] =
                        frame.place(center.floor(), cross, 1.0, metrics.separator_length);
                    let [hit_x, hit_y, hit_width, hit_height] = frame.place(
                        center - at.length / 2.0,
                        edge_gap + slide,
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
                                    && open_menu.peek().is_none()
                                {
                                    menu::pop_up(
                                        &Item::Separator,
                                        hit,
                                        toplevels,
                                        strip.clone(),
                                        open_menu,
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
                    let lift = bounce_lift(item);
                    let base = edge_gap + slide + (metrics.thickness - icon) / 2.0;
                    let running = match item {
                        Item::App(id) => {
                            id == FUSHI || toplevels.iter().any(|toplevel| &toplevel.app_id == id)
                        }
                        _ => false,
                    };
                    let size = at.size * slides.growth(&key, share);
                    let cross = match held {
                        Some(drag) => (drag.at.1 - size / 2.0).max(base),
                        None => base + lift,
                    };
                    let main = center - size / 2.0;
                    let [x, y, width, height] = frame.place(main, cross, size, size);
                    children.push(
                        Tile {
                            item: (*item).clone(),
                            size,
                            drawn,
                            origin: (x, y),
                            extent: (width, height),
                            toplevels: self.toplevels,
                            strip: self.strip.clone(),
                            settings,
                            bounces,
                            drag,
                            dropped,
                            open_menu,
                            stack,
                            takes_drop: onto == Some(index),
                            running,
                            badge: match item {
                                Item::App(id) => badges::count_of(&badges.read(), id)
                                    .filter(|_| notifying.read().app(id).badge),
                                _ => None,
                            },
                        }
                        .into_element(),
                    );
                    if running && current.show_process_indicators {
                        let dot_cross =
                            edge_gap + slide + DOCK_DOT_CENTER_INSET - metrics.dot / 2.0;
                        let [x, y, ..] = frame.place(
                            center - metrics.dot / 2.0,
                            dot_cross,
                            metrics.dot,
                            metrics.dot,
                        );
                        children.push(
                            rect()
                                .position(Position::new_absolute().left(x).top(y))
                                .width(Size::px(metrics.dot))
                                .height(Size::px(metrics.dot))
                                .corner_radius(metrics.dot / 2.0)
                                .background(color(indicator_fill))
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
                .map(|index| (opened, placed[index]))
        });
        let wanted_stack = stack_folder.map(|(opened, tile)| stack::Placement {
            opened: opened.clone(),
            anchor: tile.center().round() as i32,
            bottom: (depth
                - edge_gap
                - slide
                - metrics
                    .thickness
                    .max((metrics.thickness - icon) / 2.0 + tile.size))
            .round() as i32,
        });
        let close_stack = move || {
            let mut stack = stack;
            stack.set(None)
        };
        let folder = wanted_stack
            .as_ref()
            .map(|placement| placement.opened.folder.clone());
        let choose_in_stack: stack::Choose = Rc::new(move |chosen: Option<PathBuf>| {
            if let (Some(folder), Some(chosen)) = (&folder, chosen) {
                menu::open_from_stack(folder, &chosen);
            }
            close_stack();
        });
        if let Some(placement) = &wanted_stack {
            children.push(stack::backdrop(close_stack));
            children.extend(stack::icons(placement, choose_in_stack.clone()));
        }
        stack::show(&stack_popups, wanted_stack, stack, choose_in_stack);
        let stack_open = opened.is_some();
        let keys_wanted = stack_open || open_menu.read().is_some() || focused.read().is_some();
        use_side_effect_with_deps(&keys_wanted, {
            let strip = self.strip.clone();
            move |wanted| strip.take_keys(*wanted)
        });
        use_side_effect_with_deps(
            &toplevels.iter().map(|toplevel| toplevel.last_active).max(),
            move |_| focused.set_if_modified(None),
        );
        let has_keys = Platform::get().current_window().is_app_focused;
        use_side_effect(move || {
            if !*has_keys.read() {
                focused.set_if_modified(None);
            }
        });
        if let Some(index) = *focused.read()
            && largesize <= icon
            && let Some(at) = placed.get(index)
        {
            let base = edge_gap + slide + (metrics.thickness - icon) / 2.0;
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
        let anchor_over = |main: f32, size: f32, lift: f32| {
            let [x, y, width, height] = frame.place(main - size / 2.0, 0.0, size, lift);
            (
                x.round() as i32,
                y.round() as i32,
                width.round() as u32,
                height.round() as u32,
            )
        };
        let warning = dragged
            .as_ref()
            .filter(|drag| off && arrange::removable(&drag.item, kept))
            .map(|drag| Shown {
                text: (tr!("dock-remove").to_owned(), None),
                anchor: anchor_over(drag.at.0, icon, drag.at.1 + icon / 2.0 + DOCK_LABEL_GAP),
            });
        let wanted_label = hovered
            .filter(|_| open_menu.read().is_none() && !stack_open)
            .and_then(|index| {
                let name = remembered_label(&label_name, order[index])?;
                let at = placed[index];
                let lift = edge_gap
                    + slide
                    + (metrics.thickness - icon) / 2.0
                    + at.size
                    + DOCK_LABEL_GAP
                    + bounce_lift(order[index]);
                let in_background = match order[index] {
                    Item::App(id) => {
                        id == FUSHI && !toplevels.iter().any(|toplevel| toplevel.app_id == *id)
                    }
                    _ => false,
                };
                Some(Shown {
                    text: (name, in_background.then(|| tr!("running-in-background"))),
                    anchor: anchor_over(at.center(), at.size, lift),
                })
            });
        show_label(
            &label_popup,
            label_text,
            warning.or(wanted_label),
            frame.orientation,
        );
        let drawn_with_menu = *open_menu.read();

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
                if !*armed.peek() && !arming.replace(true) {
                    let delay = Duration::from_secs_f32(settings.peek().autohide_delay);
                    let arming = arming.clone();
                    Timers::get().after(delay, move || {
                        arming.set(false);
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
            .on_global_pointer_down(move |_| {
                focused.set_if_modified(None);
                if let Some(menu) = drawn_with_menu {
                    dropped.set(true);
                    Popups::get().close(menu);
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
            .on_global_file_hover(move |event: Event<FileEventData>| {
                let main = frame.main_of(event.cursor.x, event.cursor.y);
                let load = incoming
                    .peek()
                    .as_ref()
                    .map(|(_, load)| *load)
                    .filter(|load| *load != Load::UNKNOWN)
                    .unwrap_or_else(|| Load::of(&event.file_paths, &settings.peek()));
                incoming.set_if_modified(Some((main, load)));
            })
            .on_file_drop({
                let landed = landed.clone();
                move |event: Event<FileEventData>| {
                    landed.borrow_mut().extend(event.file_paths.iter().cloned())
                }
            })
            .on_global_file_hover_cancelled({
                let settled = settled.clone();
                move |_| {
                    let paths = std::mem::take(&mut *landed.borrow_mut());
                    let over = *incoming.peek();
                    incoming.set(None);
                    if let Some((main, _)) = over.filter(|_| !paths.is_empty()) {
                        let (items, rest) = &*settled;
                        menu::drop_files(paths, main, items, rest, &Settings::load());
                        settings.set(Settings::load());
                    }
                }
            })
            .on_global_key_down({
                let order: Vec<Item> = order.iter().map(|item| (*item).clone()).collect();
                let separators: Vec<bool> =
                    order.iter().map(|item| *item == Item::Separator).collect();
                let (toplevels, seat) = (self.toplevels, self.strip.seat.clone());
                move |event: Event<KeyboardEventData>| {
                    let at = focused.peek().filter(|at| *at < order.len());
                    let orientation = settings.peek().orientation;
                    let (back, forward) = match orientation {
                        Orientation::Bottom => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
                        _ => (NamedKey::ArrowUp, NamedKey::ArrowDown),
                    };
                    match (&event.key, at) {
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
                                Item::Folder(folder) if !folder.is_dir() => {}
                                Item::Folder(folder) => {
                                    let current = settings.peek();
                                    let opened = stack::opened(folder, &current);
                                    match opened.view {
                                        StackView::List => menu::open_from_stack(folder, folder),
                                        _ => stack.set(Some(opened)),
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
                    let current = Settings::load();
                    let (items, rest) = &*settled;
                    let off = off_dock(&ended, &metrics);
                    let (apps, folders) = (&current.persistent_apps, &current.persistent_others);
                    let stored = arrange::apps_after_drop(&ended, apps, items, rest, off)
                        .map(|apps| Settings::store("persistent-apps", apps))
                        .or_else(|| {
                            arrange::folders_after_drop(&ended, folders, items, rest, off)
                                .map(Settings::store_folders)
                        });
                    if off && stored.is_some() {
                        poof.set(Some((ended.at, Instant::now())));
                    }
                    if let Some(Err(error)) = stored {
                        eprintln!("the Dock's order is not saved: {error}");
                    }
                    settings.set(Settings::load());
                    pointer.set(None);
                }
            })
            .direction(match frame.orientation {
                Orientation::Bottom => Direction::Vertical,
                _ => Direction::Horizontal,
            })
            .main_align(match frame.orientation {
                Orientation::Left => Alignment::Start,
                _ => Alignment::End,
            })
            .child(
                rect()
                    .width(match frame.orientation {
                        Orientation::Bottom => Size::fill(),
                        _ => Size::px(depth),
                    })
                    .height(match frame.orientation {
                        Orientation::Bottom => Size::px(depth),
                        _ => Size::fill(),
                    })
                    .children(children),
            )
    }
}

fn off_dock(drag: &Drag, metrics: &Metrics) -> bool {
    drag.at.1 > EDGE_GAP + 2.0 * metrics.thickness
}

fn set_minimize_targets<'a>(
    slots: impl Iterator<Item = (&'a Item, &'a Placed)>,
    frame: &Frame,
    toplevels: &[Toplevel],
    strip: &StripHandle,
    settings: &Settings,
    base: f32,
) {
    for (item, at) in slots {
        let rect = whole(frame.place(at.center() - at.size / 2.0, base, at.size, at.size));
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
        Item::Separator | Item::Gap => None,
    }
}

fn remembered_label(
    remembered: &RefCell<Option<(Item, Option<String>)>>,
    item: &Item,
) -> Option<String> {
    let mut remembered = remembered.borrow_mut();
    if remembered.as_ref().is_none_or(|(known, _)| known != item) {
        *remembered = Some((item.clone(), label_of(item)));
    }
    remembered.as_ref().and_then(|(_, name)| name.clone())
}

type LabelText = (String, Option<&'static str>);

#[derive(PartialEq)]
struct Shown {
    text: LabelText,
    anchor: (i32, i32, u32, u32),
}

fn show_label(
    shown: &RefCell<Option<(Shown, PopupId)>>,
    mut text: State<LabelText>,
    wanted: Option<Shown>,
    orientation: Orientation,
) {
    let popups = Popups::get();
    let mut shown = shown.borrow_mut();
    let Some(wanted) = wanted else {
        if let Some((_, id)) = shown.take() {
            popups.close(id);
        }
        return;
    };
    if let Some((current, id)) = shown.as_mut() {
        if *current != wanted {
            popups.reposition(*id, label_spec(&wanted, orientation));
            text.set_if_modified(wanted.text.clone());
            *current = wanted;
        }
        return;
    }
    text.set_if_modified(wanted.text.clone());
    let content = AppComponent::new(DockLabel {
        text,
        tail: tail_band(orientation),
    });
    let id = popups.open_popover(
        label_spec(&wanted, orientation),
        content,
        PopoverShape::Label,
        popover_metrics(PopoverShape::Label),
    );
    *shown = Some((wanted, id));
}

fn tail_band(orientation: Orientation) -> Gaps {
    let tail = DOCK_LABEL_ARROW_HEIGHT;
    match orientation {
        Orientation::Bottom => Gaps::new(0.0, 0.0, tail, 0.0),
        Orientation::Left => Gaps::new(0.0, 0.0, 0.0, tail),
        Orientation::Right => Gaps::new(0.0, tail, 0.0, 0.0),
    }
}

fn label_spec(shown: &Shown, orientation: Orientation) -> PopupSpec {
    let (name, subtitle) = &shown.text;
    let width = |text: &str, font: ctdesign::Font| {
        measure_text_weight(
            text,
            font.size as f32,
            FontWeight::from(i32::from(font.weight)),
        )
    };
    let text_width = subtitle
        .map_or(0.0, |subtitle| width(subtitle, CAPTION))
        .max(width(name, BODY));
    let (padding, subtitle_height) = match subtitle {
        Some(_) => (DOCK_LABEL_SUBTITLE_PADDING_Y, CAPTION.line_height as f32),
        None => (DOCK_LABEL_PADDING_Y, 0.0),
    };
    let tail = tail_band(orientation);
    let (anchor, gravity) = match orientation {
        Orientation::Bottom => (PopupAnchor::Top, PopupGravity::Top),
        Orientation::Left => (PopupAnchor::Right, PopupGravity::Right),
        Orientation::Right => (PopupAnchor::Left, PopupGravity::Left),
    };
    PopupSpec {
        anchor_rect: shown.anchor,
        anchor,
        gravity,
        size: (
            (text_width + 2.0 * DOCK_LABEL_PADDING_X + tail.horizontal()).ceil() as u32,
            (BODY.line_height as f32 + subtitle_height + 2.0 * padding + tail.vertical()).ceil()
                as u32,
        ),
        constraint_adjustment: PopupConstraintAdjustment {
            slide_x: true,
            slide_y: true,
            ..PopupConstraintAdjustment::default()
        },
        ..PopupSpec::default()
    }
}

struct DockLabel {
    text: State<LabelText>,
    tail: Gaps,
}

impl App for DockLabel {
    fn render(&self) -> impl IntoElement {
        let palette = over_glass(popover_palette(&resolved()));
        let (name, subtitle) = self.text.read().clone();
        let faint = ctdesign::Rgba {
            a: palette.fg.a * SUBTITLE_SHARE_OF_INK,
            ..palette.fg
        };
        rect()
            .expanded()
            .background(color(palette.bg))
            .padding(self.tail)
            .center()
            .child(text(name, BODY, palette.fg))
            .children(subtitle.map(|subtitle| text(subtitle, CAPTION, faint)))
    }
}

async fn follow_settings(mut settings: State<Settings>) {
    let mut changes = domain_changes("dock");
    while changes.next().await.is_some() {
        settings.set_if_modified(Settings::load());
    }
}

#[derive(PartialEq)]
struct Picture {
    item: Item,
    size: f32,
    settings: State<Settings>,
    stack: State<Option<stack::Opened>>,
    takes_drop: bool,
    running: bool,
    badge: Option<i64>,
}

impl Component for Picture {
    fn render(&self) -> impl IntoElement {
        let item = self.item.clone();
        let icon = use_hook({
            let item = item.clone();
            move || Rc::new(icon_of(&item).map(Image::contents_of_file))
        });
        let trash = use_hook({
            let item = item.clone();
            move || {
                Rc::new(match item {
                    Item::Trash => ["user-trash", "user-trash-full"]
                        .map(|name| themed_icon(name).map(Image::contents_of_file)),
                    _ => [None, None],
                })
            }
        });
        let full = use_state(|| {
            matches!(item, Item::Trash) && trash_directory().as_deref().is_some_and(has_items)
        });
        let pile = use_state(Vec::<Bytes>::new);
        let pile_again = use_hook(|| {
            let (again, asked) = unbounded();
            if let Item::Folder(folder) = &self.item {
                spawn(follow_pile(
                    folder.clone(),
                    self.size,
                    asked,
                    pile,
                    self.stack,
                ));
            }
            again
        });
        let mut display = StackDisplay::default();
        if let Item::Folder(folder) = &item {
            let (sort, display_as, _) = folder_options(&self.settings.read(), folder);
            display = display_as;
            let made = *use_made(|| {}).read();
            let folder_color =
                *use_watched(|| vec![appearance_path()], || load_appearance().icon_color).read();
            use_side_effect_with_deps(&(sort, made, folder_color), {
                let again = pile_again.clone();
                move |(sort, ..)| {
                    let _ = again.unbounded_send(Some(*sort));
                }
            });
        }
        use_hook(|| {
            if let Item::Folder(folder) = &self.item {
                let folder = folder.clone();
                let watched = folder.clone();
                let held = moved::hold(&folder);
                spawn(async move {
                    if let Err(error) = follow_folder(&watched, move || {
                        if let Some(held) = held.as_ref().filter(|_| !folder.is_dir()) {
                            moved::follow(&folder, held);
                        }
                        let _ = pile_again.unbounded_send(None);
                    })
                    .await
                    {
                        eprintln!("the stack is not followed: {error}");
                    }
                });
            }
        });
        use_hook(|| {
            if let (Item::Trash, Some(trash)) = (&self.item, trash_directory()) {
                spawn(async move {
                    if let Err(error) = follow_trash(trash, full).await {
                        eprintln!("the Trash is not followed: {error}");
                    }
                });
            }
        });
        let colored = match &item {
            Item::Folder(folder) => colored_folder(folder_figure(folder)).map(Image::data),
            _ => None,
        };
        let picture: Element = match (&item, colored.as_ref().or(icon.as_ref().as_ref())) {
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
                    .background(color(DARK_PLATE))
                    .center()
                    .child(
                        Image::system(Symbol::ChevronDown)
                            .size(self.size / 2.0)
                            .color(ctdesign::Rgba::rgba8(255, 255, 255, 1.0)),
                    )
                    .into()
            }
            (Item::Folder(folder), _) if !folder.is_dir() => Image::system(Symbol::QuestionMark)
                .size(self.size / 2.0)
                .color(shell_palette(&resolved()).text)
                .into(),
            (Item::Folder(_), _) if display == StackDisplay::Stack && !pile.read().is_empty() => {
                stack::pile(&pile.read(), self.size)
            }
            (Item::Folder(_), Some(icon)) => icon.clone().size(self.size).into(),
            (Item::Trash, _) => trash_icon(&trash[usize::from(*full.read())], self.size),
            (Item::Minimized(_), icon) => rect()
                .width(Size::px(self.size))
                .height(Size::px(self.size))
                .children(icon.map(|icon| {
                    let badge = self.size * MINIMIZED_BADGE_SHARE;
                    rect()
                        .position(
                            Position::new_absolute()
                                .left(self.size - badge)
                                .top(self.size - badge),
                        )
                        .child(icon.clone().size(badge).app_icon())
                }))
                .into(),
            (_, Some(icon)) => icon.clone().size(self.size).app_icon().into(),
            (Item::Folder(_), None) => Image::system(Symbol::Folder).size(self.size / 2.0).into(),
            (Item::App(_), None)
                if self.running
                    && let Some(icon) = generic_icon() =>
            {
                Image::contents_of_file(icon)
                    .size(self.size)
                    .app_icon()
                    .into()
            }
            (_, None) => Image::system(Symbol::QuestionMark)
                .size(self.size / 2.0)
                .into(),
        };
        let plate = self.takes_drop.then(|| {
            rect()
                .position(Position::new_absolute().left(0.0).top(0.0))
                .width(Size::px(self.size))
                .height(Size::px(self.size))
                .corner_radius(continuous_corner(self.size * 0.225))
                .background(color(DARK_PLATE))
        });
        let (behind, above) = match item {
            Item::App(_) => (None, plate),
            _ => (plate, None),
        };
        rect()
            .width(Size::px(self.size))
            .height(Size::px(self.size))
            .center()
            .maybe_child(behind)
            .child(picture)
            .maybe_child(above)
            .children(self.badge.map(|count| badges::badge(count, self.size)))
    }
}

#[derive(PartialEq)]
struct Tile {
    item: Item,
    size: f32,
    drawn: f32,
    origin: (f32, f32),
    extent: (f32, f32),
    toplevels: State<Vec<Toplevel>>,
    strip: StripHandle,
    settings: State<Settings>,
    bounces: State<Bounces>,
    drag: State<Option<Drag>>,
    dropped: State<bool>,
    open_menu: State<Option<PopupId>>,
    stack: State<Option<stack::Opened>>,
    takes_drop: bool,
    running: bool,
    badge: Option<i64>,
}

impl Component for Tile {
    fn render(&self) -> impl IntoElement {
        let item = self.item.clone();
        let app_name = use_hook({
            let item = item.clone();
            move || {
                Rc::new(
                    matches!(item, Item::App(_))
                        .then(|| label_of(&item))
                        .flatten(),
                )
            }
        });
        let area = Area::new(self.origin.into(), self.extent.into());
        let name = app_name
            .as_ref()
            .clone()
            .or_else(|| label_of(&item))
            .unwrap_or_default();
        let (toplevels, seat) = (self.toplevels, self.strip.seat.clone());
        let (settings, bounces, mut drag, open_menu) =
            (self.settings, self.bounces, self.drag, self.open_menu);
        let mut dropped = self.dropped;
        let pressed = item.clone();
        let strip = self.strip.clone();
        let stacked = self.strip.clone();
        let mut stack = self.stack;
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
            .on_pointer_down(move |event: Event<PointerEventData>| {
                let PointerEventData::Mouse(mouse) = &*event else {
                    return;
                };
                if open_menu.peek().is_some() {
                    return;
                }
                match (mouse.button, &item) {
                    (Some(MouseButton::Right), _) => {
                        menu::pop_up(&item, area, toplevels, strip.clone(), open_menu)
                    }
                    (Some(MouseButton::Left), _) => {
                        dropped.set(false);
                        if matches!(item, Item::App(_) | Item::Folder(_)) {
                            let location = mouse.global_location;
                            drag.set(Some(Drag {
                                item: item.clone(),
                                from: (location.x, location.y),
                                at: (0.0, 0.0),
                                moving: false,
                            }));
                        }
                    }
                    _ => {}
                }
            })
            .on_press(move |_| match &pressed {
                _ if *dropped.peek() => {}
                Item::Folder(folder) if !folder.is_dir() => {}
                Item::Folder(folder)
                    if stack
                        .peek()
                        .as_ref()
                        .is_some_and(|opened| opened.folder == *folder) =>
                {
                    stack.set(None)
                }
                Item::Folder(folder) => {
                    let opened = stack::opened(folder, &settings.peek());
                    match opened.view {
                        StackView::List => {
                            menu::open_stack(&opened, area, stacked.clone(), open_menu)
                        }
                        _ => stack.set(Some(opened)),
                    }
                }
                pressed => {
                    menu::open_item(pressed, &toplevels.peek(), &seat, &settings.peek(), bounces)
                }
            })
            .child(
                rect()
                    .width(Size::px(self.drawn))
                    .height(Size::px(self.drawn))
                    .scale(self.size / self.drawn)
                    .interactive(false)
                    .child(Picture {
                        item: self.item.clone(),
                        size: self.drawn,
                        settings: self.settings,
                        stack: self.stack,
                        takes_drop: self.takes_drop,
                        running: self.running,
                        badge: self.badge,
                    }),
            )
    }

    fn render_key(&self) -> DiffKey {
        match &self.item {
            Item::App(id) => DiffKey::from(id),
            Item::Minimized(toplevel) => DiffKey::from(&toplevel.key()),
            Item::Folder(folder) => DiffKey::from(&folder.display().to_string()),
            Item::Trash => DiffKey::from(&"trash".to_owned()),
            Item::Separator | Item::Gap => DiffKey::from(&"separator".to_owned()),
        }
    }
}

fn icon_of(item: &Item) -> Option<PathBuf> {
    match item {
        Item::App(id) => DesktopApp::find(id).and_then(|app| app.picture()),
        Item::Minimized(toplevel) => DesktopApp::find(&toplevel.app_id)
            .and_then(|app| app.picture())
            .or_else(generic_icon),
        Item::Folder(folder) => {
            themed_icon(folder_figure(folder)).or_else(|| themed_icon("folder"))
        }
        _ => None,
    }
}

fn trash_icon(image: &Option<Image>, size: f32) -> Element {
    match image {
        Some(image) => image.clone().size(size).into(),
        None => Image::system(Symbol::Trash)
            .size(size / 2.0)
            .color(shell_palette(&resolved()).text)
            .into(),
    }
}

async fn follow_folder(folder: &Path, changed: impl Fn()) -> io::Result<()> {
    let inotify = Inotify::init(InitFlags::IN_NONBLOCK | InitFlags::IN_CLOEXEC)?;
    let parent = folder
        .parent()
        .map(|parent| {
            inotify.add_watch(
                parent,
                AddWatchFlags::IN_CREATE | AddWatchFlags::IN_MOVED_TO | AddWatchFlags::IN_ONLYDIR,
            )
        })
        .transpose()?;
    let watch = || {
        inotify.add_watch(
            folder,
            AddWatchFlags::IN_CREATE
                | AddWatchFlags::IN_DELETE
                | AddWatchFlags::IN_MOVED_FROM
                | AddWatchFlags::IN_MOVED_TO
                | AddWatchFlags::IN_CLOSE_WRITE
                | AddWatchFlags::IN_DELETE_SELF
                | AddWatchFlags::IN_MOVE_SELF,
        )
    };
    let _ = watch();
    let changes = Async::new(inotify.as_fd().try_clone_to_owned()?)?;
    loop {
        changes.readable().await?;
        let (mut returned, mut inside) = (false, false);
        while let Ok(events) = inotify.read_events()
            && !events.is_empty()
        {
            for event in events {
                match Some(event.wd) == parent {
                    true => returned |= event.name.as_deref() == folder.file_name(),
                    false => inside = true,
                }
            }
        }
        if returned {
            let _ = watch();
        }
        if returned || inside {
            changed();
        }
    }
}

async fn follow_pile(
    folder: PathBuf,
    size: f32,
    mut asked: UnboundedReceiver<Option<StackSort>>,
    mut pile: State<Vec<Bytes>>,
    mut stack: State<Option<stack::Opened>>,
) {
    let mut wanted = None;
    while let Some(asks) = asked.next().await {
        wanted = asks.or(wanted);
        while let Ok(asks) = asked.try_recv() {
            wanted = asks.or(wanted);
        }
        let Some(sort) = wanted else { continue };
        let read = folder.clone();
        let read = on_a_thread(move || {
            let entries = stack::entries(&read, sort);
            (stack::pile_icons(&entries, size), entries)
        });
        if let Ok((icons, entries)) = read.await {
            stack::forget_pictures();
            pile.set(icons);
            let shown = stack.peek().clone();
            if let Some(shown) = shown.filter(|shown| shown.folder == folder) {
                stack.set_if_modified(Some(stack::Opened {
                    entries,
                    sort,
                    ..shown
                }));
            }
        }
    }
}

async fn follow_trash(trash: PathBuf, full: State<bool>) -> io::Result<()> {
    ctappearance::create_private_dir(&trash)?;
    follow_folder(&trash.clone(), move || {
        let mut full = full;
        full.set_if_modified(has_items(&trash));
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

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
