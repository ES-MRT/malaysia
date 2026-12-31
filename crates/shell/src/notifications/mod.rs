mod server;
mod store;
pub(crate) mod view;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use bk::animation::use_reduced_motion;
use bk::extension::connection;
use bk::menu::{MenuItem, pop_up};
use bk::platform::RunError;
use bk::prelude::{Animation, ScrollView, use_animated};
use bk::style::text;
use bk::symbol::Symbol;
use bk::theme::resolved;
use ctdesign::HEADLINE;
use design::{
    NOTIFICATION_CLOSE, NOTIFICATION_EMPTY_GAP, NOTIFICATION_EMPTY_TOP, NOTIFICATION_GAP,
    NOTIFICATION_MARGIN, NOTIFICATION_RADIUS, NOTIFICATION_SLIDE_IN_MS, NOTIFICATION_SLIDE_OUT_MS,
    NOTIFICATION_TOP, NOTIFICATION_WIDTH, WIDGET_GAP, WIDGET_RADIUS,
};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::StreamExt;
use limitless::client::effects::limitless_effects_v1::limitless_glass_effect_v1::Style;
use torin::prelude::{Alignment, Area, Direction, Gaps, Point2D, Position, Size, Size2D};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use crate::localize::tr;
use crate::menubar::system_menu::{SYSTEM_MENU, SYSTEM_MENU_PATH};
use crate::shared::base::apps::App as DesktopApp;
use crate::shared::base::bus::domain_changes;
use crate::shared::base::layer::{
    self, FOLDED, GLASS_OUTLINE_ROOM, Strip, StripHandle, covered_screen,
};
use crate::shared::cards::menu::{Choice, widget_menu};
use crate::shared::cards::place::flowed;
use crate::shared::cards::{WidgetView, glass_under, points};
use crate::shared::look::veil::pill;
use crate::tools::call as call_shell;
use crate::widgets::Editing;
use config::{
    AppNotifications, Focuses, Grouping, Notifications, Previews, Widget, Widgets, store_app,
};
use server::{DISMISSED, EXPIRED, Incoming, Reply, UNDEFINED, closed_by_call};
pub use server::{Listed, NAME, PATH};
use store::{Alert, DEFAULT_ACTION, Notification, Store, alert};
use view::{Card, Shown, StackHeader, over_wallpaper};

const COLUMN: f32 = NOTIFICATION_WIDTH + 2.0 * NOTIFICATION_MARGIN;
const MAX_PLATES: usize = 32;
const WIDGET: &str = "widget-";
const EDIT_WIDGETS: &str = "edit-widgets";
const CLEAR_ALL: &str = "clear-all";

pub fn run() -> Result<(), RunError> {
    let strip = Strip {
        namespace: "notifications",
        layer: Layer::Overlay,
        anchor: Anchor::Top | Anchor::Left,
        size: FOLDED,
        exclusive_zone: 0,
        keyboard: KeyboardInteractivity::None,
        plate: None,
        glass: true,
    };
    layer::run(strip, |_, strip| {
        strip.show(false);
        AppComponent::new(Center { strip })
    })
}

