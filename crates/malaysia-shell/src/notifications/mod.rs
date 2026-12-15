mod server;
mod store;
mod view;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use bk::animation::use_reduced_motion;
use bk::extension::connection;
use bk::platform::RunError;
use bk::prelude::{Animation, ScrollView, use_animated};
use ctdesign::{
    NOTIFICATION_BANNER_MS, NOTIFICATION_GAP, NOTIFICATION_MARGIN, NOTIFICATION_RADIUS,
    NOTIFICATION_SLIDE_IN_MS, NOTIFICATION_SLIDE_OUT_MS, NOTIFICATION_WIDTH,
};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::StreamExt;
use torin::prelude::{Area, Gaps, Point2D, Position, Size, Size2D};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use crate::apps::App as DesktopApp;
use crate::layer::{self, Strip, StripHandle};
use crate::widgets::{WidgetInstance, WidgetKind, WidgetSize, WidgetView};
use server::{DISMISSED, Incoming, Reply, closed_by_call};
pub use server::{FDO_NAME, FDO_PATH, NAME, PATH};
use store::{DEFAULT_ACTION, Notification, Store};
use view::{Card, Shown, StackHeader};

const COLUMN: f32 = NOTIFICATION_WIDTH + 2.0 * NOTIFICATION_MARGIN;
const MAX_PLATES: usize = 16;
const CALENDAR: WidgetInstance = WidgetInstance {
    kind: WidgetKind::Calendar,
    size: WidgetSize::Small,
};

