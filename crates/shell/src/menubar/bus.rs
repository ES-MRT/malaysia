use std::cell::{Cell, OnceCell};
use std::future::Future;
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::time::{Duration, Instant};

use bk::extension::{DbusMenuLayout, LayoutItem, connection};
use freya_core::prelude::*;
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_util::future::{join_all, select};
use futures_util::{FutureExt, Stream, StreamExt};
use services::bus::{Properties, SETTLE};
use zbus::fdo::{DBusProxy, NameOwnerChangedStream};
use zbus::proxy::CacheProperties;
use zbus::zvariant::OwnedValue;
use zbus::{MatchRule, MessageStream};

use super::MenuAddress;
use super::app_menu::active_id;
use super::focus::GtkAddress;
use super::gtk;
use super::items::{AppMenu, app_menu, submenu_ids};
use super::registrar::{self, Windows};
use crate::apps::FUSHI;
use crate::toplevels::Toplevel;

const DBUSMENU: &str = "com.canonical.dbusmenu";
pub(super) const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const CALL_TIMEOUT: Duration = Duration::from_millis(500);
const TITLES_HOLD: Duration = Duration::from_millis(400);
pub const DEBOUNCE: Duration = Duration::from_millis(50);
const PREPARE_ROUNDS: usize = 4;
const RESTART_DELAY: Duration = Duration::from_secs(1);
const RESTART_DELAY_LIMIT: Duration = Duration::from_secs(60);

pub fn session() -> zbus::Result<zbus::blocking::Connection> {
    async_io::block_on(connection()).map(zbus::blocking::Connection::from)
}

#[derive(Clone, Default, PartialEq)]
pub struct Shown {
    pub address: MenuAddress,
    pub own: bool,
    pub menus: Vec<AppMenu>,
    pub app_id: String,
}

pub enum Request {
    Follow(MenuAddress, GtkAddress, u32, u64),
    Open(MenuAddress, i32),
    PrepareAll(MenuAddress),
    Click(MenuAddress, i32),
    Activate(MenuAddress, usize, Token),
    Registered,
}

pub type Token = Pin<Box<dyn Future<Output = Option<String>> + Send>>;

struct Following {
    address: MenuAddress,
    gtk: GtkAddress,
    pid: u32,
    focus: u64,
    served: MenuAddress,
    wake: UnboundedSender<Wake>,
    _task: zbus::Task<zbus::Result<()>>,
}

pub enum Wake {
    Changed(Option<u32>),
    Open(i32),
    PrepareAll,
    Activate(usize, Token),
}

pub fn use_app_menus(
    address: State<MenuAddress>,
    gtk: State<GtkAddress>,
    pid: State<u32>,
    toplevels: State<Vec<Toplevel>>,
) -> (State<Shown>, UnboundedSender<Request>) {
    thread_local! {
        static APP_MENUS: OnceCell<(State<Shown>, UnboundedSender<Request>)> = const { OnceCell::new() };
    }
    use_hook(|| {
        APP_MENUS.with(|menus| {
            menus
                .get_or_init(|| follow_app_menus(address, gtk, pid, toplevels))
                .clone()
        })
    })
}

fn follow_app_menus(
    address: State<MenuAddress>,
    gtk: State<GtkAddress>,
    pid: State<u32>,
    toplevels: State<Vec<Toplevel>>,
) -> (State<Shown>, UnboundedSender<Request>) {
    let mut shown = State::create_global(Shown::default());
    let focus = Rc::new(Cell::new(0));
    let filled = Rc::new(Cell::new(0));
    let (requests, incoming) = unbounded();
    let (updates, mut updated) = unbounded();
    let registered = requests.clone();
    std::thread::spawn(move || async_io::block_on(run(incoming, registered, updates)));
    {
        let (focus, filled) = (focus.clone(), filled.clone());
        spawn_global(async move {
            while let Some((fetched_for, next)) = updated.next().await {
                if fetched_for == focus.get() {
                    filled.set(fetched_for);
                    shown.set_if_modified(Shown {
                        app_id: active_id(&toplevels.peek()),
                        ..next
                    });
                }
            }
        });
    }
    let followed = requests.clone();
    Effect::create_global(move || {
        let address = address.read().clone();
        let gtk = gtk_followed(&address, &gtk.read());
        let pid = *pid.read();
        focus.set(focus.get() + 1);
        let held_for = focus.get();
        let empty = Shown {
            address: address.or_fushi(),
            ..Shown::default()
        };
        let _ = followed.unbounded_send(Request::Follow(address, gtk, pid, held_for));
        let (focus, filled) = (focus.clone(), filled.clone());
        spawn_global(async move {
            async_io::Timer::after(TITLES_HOLD).await;
            if focus.get() == held_for && filled.get() != held_for {
                shown.set_if_modified(Shown {
                    app_id: active_id(&toplevels.peek()),
                    ..empty
                });
            }
        });
    });
    (shown, requests)
}