pub fn call(member: &str) -> zbus::Result<()> {
    async_io::block_on(async {
        connection()
            .await?
            .call_method(Some(NAME), PATH, Some(NAME), member, &())
            .await
            .map(drop)
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Closed,
    Open,
    Closing,
}

type Glasses = Rc<RefCell<BTreeMap<String, Area>>>;

#[derive(Clone)]
struct Session {
    store: State<Store>,
    phase: State<Phase>,
    hovered: State<Option<u32>>,
    replying: State<Option<u32>>,
    option_held: State<bool>,
    expanded: State<HashSet<String>>,
    replies: Rc<UnboundedSender<Reply>>,
    strip: StripHandle,
    glasses: Glasses,
    screen: State<(f32, f32)>,
    widgets: State<Vec<Widget>>,
    widgets_on_glass: State<Vec<Option<Style>>>,
}

impl Session {
    fn open(&self) {
        let (mut store, mut phase) = (self.store, self.phase);
        let before = store.peek().all_ids();
        store.write().set_center_open(true);
        self.tell_dropped(before);
        phase.set(Phase::Open);
        self.strip.show(true);
        ask_widgets(Editing::Off);
        std::thread::spawn(|| {
            if let Err(error) = call_shell(SYSTEM_MENU, SYSTEM_MENU_PATH, "ClosePanels", &()) {
                eprintln!("The menu bar's panels did not close: {error}");
            }
        });
    }

    fn close(&self) {
        if *self.phase.peek() != Phase::Open {
            return;
        }
        let (mut phase, mut expanded) = (self.phase, self.expanded);
        phase.set(Phase::Closing);
        let session = self.clone();
        spawn_in_window(async move {
            async_io::Timer::after(Duration::from_millis(NOTIFICATION_SLIDE_OUT_MS)).await;
            if *session.phase.peek() == Phase::Closing {
                let (mut store, mut phase) = (session.store, session.phase);
                phase.set(Phase::Closed);
                store.write().set_center_open(false);
                expanded.write().clear();
                session.strip.show(false);
            }
        });
    }

    fn clear(&self, ids: Vec<u32>) {
        for id in &ids {
            let _ = self.replies.unbounded_send(Reply::Closed(*id, DISMISSED));
        }
        let mut store = self.store;
        store.write().remove(&ids);
        self.unhover(&ids);
    }

    fn tell_dropped(&self, before: impl IntoIterator<Item = u32>) {
        let store = self.store.peek();
        for id in before.into_iter().filter(|id| store.find(*id).is_none()) {
            let _ = self.replies.unbounded_send(Reply::Closed(id, UNDEFINED));
        }
    }

    fn unhover(&self, ids: &[u32]) {
        let mut hovered = self.hovered;
        if hovered.peek().is_some_and(|id| ids.contains(&id)) {
            hovered.set(None);
        }
    }

    fn dismiss(&self, ids: Vec<u32>) {
        let mut store = self.store;
        for id in ids {
            let post = store.peek().find(id).map(|kept| kept.post);
            if post.is_some_and(|post| store.write().dismiss_banner(id, post)) {
                let _ = self.replies.unbounded_send(Reply::Closed(id, DISMISSED));
            }
            self.unhover(&[id]);
        }
    }

    fn activate(&self, notification: &Notification) {
        match notification.has_default_action() {
            true => self.invoke(notification, DEFAULT_ACTION.to_owned()),
            false => {
                if let Some(app) = DesktopApp::find(&notification.app_id) {
                    app.open(&[]);
                }
                self.clear(vec![notification.id]);
            }
        }
        self.close();
    }

    fn invoke(&self, notification: &Notification, key: String) {
        let _ = self
            .replies
            .unbounded_send(Reply::Invoked(notification.id, key));
        self.finish(notification);
    }

    fn reply(&self, notification: &Notification, answer: String) {
        let _ = self
            .replies
            .unbounded_send(Reply::Replied(notification.id, answer));
        self.set_replying(None);
        self.finish(notification);
    }

    fn finish(&self, notification: &Notification) {
        match notification.resident {
            true => self.dismiss(vec![notification.id]),
            false => self.clear(vec![notification.id]),
        }
    }

    fn set_replying(&self, id: Option<u32>) {
        let mut replying = self.replying;
        replying.set_if_modified(id);
        if *self.phase.peek() == Phase::Closed {
            self.strip.take_keys(id.is_some());
        }
    }

    fn expire(&self, id: u32, post: u64, millis: u64) {
        let session = self.clone();
        spawn_in_window(async move {
            loop {
                async_io::Timer::after(Duration::from_millis(millis)).await;
                let held = [*session.hovered.peek(), *session.replying.peek()];
                if !held.contains(&Some(id)) {
                    break;
                }
            }
            let mut store = session.store;
            if store.write().dismiss_banner(id, post) {
                let _ = session.replies.unbounded_send(Reply::Closed(id, EXPIRED));
            }
        });
    }

    fn receive(&self, incoming: Incoming) {
        let mut store = self.store;
        match incoming {
            Incoming::Posted(mut notification, expire_timeout) => {
                let (settings, previews) = app_settings(&notification);
                if !settings.allow {
                    self.tell_dropped([notification.id]);
                    return;
                }
                notification.critical &= settings.urgent;
                notification.grouped = settings.grouping == Grouping::Automatic;
                notification.kept &= settings.center;
                let silenced = silenced(&notification);
                notification.alert = match silenced {
                    true => Alert::None,
                    false => alert(
                        settings.style,
                        settings.desktop,
                        notification.critical,
                        expire_timeout,
                    ),
                };
                if settings.lock_screen && !silenced {
                    let _ = self
                        .replies
                        .unbounded_send(Reply::Alerted(notification.clone()));
                }
                let updated = store.peek().find(notification.id).is_some();
                if settings.sound && notification.sounds && !silenced && !updated {
                    services::sound::play_alert();
                }
                if previews == Previews::Never {
                    notification.summary.clear();
                    notification.body = tr!("lock-notification").to_owned();
                    notification.picture = None;
                }
                let (id, millis) = (notification.id, notification.alert.millis());
                let before: HashSet<u32> = store.peek().all_ids().into_iter().chain([id]).collect();
                let post = store.write().post(*notification);
                self.tell_dropped(before);
                let shown = store.peek().banners.contains(&id);
                if shown && !updated {
                    let _ = self.replies.unbounded_send(Reply::BannerShown {
                        over_lock: settings.lock_screen,
                    });
                }
                if let Some(millis) = millis
                    && shown
                {
                    self.expire(id, post, millis);
                }
            }
            Incoming::Closed(id) => {
                if store.peek().find(id).is_some() {
                    let _ = self.replies.unbounded_send(closed_by_call(id));
                }
                store.write().remove(&[id]);
                self.unhover(&[id]);
            }
            Incoming::Cleared(id) => self.clear(vec![id]),
            Incoming::Toggle if *self.phase.peek() == Phase::Open => self.close(),
            Incoming::Toggle | Incoming::Open => self.open(),
            Incoming::Close => self.close(),
            Incoming::Listed(reply) => {
                let kept = store.peek();
                let listed = kept.notifications.iter().map(|kept| {
                    (
                        kept.id,
                        kept.app_id.clone(),
                        kept.app_name.clone(),
                        kept.summary.clone(),
                        kept.body.clone(),
                        kept.posted,
                    )
                });
                let _ = reply.send(listed.collect());
            }
        }
    }

    fn measure(&self, key: String) -> impl Fn(Event<SizedEventData>) + 'static {
        let session = self.clone();
        move |event| {
            let changed = session.glasses.borrow_mut().insert(key.clone(), event.area);
            if changed != Some(event.area) {
                session.publish();
            }
        }
    }

    fn publish(&self) {
        let (width, height) = *self.screen.peek();
        let surface = Area::new(Point2D::zero(), Size2D::new(width, height));
        let glasses = self.glasses.borrow();
        let on_glass = self.widgets_on_glass.peek();
        let edges = |area: Area| {
            [
                area.min_x().round() as i32,
                area.min_y().round() as i32,
                area.width().round() as i32,
                area.height().round() as i32,
            ]
        };
        let (plates, styles): (Vec<([i32; 4], u32)>, Vec<Style>) = glasses
            .iter()
            .filter(|(key, _)| !key.starts_with(StackHeader::HEADER))
            .filter_map(|(key, area)| {
                let widget = key.strip_prefix(WIDGET).map(|index| index.parse::<usize>());
                let style = widget.map(|index| *on_glass.get(index.ok()?)?);
                let (area, radius) = match style {
                    Some(Some(_)) => (*area, WIDGET_RADIUS),
                    Some(None) => {
                        let hidden = -GLASS_OUTLINE_ROOM as f32;
                        (area.inflate(hidden, hidden), WIDGET_RADIUS)
                    }
                    None => (*area, NOTIFICATION_RADIUS),
                };
                let plate = (edges(area.intersection(&surface)?), radius as u32);
                Some((plate, style.flatten().unwrap_or(Style::Regular)))
            })
            .take(MAX_PLATES)
            .unzip();
        self.strip.tinted_glass(-1.0, &plates);
        self.strip.glass_styles(styles.into_iter());
        if *self.phase.peek() == Phase::Closed {
            let reach = (NOTIFICATION_CLOSE / 2.0).round() as i32;
            let touchable: Vec<[i32; 4]> = glasses
                .values()
                .copied()
                .map(edges)
                .map(|[x, y, width, height]| [x - reach, y - reach, width + reach, height + reach])
                .collect();
            self.strip.input(&touchable);
        }
    }
}

struct Center {
    strip: StripHandle,
}

impl App for Center {
    fn render(&self) -> impl IntoElement {
        let (replies, received) = use_hook(|| {
            let (incoming, received) = unbounded();
            let (replies, replied) = unbounded();
            std::thread::spawn(move || {
                if let Err(error) = async_io::block_on(server::serve(incoming, replied)) {
                    eprintln!("Notifications are not served: {error}");
                    std::process::exit(1);
                }
            });
            (Rc::new(replies), Rc::new(RefCell::new(Some(received))))
        });
        let session = Session {
            store: use_state(Store::default),
            phase: use_state(|| Phase::Closed),
            hovered: use_state(|| None),
            replying: use_state(|| None),
            option_held: use_state(|| false),
            expanded: use_state(HashSet::new),
            replies,
            strip: self.strip.clone(),
            glasses: use_hook(Glasses::default),
            screen: use_state(|| (0.0f32, 0.0f32)),
            widgets: use_state(|| Widgets::load().notification_center),
            widgets_on_glass: use_state(Vec::new),
        };
        let current = resolved();
        let widgets_on_glass: Vec<Option<Style>> = session
            .widgets
            .read()
            .iter()
            .map(|widget| glass_under(widget.kind, 0.0, &current))
            .collect();
        use_side_effect_with_deps(&widgets_on_glass, {
            let mut session = session.clone();
            move |on_glass: &Vec<Option<Style>>| {
                session.widgets_on_glass.set(on_glass.clone());
                session.publish();
            }
        });
        use_hook(|| {
            let session = session.clone();
            let received = received.borrow_mut().take();
            spawn(async move {
                let Some(mut received) = received else {
                    return;
                };
                while let Some(incoming) = received.next().await {
                    session.receive(incoming);
                }
            });
        });
        let mut widgets = session.widgets;
        use_hook(|| {
            spawn(async move {
                let mut changes = domain_changes("widgets");
                while changes.next().await.is_some() {
                    widgets.set_if_modified(Widgets::load().notification_center);
                }
            })
        });
        let mut screen = session.screen;
        let phase = *session.phase.read();
        let reduced_motion = *use_reduced_motion().read();
        let slide = match (phase, reduced_motion) {
            (_, true) => 0,
            (Phase::Open, false) => NOTIFICATION_SLIDE_IN_MS,
            _ => NOTIFICATION_SLIDE_OUT_MS,
        };
        let offset = use_animated(
            match phase {
                Phase::Open => 0.0,
                _ => COLUMN,
            },
            Animation::Ease { duration_ms: slide },
        );
        let store = session.store.read().clone();
        let option_held = *session.option_held.read();
        let expanded = session.expanded.read().clone();
        let now = server::now();
        let mut alive = Vec::new();
        let mut column = Vec::new();
        let banner = phase == Phase::Closed;
        let replying = *session.replying.read();
        let groups = match banner {
            true => store.banner_groups(),
            false => store.groups(),
        };
        let shown_ids = match banner {
            true => store.banners.clone(),
            false => store.all_ids(),
        };
        use_side_effect_with_deps(&(!banner || !shown_ids.is_empty()), {
            let strip = self.strip.clone();
            move |&covered| {
                strip.cover_screen(covered);
                strip.surface.commit();
            }
        });
        use_side_effect_with_deps(&replying.filter(|id| !shown_ids.contains(id)), {
            let session = session.clone();
            move |gone: &Option<u32>| {
                if gone.is_some() {
                    session.set_replying(None);
                }
            }
        });
        for group in groups {
            let app_id = group[0].app_id.clone();
            let group_ids: Vec<u32> = group.iter().map(|kept| kept.id).collect();
            let opened = group.len() > 1 && expanded.contains(&app_id);
            if opened {
                let mut collapse = session.expanded;
                let collapsed = app_id.clone();
                let measurer = session.clone();
                let measured = app_id.clone();
                column.push(
                    StackHeader {
                        app_name: group[0].app_name.clone(),
                        on_measured: Callback::new(move |(part, event)| {
                            measurer.measure(format!("{part}{measured}"))(event)
                        }),
                        on_collapse: Callback::new(move |_| {
                            collapse.write().remove(&collapsed);
                        }),
                        on_clear: clearer(&session, group_ids.clone(), banner),
                    }
                    .into_element(),
                );
                alive.extend(StackHeader::PARTS.map(|part| format!("{part}{app_id}")));
            }
            let shown = match opened {
                true => group.len(),
                false => 1,
            };
            for notification in group.iter().take(shown) {
                let id = notification.id;
                let key = match banner {
                    true => format!("banner-{id}"),
                    false => format!("card-{id}"),
                };
                let on_press = match (opened, group.len()) {
                    (false, 2..) => {
                        let mut expand = session.expanded;
                        let expanded = app_id.clone();
                        Callback::new(move |_| {
                            expand.write().insert(expanded.clone());
                        })
                    }
                    _ => activator(&session, notification),
                };
                let cleared = match opened {
                    true => vec![id],
                    false => group_ids.clone(),
                };
                let (replier, invoker, opener) =
                    (session.clone(), session.clone(), session.clone());
                let (replied, invoked) = ((*notification).clone(), (*notification).clone());
                let shown = match opened {
                    true => Shown::Single,
                    false => Shown::Stack(group.len() - 1),
                };
                let on_measured = Callback::new(session.measure(key.clone()));
                alive.push(key);
                column.push(
                    Card {
                        notification: (*notification).clone(),
                        shown,
                        arriving: banner,
                        replying: replying == Some(id),
                        now,
                        hovered: session.hovered,
                        option_held,
                        on_measured,
                        on_press,
                        on_action: Callback::new(move |action| invoker.invoke(&invoked, action)),
                        on_reply: Callback::new(move |answer| replier.reply(&replied, answer)),
                        on_replying: Callback::new(move |open: bool| {
                            opener.set_replying(open.then_some(id))
                        }),
                        on_clear: clearer(&session, cleared, banner),
                        on_clear_all: clearer(&session, shown_ids.clone(), banner),
                    }
                    .into_element(),
                );
            }
        }
        if !banner {
            if shown_ids.is_empty() {
                column.push(nothing_recent());
            } else {
                alive.push(CLEAR_ALL.to_owned());
            }
            let shown = widgets.read().clone();
            alive.extend((0..shown.len()).map(widget_key));
            alive.push(EDIT_WIDGETS.to_owned());
            column.push(widget_column(&session, &shown, shown_ids));
        }
        let stale = {
            let mut glasses = session.glasses.borrow_mut();
            let before = glasses.len();
            glasses.retain(|key, _| alive.contains(key));
            glasses.len() != before
        };
        if stale {
            session.publish();
        }
        let (screen_width, _) = *screen.read();
        let left = match phase {
            Phase::Closed => screen_width - COLUMN,
            _ => screen_width - COLUMN + offset,
        };
        let on_key = {
            let session = session.clone();
            move |event: Event<KeyboardEventData>| match event.key {
                Key::Named(NamedKey::Escape) => {
                    session.set_replying(None);
                    session.close();
                }
                Key::Named(NamedKey::Alt) => {
                    let mut held = session.option_held;
                    held.set(true);
                }
                _ => {}
            }
        };
        let on_key_up = {
            let mut held = session.option_held;
            move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Alt) {
                    held.set(false);
                }
            }
        };
        let press = {
            let session = session.clone();
            move |event: Event<PointerEventData>| {
                if (event.global_location().x as f32) < screen_width - COLUMN {
                    session.close();
                }
            }
        };
        let list = rect()
            .width(Size::fill())
            .padding(Gaps::new(
                NOTIFICATION_TOP,
                NOTIFICATION_MARGIN,
                NOTIFICATION_GAP,
                NOTIFICATION_MARGIN,
            ))
            .spacing(NOTIFICATION_GAP)
            .children(column);
        rect()
            .width(Size::fill())
            .height(Size::fill())
            .on_sized(move |event: Event<SizedEventData>| {
                if let Some(size) = covered_screen(event.area)
                    && *screen.peek() != size
                {
                    screen.set(size);
                    session.publish();
                }
            })
            .on_global_key_down(on_key)
            .on_global_key_up(on_key_up)
            .on_global_pointer_down(press)
            .child(
                rect()
                    .position(Position::new_absolute().left(left).top(0.0))
                    .width(Size::px(COLUMN))
                    .height(Size::fill())
                    .child(match phase {
                        Phase::Closed => list.into_element(),
                        _ => ScrollView::new()
                            .scroll_bar(false)
                            .child(list)
                            .into_element(),
                    }),
            )
    }
}

