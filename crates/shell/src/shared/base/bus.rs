use std::future::Future;
use std::pin::pin;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use bk::extension::connection;
use config::Change;
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_util::future::select;
use futures_util::{FutureExt, StreamExt};
use services::bus::{Properties, SETTLE};
use zbus::{MatchRule, MessageStream};

const DBUS: &str = "org.freedesktop.DBus";
pub(crate) const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const CALL_TIMEOUT: Duration = Duration::from_millis(500);

pub(crate) fn domain_changes(domain: &'static str) -> UnboundedReceiver<()> {
    let (changed, changes) = unbounded();
    config::subscribe(move |change| {
        if matches!(change, Change::Keys { domain: changed_domain, .. } if changed_domain == domain)
        {
            let _ = changed.unbounded_send(());
        }
    });
    changes
}

pub(crate) struct Requests<T>(Mutex<Vec<UnboundedSender<T>>>);

impl<T> Requests<T> {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    pub(crate) fn receiver(&self) -> UnboundedReceiver<T> {
        let (sender, receiver) = unbounded();
        let mut senders = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        senders.push(sender);
        receiver
    }

    pub(crate) fn send(&self, request: T) {
        let mut senders = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        senders.retain(|sender| !sender.is_closed());
        if let Some(newest) = senders.last() {
            let _ = newest.unbounded_send(request);
        }
    }

    pub(crate) fn send_all(&self, request: T)
    where
        T: Clone,
    {
        let mut senders = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        senders.retain(|sender| sender.unbounded_send(request.clone()).is_ok());
    }
}

pub fn session() -> zbus::Result<zbus::blocking::Connection> {
    async_io::block_on(connection()).map(zbus::blocking::Connection::from)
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
    owners: MessageStream,
}

pub struct Heard {
    pub at: Instant,
    pub signals: Vec<zbus::Message>,
}

impl Named {
    pub async fn follow(
        bus: &zbus::Connection,
        path: &'static str,
        prefix: &'static str,
    ) -> zbus::Result<Named> {
        let signals = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .path(path)?
            .build();
        let owners = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(DBUS)?
            .member("NameOwnerChanged")?
            .arg0ns(prefix.trim_end_matches('.'))?
            .build();
        Ok(Named {
            signals: MessageStream::for_match_rule(signals, bus, None).await?,
            owners: MessageStream::for_match_rule(owners, bus, None).await?,
        })
    }

    pub async fn changed(&mut self) -> Option<Heard> {
        let mut signals = Vec::new();
        futures_util::select! {
            signal = self.signals.next().fuse() => signals.extend(signal?.ok()),
            change = self.owners.next().fuse() => _ = change?,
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