fn gtk_followed(address: &MenuAddress, gtk: &GtkAddress) -> GtkAddress {
    if address.service.is_empty() {
        gtk.clone()
    } else {
        GtkAddress::default()
    }
}

fn served(address: &MenuAddress, pid: u32, windows: &Windows) -> (MenuAddress, bool) {
    if !address.service.is_empty() {
        return (address.clone(), true);
    }
    match windows.of_process(pid) {
        Some(registered) => (registered, true),
        None => (address.or_fushi(), false),
    }
}

async fn run(
    mut incoming: UnboundedReceiver<Request>,
    registered: UnboundedSender<Request>,
    updates: UnboundedSender<(u64, Shown)>,
) {
    let Ok(connection) = connection().await else {
        return;
    };
    let windows = match registrar::serve(&connection, registered).await {
        Ok(windows) => windows,
        Err(error) => {
            eprintln!("com.canonical.AppMenu.Registrar is not served: {error}");
            Windows::default()
        }
    };
    let _fushi = connection
        .executor()
        .spawn(keep_fushi_running(connection.clone()), "menubar-fushi");
    let mut following: Option<Following> = None;
    let start = |address: MenuAddress, gtk: GtkAddress, pid: u32, focus: u64| {
        let (served, own) = served(&address, pid, &windows);
        let (wake, wakes) = unbounded();
        let shown = Shown {
            address: address.or_fushi(),
            own: own || !gtk.bus_name.is_empty(),
            ..Shown::default()
        };
        let updates = updates.clone();
        let show = move |menus| {
            let shown = Shown {
                menus,
                ..shown.clone()
            };
            let _ = updates.unbounded_send((focus, shown));
        };
        let task = if gtk.bus_name.is_empty() {
            let follow = follow(
                connection.clone(),
                served.clone(),
                show,
                wake.clone(),
                wakes,
            );
            connection.executor().spawn(follow, "menubar-follow")
        } else {
            let follow = gtk::follow(connection.clone(), gtk.clone(), show, wakes);
            connection.executor().spawn(follow, "menubar-follow-gtk")
        };
        Following {
            address,
            gtk,
            pid,
            focus,
            served,
            wake,
            _task: task,
        }
    };
    while let Some(request) = incoming.next().await {
        match request {
            Request::Follow(address, gtk, pid, focus) => {
                drop(following.take());
                following = Some(start(address, gtk, pid, focus));
            }
            Request::Registered => {
                if let Some(current) = following.take() {
                    let (served, _) = served(&current.address, current.pid, &windows);
                    following = Some(
                        if served == current.served || !current.gtk.bus_name.is_empty() {
                            current
                        } else {
                            drop(current._task);
                            start(current.address, current.gtk, current.pid, current.focus)
                        },
                    );
                }
            }
            Request::Open(address, id) => {
                if let Some(current) = &following
                    && current.address.or_fushi() == address
                {
                    let _ = current.wake.unbounded_send(Wake::Open(id));
                }
            }
            Request::PrepareAll(address) => {
                if let Some(current) = &following
                    && current.address.or_fushi() == address
                {
                    let _ = current.wake.unbounded_send(Wake::PrepareAll);
                }
            }
            Request::Activate(address, index, token) => {
                if let Some(current) = &following
                    && current.address.or_fushi() == address
                {
                    let _ = current.wake.unbounded_send(Wake::Activate(index, token));
                }
            }
            Request::Click(address, id) => {
                let Some(current) = following
                    .as_ref()
                    .filter(|current| current.address.or_fushi() == address)
                else {
                    continue;
                };
                let served = current.served.clone();
                let connection = connection.clone();
                connection
                    .clone()
                    .executor()
                    .spawn(
                        async move { click(&connection, &served, id).await },
                        "menubar-click",
                    )
                    .detach();
            }
        }
    }
}

