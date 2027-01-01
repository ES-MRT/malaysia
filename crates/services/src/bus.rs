use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

use freya_core::prelude::*;
use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::future::{Either, select};
use futures_util::{FutureExt, StreamExt};
use zbus::blocking::Connection;
use zbus::fdo::DBusProxy;
use zbus::message::Type;
use zbus::names::BusName;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{MatchRule, Message, MessageStream};

pub type Properties = HashMap<String, OwnedValue>;
pub(crate) type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;

const OBJECT_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
pub const SETTLE: Duration = Duration::from_millis(120);
const RETRY: Duration = Duration::from_secs(1);
const METHOD_TIMEOUT: Duration = Duration::from_secs(25);
const PROMPT_TIMEOUT: Duration = Duration::from_secs(120);
pub(crate) const QUEUED: usize = 4096;

#[derive(Clone, PartialEq)]
pub enum Feed<T> {
    Loading,
    Missing,
    Ready(T),
}

#[derive(PartialEq)]
pub struct Live<T: 'static> {
    pub feed: State<Feed<T>>,
    started: State<bool>,
}

impl<T> Clone for Live<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Live<T> {}

thread_local! {
    static LIVES: RefCell<HashMap<TypeId, Box<dyn Any>>> = RefCell::default();
}

pub fn use_live<T: 'static>() -> Live<T> {
    use_hook(live)
}

pub fn live<T: 'static>() -> Live<T> {
    LIVES.with_borrow_mut(|lives| {
        let live = lives.entry(TypeId::of::<T>()).or_insert_with(|| {
            Box::new(Live::<T> {
                feed: State::create_global(Feed::Loading),
                started: State::create_global(false),
            })
        });
        *live
            .downcast_ref::<Live<T>>()
            .expect("lives are keyed by their type")
    })
}

impl<T: Send + PartialEq + 'static> Live<T> {
    pub fn start(self, follow: impl FnOnce(UnboundedSender<Feed<T>>) + Send + 'static) {
        if let Some(sender) = self.listen() {
            std::thread::spawn(move || follow(sender));
        }
    }

    pub fn start_awaited<W: FnMut()>(
        self,
        follow: impl FnOnce() -> W + Send + 'static,
        mut read: impl FnMut() -> T + Send + 'static,
    ) {
        self.start(move |sender| {
            let mut wait = follow();
            while sender.unbounded_send(Feed::Ready(read())).is_ok() {
                wait();
            }
        });
    }

    pub fn listen(mut self) -> Option<UnboundedSender<Feed<T>>> {
        if *self.started.peek() {
            return None;
        }
        self.started.set(true);
        let (sender, mut feeds) = unbounded();
        let mut feed = self.feed;
        spawn_global(async move {
            while let Some(next) = feeds.next().await {
                feed.set_if_modified(next);
            }
        });
        Some(sender)
    }
}

pub fn system() -> zbus::Result<Connection> {
    static SYSTEM: OnceLock<Connection> = OnceLock::new();
    if let Some(bus) = SYSTEM.get() {
        return Ok(bus.clone());
    }
    let bus = zbus::blocking::connection::Builder::system()?
        .method_timeout(METHOD_TIMEOUT)
        .build()?;
    Ok(SYSTEM.get_or_init(|| bus).clone())
}

pub fn session() -> zbus::Result<Connection> {
    static SESSION: OnceLock<Connection> = OnceLock::new();
    if let Some(bus) = SESSION.get() {
        return Ok(bus.clone());
    }
    let bus = zbus::blocking::connection::Builder::session()?
        .method_timeout(PROMPT_TIMEOUT)
        .build()?;
    Ok(SESSION.get_or_init(|| bus).clone())
}

#[derive(Clone, Copy, PartialEq)]
pub enum Presence {
    Missing,
    Active,
    Inactive,
}

pub fn presence(bus: &Connection, name: &str) -> zbus::Result<Presence> {
    let dbus = zbus::blocking::fdo::DBusProxy::new(bus)?;
    if dbus.name_has_owner(BusName::try_from(name)?)? {
        return Ok(Presence::Active);
    }
    let activatable = dbus.list_activatable_names()?;
    Ok(
        match activatable.iter().any(|known| known.as_str() == name) {
            true => Presence::Inactive,
            false => Presence::Missing,
        },
    )
}

pub fn run<R: Send + 'static>(
    job: impl FnOnce(&Connection) -> zbus::Result<R> + Send + 'static,
    done: impl FnOnce(zbus::Result<R>) + 'static,
) {
    run_on(system, job, done);
}

pub fn run_in_background<R: Send + 'static>(
    job: impl FnOnce() -> R + Send + 'static,
    done: impl FnOnce(R) + 'static,
) {
    let result = on_a_thread(job);
    spawn_in_window(async move {
        if let Ok(result) = result.await {
            done(result);
        }
    });
}

pub fn run_on<R: Send + 'static>(
    bus: fn() -> zbus::Result<Connection>,
    job: impl FnOnce(&Connection) -> zbus::Result<R> + Send + 'static,
    done: impl FnOnce(zbus::Result<R>) + 'static,
) {
    run_in_background(move || bus().and_then(|bus| job(&bus)), done);
}

pub fn run_authorized<R: Send + 'static>(
    job: impl FnOnce(&Connection) -> zbus::Result<R> + Send + 'static,
    done: impl FnOnce(zbus::Result<R>) + 'static,
) {
    run_while_shown(move || Connection::system().and_then(|bus| job(&bus)), done);
}

pub fn run_while_shown<R: Send + 'static>(
    job: impl FnOnce() -> R + Send + 'static,
    done: impl FnOnce(R) + 'static,
) {
    let result = on_a_thread(job);
    spawn(async move {
        if let Ok(result) = result.await {
            done(result);
        }
    });
}