pub fn run() -> Result<(), RunError> {
    let strip = Strip {
        namespace: "notifications",
        layer: Layer::Overlay,
        anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        size: (0, 0),
        exclusive_zone: 0,
        keyboard: KeyboardInteractivity::None,
        plate: Some((NOTIFICATION_RADIUS as u32, 0)),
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
    option_held: State<bool>,
    expanded: State<HashSet<String>>,
    replies: Rc<UnboundedSender<Reply>>,
    strip: StripHandle,
    glasses: Glasses,
    screen: State<(f32, f32)>,
}

impl Session {
    fn open(&self) {
        let (mut store, mut phase) = (self.store, self.phase);
        store.write().set_center_open(true);
        phase.set(Phase::Open);
        self.strip.show(true);
    }

    fn close(&self) {
        if *self.phase.peek() != Phase::Open {
            return;
        }
        let (mut phase, mut expanded) = (self.phase, self.expanded);
        phase.set(Phase::Closing);
        let session = self.clone();
        spawn(async move {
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
    }

    fn activate(&self, notification: &Notification) {
        if notification.has_default_action() {
            let invoked = Reply::Invoked(notification.id, DEFAULT_ACTION.to_owned());
            let _ = self.replies.unbounded_send(invoked);
        } else if let Some(app) = DesktopApp::find(&notification.app_id) {
            app.open(&[]);
        }
        self.clear(vec![notification.id]);
        self.close();
    }

    fn expire(&self, id: u32, post: u64) {
        let session = self.clone();
        spawn(async move {
            loop {
                async_io::Timer::after(Duration::from_millis(NOTIFICATION_BANNER_MS)).await;
                if *session.hovered.peek() != Some(id) {
                    break;
                }
            }
            let mut store = session.store;
            store.write().dismiss_banner(id, post);
        });
    }

    fn receive(&self, incoming: Incoming) {
        let mut store = self.store;
        match incoming {
            Incoming::Posted(notification) => {
                let id = notification.id;
                let post = store.write().post(notification);
                if store.peek().banners.contains(&id) {
                    self.expire(id, post);
                }
            }
            Incoming::Closed(id) => {
                if store.peek().find(id).is_some() {
                    let _ = self.replies.unbounded_send(closed_by_call(id));
                }
                store.write().remove(&[id]);
            }
            Incoming::Toggle if *self.phase.peek() == Phase::Open => self.close(),
            Incoming::Toggle => self.open(),
            Incoming::DoNotDisturb(on) => store.write().do_not_disturb = on,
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
        let plates: Vec<[i32; 4]> = self
            .glasses
            .borrow()
            .values()
            .filter_map(|area| area.intersection(&surface))
            .take(MAX_PLATES)
            .map(|area| {
                [
                    area.min_x().round() as i32,
                    area.min_y().round() as i32,
                    area.width().round() as i32,
                    area.height().round() as i32,
                ]
            })
            .collect();
        let radius = NOTIFICATION_RADIUS as u32;
        self.strip.plate(radius, &plates, 1.0);
        if *self.phase.peek() == Phase::Closed {
            self.strip.input(&plates);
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
                }
            });
            (Rc::new(replies), Rc::new(RefCell::new(Some(received))))
        });
        let session = Session {
            store: use_state(Store::default),
            phase: use_state(|| Phase::Closed),
            hovered: use_state(|| None),
            option_held: use_state(|| false),
            expanded: use_state(HashSet::new),
            replies,
            strip: self.strip.clone(),
            glasses: use_hook(Glasses::default),
            screen: use_state(|| (0.0f32, 0.0f32)),
        };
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
        if phase == Phase::Closed {
            for id in &store.banners {
                if let Some(notification) = store.find(*id) {
                    let key = format!("banner-{id}");
                    column.push(
                        Card {
                            notification: notification.clone(),
                            shown: Shown::Banner,
                            now,
                            hovered: session.hovered,
                            option_held,
                            on_measured: Callback::new(session.measure(key.clone())),
                            on_press: activator(&session, notification),
                            on_clear: clearer(&session, vec![*id]),
                            on_clear_all: clearer(&session, store.all_ids()),
                        }
                        .into_element(),
                    );
                    alive.push(key);
                }
            }
        } else {
            for group in store.groups() {
                let app_id = group[0].app_id.clone();
                let opened = group.len() > 1 && expanded.contains(&app_id);
                if opened {
                    let mut collapse = session.expanded;
                    let collapsed = app_id.clone();
                    column.push(
                        StackHeader {
                            app_name: group[0].app_name.clone(),
                            on_collapse: Callback::new(move |_| {
                                collapse.write().remove(&collapsed);
                            }),
                            on_clear: clearer(&session, store.ids_of_app(&app_id)),
                        }
                        .into_element(),
                    );
                }
                let shown = match opened {
                    true => group.len(),
                    false => 1,
                };
                for notification in group.iter().take(shown) {
                    let key = format!("card-{}", notification.id);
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
                        true => vec![notification.id],
                        false => store.ids_of_app(&app_id),
                    };
                    column.push(
                        Card {
                            notification: (*notification).clone(),
                            shown: match opened {
                                true => Shown::Single,
                                false => Shown::Stack(group.len() - 1),
                            },
                            now,
                            hovered: session.hovered,
                            option_held,
                            on_measured: Callback::new(session.measure(key.clone())),
                            on_press,
                            on_clear: clearer(&session, cleared),
                            on_clear_all: clearer(&session, store.all_ids()),
                        }
                        .into_element(),
                    );
                    alive.push(key);
                }
            }
            alive.push("widget-calendar".to_owned());
            column.push(
                WidgetView {
                    instance: CALENDAR,
                    background: view::veil(),
                    on_measured: Callback::new(session.measure("widget-calendar".to_owned())),
                }
                .into_element(),
            );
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
                Key::Named(NamedKey::Escape) => session.close(),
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
                match phase {
                    Phase::Closed => 0.0,
                    _ => NOTIFICATION_GAP,
                },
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
                let area = event.area;
                if *screen.peek() != (area.width(), area.height()) {
                    screen.set((area.width(), area.height()));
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

fn activator(session: &Session, notification: &Notification) -> Callback<(), ()> {
    let (session, notification) = (session.clone(), notification.clone());
    Callback::new(move |_| session.activate(&notification))
}

fn clearer(session: &Session, ids: Vec<u32>) -> Callback<(), ()> {
    let session = session.clone();
    Callback::new(move |_| session.clear(ids.clone()))
}