async fn keep_fushi_running(connection: zbus::Connection) -> zbus::Result<()> {
    let bus = zbus::fdo::DBusProxy::new(&connection).await?;
    let mut owners = bus
        .receive_name_owner_changed_with_args(&[(0, FUSHI)])
        .await?;
    let mut delay = RESTART_DELAY;
    loop {
        let started = Instant::now();
        let start = bus.start_service_by_name(FUSHI.try_into()?, 0).await;
        if let Err(error) = &start {
            eprintln!("Fushi did not start: {error}");
        }
        if start.is_ok() || delay == RESTART_DELAY_LIMIT {
            loop {
                let Some(change) = owners.next().await else {
                    return Ok(());
                };
                if change.args()?.new_owner().is_none() {
                    break;
                }
            }
        }
        if started.elapsed() > RESTART_DELAY_LIMIT {
            delay = RESTART_DELAY;
        }
        async_io::Timer::after(delay).await;
        delay = (delay * 2).min(RESTART_DELAY_LIMIT);
    }
}

pub async fn within<T>(call: impl Future<Output = zbus::Result<T>>) -> zbus::Result<T> {
    let timeout = async {
        async_io::Timer::after(CALL_TIMEOUT).await;
        Err(zbus::Error::Failure("no answer in time".into()))
    };
    select(pin!(call), pin!(timeout)).await.factor_first().0
}

pub struct Named {
    signals: MessageStream,
    owners: NameOwnerChangedStream,
    prefix: &'static str,
}

pub struct Heard {
    pub at: Instant,
    pub signals: Vec<zbus::Message>,
}

impl Named {
    pub async fn follow(
        bus: &zbus::Connection,
        dbus: &DBusProxy<'_>,
        path: &'static str,
        prefix: &'static str,
    ) -> zbus::Result<Named> {
        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .path(path)?
            .build();
        Ok(Named {
            signals: MessageStream::for_match_rule(rule, bus, None).await?,
            owners: dbus.receive_name_owner_changed().await?,
            prefix,
        })
    }

    pub async fn changed(&mut self) -> Option<Heard> {
        let mut signals = Vec::new();
        loop {
            futures_util::select! {
                signal = self.signals.next().fuse() => { signals.extend(signal?.ok()); break },
                change = self.owners.next().fuse() => match change {
                    Some(change) if change.args().is_ok_and(|args| args.name().starts_with(self.prefix)) => break,
                    Some(_) => continue,
                    None => return None,
                },
            }
        }
        let at = Instant::now();
        async_io::Timer::after(SETTLE).await;
        while let Some(Some(signal)) = self.signals.next().now_or_never() {
            signals.extend(signal.ok());
        }
        Some(Heard { at, signals })
    }
}

pub async fn properties(
    bus: &zbus::Connection,
    name: &str,
    path: &str,
    interface: &str,
) -> Option<Properties> {
    within(bus.call_method(Some(name), path, Some(PROPERTIES), "GetAll", &(interface,)))
        .await
        .ok()?
        .body()
        .deserialize()
        .ok()
}

async fn click(connection: &zbus::Connection, address: &MenuAddress, id: i32) {
    let clicked = within(connection.call_method(
        Some(address.service.as_str()),
        address.path.as_str(),
        Some(DBUSMENU),
        "Event",
        &(id, "clicked", OwnedValue::from(0i32), 0u32),
    ))
    .await;
    if let Err(error) = clicked {
        eprintln!("the menu item was not chosen: {error}");
    }
}

async fn follow(
    connection: zbus::Connection,
    address: MenuAddress,
    show: impl Fn(Vec<AppMenu>),
    wake: UnboundedSender<Wake>,
    mut wakes: UnboundedReceiver<Wake>,
) -> zbus::Result<()> {
    let menu: zbus::Proxy<'static> = zbus::proxy::Builder::new(&connection)
        .destination(address.service.clone())?
        .path(address.path.clone())?
        .interface(DBUSMENU)?
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    let owners = zbus::fdo::DBusProxy::new(&connection)
        .await?
        .receive_name_owner_changed_with_args(&[(0, address.service.as_str())])
        .await?;
    let _owners = forward(&connection, owners.map(|_| Wake::Changed(None)), &wake);
    let signals = menu.receive_all_signals().await?;
    let _signals = forward(&connection, signals.map(|signal| changed(&signal)), &wake);
    let mut revision = 0;
    let mut prepared = Vec::new();
    show(fetch(&menu, &mut revision, &mut prepared).await);
    while let Some(next) = wakes.next().await {
        let mut stale = wake_is_stale(&menu, next, revision, &mut prepared).await;
        async_io::Timer::after(DEBOUNCE).await;
        while let Some(Some(next)) = wakes.next().now_or_never() {
            stale |= wake_is_stale(&menu, next, revision, &mut prepared).await;
        }
        if stale {
            show(fetch(&menu, &mut revision, &mut prepared).await);
        }
    }
    Ok(())
}