fn widget_key(index: usize) -> String {
    format!("{WIDGET}{index}")
}

fn nothing_recent() -> Element {
    rect()
        .width(Size::fill())
        .center()
        .padding(Gaps::new(
            NOTIFICATION_EMPTY_TOP,
            0.0,
            NOTIFICATION_EMPTY_GAP,
            0.0,
        ))
        .child(text(tr!("notifications-none"), HEADLINE, over_wallpaper()))
        .into_element()
}

fn clear_all_menu(session: &Session, ids: Vec<u32>, at: Point2D) {
    let session = session.clone();
    let clear = MenuItem::action(CLEAR_ALL, tr!("notifications-clear-every"));
    pop_up(
        vec![clear],
        Area::new(at, Size2D::new(1.0, 1.0)),
        move |_| session.clear(ids.clone()),
    );
}

fn widget_column(session: &Session, widgets: &[Widget], notified: Vec<u32>) -> Element {
    let sizes: Vec<Size2D> = widgets.iter().map(|widget| points(widget.size)).collect();
    let areas = flowed(&sizes, NOTIFICATION_WIDTH);
    let height = areas.last().map_or(0.0, Area::max_y);
    let session = session.clone();
    let edit = {
        let session = session.clone();
        move |_| edit_widgets(&session)
    };
    let cards = widgets
        .iter()
        .zip(areas)
        .enumerate()
        .map(|(index, (&widget, area))| {
            let menu = session.clone();
            rect()
                .key(index)
                .position(
                    Position::new_absolute()
                        .left(area.min_x())
                        .top(area.min_y()),
                )
                .on_sized(session.measure(widget_key(index)))
                .on_secondary_down(move |event: Event<PressEventData>| {
                    if let PressEventData::Mouse(mouse) = event.data() {
                        let at = mouse.global_location;
                        let session = menu.clone();
                        let chosen = move |choice| choose(&session, index, choice);
                        widget_menu(widget, true, false, (at.x as f32, at.y as f32), chosen);
                    }
                })
                .child(WidgetView {
                    widget,
                    dimmed: 0.0,
                    previewed: false,
                    look: None,
                    hides_personal: false,
                    solid: false,
                })
                .into_element()
        });
    rect()
        .width(Size::fill())
        .cross_align(Alignment::Center)
        .spacing(WIDGET_GAP)
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(height))
                .children(cards),
        )
        .child(
            rect()
                .direction(Direction::Horizontal)
                .spacing(NOTIFICATION_GAP)
                .child(
                    pill(
                        tr!("widgets-edit-button"),
                        view::face(),
                        Callback::new(edit),
                    )
                    .on_sized(session.measure(EDIT_WIDGETS.to_owned())),
                )
                .maybe_child((!notified.is_empty()).then(|| {
                    let clearing = session.clone();
                    view::round(tr!("notifications-clear-every"), Symbol::XMark)
                        .on_sized(session.measure(CLEAR_ALL.to_owned()))
                        .on_pointer_press(move |event: Event<PointerEventData>| {
                            let at = event.global_location();
                            let at = Point2D::new(at.x as f32, at.y as f32);
                            clear_all_menu(&clearing, notified.clone(), at);
                        })
                })),
        )
        .into_element()
}