pub fn on_a_thread<R: Send + 'static>(
    job: impl FnOnce() -> R + Send + 'static,
) -> futures_channel::oneshot::Receiver<R> {
    let (sender, result) = futures_channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = sender.send(job());
    });
    result
}

pub fn report<R>(action: &'static str) -> impl FnOnce(zbus::Result<R>) {
    move |result| {
        if let Err(error) = result {
            eprintln!("{action}: {error}");
        }
    }
}

pub(crate) fn follow<T>(
    name: &'static str,
    read: impl FnMut(&Connection, &[Message]) -> zbus::Result<T>,
    sender: UnboundedSender<Feed<T>>,
) {
    follow_on(system(), name, read, sender);
}

pub(crate) fn follow_on<T>(
    bus: zbus::Result<Connection>,
    name: &'static str,
    mut read: impl FnMut(&Connection, &[Message]) -> zbus::Result<T>,
    sender: UnboundedSender<Feed<T>>,
) {
    let send = |feed| sender.unbounded_send(feed).is_ok();
    let Ok(bus) = bus else {
        send(Feed::Missing);
        return;
    };
    async_io::block_on(async {
        let Ok(dbus) = DBusProxy::new(bus.inner()).await else {
            send(Feed::Missing);
            return;
        };
        let Ok(mut owners) = dbus
            .receive_name_owner_changed_with_args(&[(0, name)])
            .await
        else {
            send(Feed::Missing);
            return;
        };
        let mut starts = true;
        loop {
            let watched = async {
                let owner = owner(&dbus, name, std::mem::take(&mut starts)).await?;
                let rule = MatchRule::builder()
                    .msg_type(Type::Signal)
                    .sender(owner.as_str())?
                    .build();
                let mut signals =
                    MessageStream::for_match_rule(rule, bus.inner(), Some(QUEUED)).await?;
                let mut batch = Vec::new();
                loop {
                    if !send(Feed::Ready(read(&bus, &batch)?)) {
                        return Ok(());
                    }
                    batch.clear();
                    match select(signals.next(), owners.next()).await {
                        Either::Left((Some(Ok(message)), _)) => batch.push(message),
                        Either::Right((Some(change), _))
                            if change.args().is_ok_and(|args| {
                                args.new_owner()
                                    .as_ref()
                                    .is_some_and(|new_owner| new_owner.as_str() == owner)
                            }) => {}
                        _ => return Err(zbus::Error::InvalidReply),
                    }
                    async_io::Timer::after(SETTLE).await;
                    while let Some(Some(Ok(message))) = signals.next().now_or_never() {
                        batch.push(message);
                    }
                }
            };
            let result: zbus::Result<()> = watched.await;
            if result.is_ok() || !send(Feed::Missing) {
                return;
            }
            match BusName::try_from(name) {
                Ok(bus_name) if dbus.get_name_owner(bus_name.clone()).await.is_ok() => {
                    async_io::Timer::after(RETRY).await;
                }
                _ => _ = owners.next().await,
            }
        }
    });
}

async fn owner(dbus: &DBusProxy<'_>, name: &'static str, starts: bool) -> zbus::Result<String> {
    let bus_name = BusName::try_from(name)?;
    if let Ok(owner) = dbus.get_name_owner(bus_name.clone()).await {
        return Ok(owner.to_string());
    }
    if starts {
        dbus.start_service_by_name(name.try_into()?, 0).await?;
    }
    Ok(dbus.get_name_owner(bus_name).await?.to_string())
}

pub(crate) fn managed_objects(
    bus: &Connection,
    service: &str,
    path: &str,
) -> zbus::Result<Objects> {
    bus.call_method(
        Some(service),
        path,
        Some(OBJECT_MANAGER),
        "GetManagedObjects",
        &(),
    )?
    .body()
    .deserialize()
}

pub(crate) fn properties(
    bus: &Connection,
    service: &str,
    path: &str,
    interface: &str,
) -> zbus::Result<Properties> {
    bus.call_method(
        Some(service),
        path,
        Some(PROPERTIES),
        "GetAll",
        &(interface,),
    )?
    .body()
    .deserialize()
}

pub fn set(
    bus: &Connection,
    service: &str,
    path: &str,
    interface: &str,
    property: &str,
    value: impl Into<zbus::zvariant::Value<'static>>,
) -> zbus::Result<()> {
    bus.call_method(
        Some(service),
        path,
        Some(PROPERTIES),
        "Set",
        &(interface, property, value.into()),
    )
    .map(drop)
}

pub fn call_authorized<B, R>(
    bus: &Connection,
    service: &str,
    path: &str,
    interface: &str,
    method: &str,
    body: &B,
) -> zbus::Result<R>
where
    B: zbus::export::serde::Serialize + zbus::zvariant::DynamicType,
    R: for<'d> zbus::zvariant::DynamicDeserialize<'d> + Default,
{
    let proxy = zbus::blocking::Proxy::new(bus, service, path, interface)?;
    let flags = zbus::proxy::MethodFlags::AllowInteractiveAuth.into();
    Ok(proxy
        .call_with_flags(method, flags, body)?
        .unwrap_or_default())
}

pub fn get<T: TryFrom<OwnedValue>>(properties: &Properties, key: &str) -> Option<T> {
    properties.get(key)?.try_clone().ok()?.try_into().ok()
}

pub fn detach(job: impl FnOnce(&Connection) -> zbus::Result<()> + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(error) = system().and_then(|bus| job(&bus)) {
            eprintln!("{error}");
        }
    });
}