fn changed(signal: &zbus::Message) -> Wake {
    let header = signal.header();
    match header.member().map(|member| member.as_str()) {
        Some("LayoutUpdated") => Wake::Changed(
            signal
                .body()
                .deserialize::<(u32, i32)>()
                .ok()
                .map(|(revision, _)| revision),
        ),
        _ => Wake::Changed(None),
    }
}

async fn wake_is_stale(
    menu: &zbus::Proxy<'_>,
    wake: Wake,
    revision: u32,
    prepared: &mut Vec<i32>,
) -> bool {
    match wake {
        Wake::Changed(Some(sent)) => sent > revision,
        Wake::Changed(None) => true,
        Wake::Open(id) => about_to_show(menu, id).await,
        Wake::PrepareAll => prepare_all(menu, prepared).await,
        Wake::Activate(..) => false,
    }
}

async fn prepare_all(menu: &zbus::Proxy<'_>, prepared: &mut Vec<i32>) -> bool {
    let mut sent = false;
    for _ in 0..PREPARE_ROUNDS {
        let layout: zbus::Result<DbusMenuLayout> =
            within(menu.call("GetLayout", &(0i32, -1i32, Vec::<String>::new()))).await;
        let Ok((_, root)) = layout else {
            break;
        };
        let mut fresh = Vec::new();
        submenu_ids(root, &mut fresh);
        fresh.retain(|id| !prepared.contains(id));
        if fresh.is_empty() {
            break;
        }
        join_all(fresh.iter().map(|id| about_to_show(menu, *id))).await;
        prepared.extend(fresh);
        sent = true;
    }
    sent
}

async fn about_to_show(menu: &zbus::Proxy<'_>, id: i32) -> bool {
    within(menu.call::<_, _, bool>("AboutToShow", &(id,)))
        .await
        .unwrap_or(false)
}

fn forward(
    connection: &zbus::Connection,
    mut stream: impl Stream<Item = Wake> + Unpin + Send + 'static,
    wake: &UnboundedSender<Wake>,
) -> zbus::Task<()> {
    let wake = wake.clone();
    connection.executor().spawn(
        async move {
            while let Some(next) = stream.next().await {
                let _ = wake.unbounded_send(next);
            }
        },
        "menubar-signals",
    )
}

async fn top_level(menu: &zbus::Proxy<'_>, revision: &mut u32) -> Vec<LayoutItem> {
    let layout: zbus::Result<DbusMenuLayout> =
        within(menu.call("GetLayout", &(0i32, -1i32, Vec::<String>::new()))).await;
    let Ok((fetched, (_, _, children))) = layout else {
        return Vec::new();
    };
    *revision = fetched;
    children
        .into_iter()
        .filter_map(|child| child.try_into().ok())
        .collect()
}

async fn fetch(
    menu: &zbus::Proxy<'_>,
    revision: &mut u32,
    prepared: &mut Vec<i32>,
) -> Vec<AppMenu> {
    let mut top = top_level(menu, revision).await;
    let fresh: Vec<i32> = top
        .iter()
        .map(|(id, ..)| *id)
        .filter(|id| !prepared.contains(id))
        .collect();
    if !fresh.is_empty() {
        join_all(fresh.iter().map(|id| about_to_show(menu, *id))).await;
        prepared.extend(fresh);
        top = top_level(menu, revision).await;
    }
    top.into_iter().filter_map(app_menu).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_gives_its_own_menu_address_is_not_followed_by_its_gtk_menus() {
        let gtk = GtkAddress {
            bus_name: ":1.26".to_owned(),
            menubar: "/org/appmenu/gtk/window/menus/menubar/2".to_owned(),
            ..GtkAddress::default()
        };
        let own = MenuAddress {
            service: ":1.26".to_owned(),
            path: "/com/canonical/menu/0".to_owned(),
        };
        assert!(gtk_followed(&own, &gtk) == GtkAddress::default());
        assert!(gtk_followed(&MenuAddress::default(), &gtk) == gtk);
    }
}