fn edit_widgets(session: &Session) {
    session.close();
    ask_widgets(Editing::NotificationCenter);
}

fn ask_widgets(editing: Editing) {
    std::thread::spawn(move || {
        if let Err(error) = crate::widgets::ask(editing) {
            eprintln!("the widgets do not answer: {error}");
        }
    });
}

fn choose(session: &Session, index: usize, choice: Choice) {
    let mut kept = session.widgets;
    let mut widgets = kept.peek().clone();
    match choice {
        Choice::Edit => return edit_widgets(session),
        Choice::Remove if index < widgets.len() => {
            widgets.remove(index);
        }
        Choice::Change(widget) if index < widgets.len() => widgets[index] = widget,
        _ => return,
    }
    if let Err(error) = Widgets::store_notification_center(&widgets) {
        eprintln!("the widgets were not saved: {error}");
    }
    kept.set(widgets);
}

fn activator(session: &Session, notification: &Notification) -> Callback<(), ()> {
    let (session, notification) = (session.clone(), notification.clone());
    Callback::new(move |_| session.activate(&notification))
}

fn clearer(session: &Session, ids: Vec<u32>, banner: bool) -> Callback<(), ()> {
    let session = session.clone();
    Callback::new(move |_| match banner {
        true => session.dismiss(ids.clone()),
        false => session.clear(ids.clone()),
    })
}

fn silenced(notification: &Notification) -> bool {
    let focuses = Focuses::load();
    focuses.current().is_some_and(|kind| {
        !focuses
            .mode(kind)
            .lets_through(&notification.app_id, notification.critical)
    })
}

fn app_settings(notification: &Notification) -> (AppNotifications, Previews) {
    let settings = Notifications::load();
    if !settings.apps.contains_key(&notification.app_id) {
        let _ = store_app(&notification.app_id, "name", notification.app_name.clone());
        if let Some(icon) = &notification.icon {
            let _ = store_app(&notification.app_id, "icon", icon.display().to_string());
        }
    }
    (
        settings.app(&notification.app_id),
        settings.previews_of(&notification.app_id),
    )
}
