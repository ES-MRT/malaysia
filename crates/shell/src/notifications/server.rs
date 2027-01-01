use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender};
use futures_channel::oneshot;
use futures_util::StreamExt;
use zbus::connection::Builder;
use zbus::fdo::{DBusProxy, RequestNameFlags, RequestNameReply};
use zbus::message::Header;
use zbus::names::{BusName, UniqueName};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedValue;

use design::NOTIFICATION_ICON;
use services::software_update::finished;

use super::store::{Alert, Notification, Picture, Raw, plain_text};
use crate::localize::tr;
use crate::shared::base::apps::{App, themed_icon};
use crate::shared::base::thumbnails::{MAX_PICTURE_BYTES, file_within};
use crate::shared::cards::usage::locked;
use crate::shared::orders::{FREEDESKTOP_NOTIFICATIONS, Listed, NOTIFICATIONS, notify};

pub const EXPIRED: u32 = 1;
pub const DISMISSED: u32 = 2;
pub const UNDEFINED: u32 = 4;
const CLOSED_BY_CALL: u32 = 3;
const CAPABILITIES: [&str; 6] = [
    "actions",
    "body",
    "body-markup",
    "icon-static",
    "inline-reply",
    "persistence",
];
const PICTURE_HINTS: [&str; 3] = ["image-data", "image_data", "icon_data"];
const PICTURE_PATH_HINTS: [&str; 2] = ["image-path", "image_path"];
const PICTURE_SIDE: usize = 2 * NOTIFICATION_ICON as usize;
const CRITICAL: u8 = 2;
const LONGEST_LINE: usize = 512;
const LONGEST_BODY: usize = 4096;
const MOST_ACTIONS: usize = 16;

pub enum Incoming {
    Posted(Box<Notification>, i32),
    Closed(u32),
    Cleared(u32),
    Toggle,
    Open,
    Close,
    Listed(oneshot::Sender<Vec<Listed>>),
}

pub enum Reply {
    Closed(u32, u32),
    Invoked(u32, String),
    Replied(u32, String),
    Alerted(Box<Notification>),
    BannerShown { over_lock: bool },
}

#[derive(Clone, Default)]
struct Senders(Arc<Mutex<HashMap<u32, UniqueName<'static>>>>);

impl Senders {
    fn lock(&self) -> MutexGuard<'_, HashMap<u32, UniqueName<'static>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn of(&self, reply: &Reply) -> Option<UniqueName<'static>> {
        match reply {
            Reply::Closed(id, _) => self.lock().remove(id),
            Reply::Invoked(id, _) | Reply::Replied(id, _) => self.lock().get(id).cloned(),
            Reply::Alerted(_) | Reply::BannerShown { .. } => None,
        }
    }
}

struct Freedesktop {
    next_id: Arc<AtomicU32>,
    senders: Senders,
    incoming: UnboundedSender<Incoming>,
}

impl Freedesktop {
    async fn is_of_another_app(
        &self,
        id: u32,
        caller: &Header<'_>,
        connection: &zbus::Connection,
    ) -> bool {
        let sender = self.senders.lock().get(&id).cloned();
        let Some(sender) = sender.filter(|sender| caller.sender() != Some(sender)) else {
            return false;
        };
        let Ok(bus) = DBusProxy::new(connection).await else {
            return true;
        };
        bus.name_has_owner(sender.into()).await.unwrap_or(true)
    }
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Freedesktop {
    #[allow(clippy::too_many_arguments)]
    async fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> u32 {
        let id = match replaces_id {
            issued
                if (1..self.next_id.load(Ordering::Relaxed)).contains(&issued)
                    && !self.is_of_another_app(issued, &header, connection).await =>
            {
                issued
            }
            _ => self.next_id.fetch_add(1, Ordering::Relaxed),
        };
        let app_name = shortened(app_name, LONGEST_LINE);
        let app = text(&hints, "desktop-entry")
            .and_then(|id| App::find(&id).or_else(|| App::find(services::apps::app_id(&id))))
            .or_else(|| App::find(&app_name));
        let icon = app.as_ref().and_then(App::icon);
        let sent = icon_file(&app_icon);
        let mut hints = hints;
        let picture = picture(&mut hints)
            .or_else(|| icon.as_ref().and(sent.clone()).map(Picture::File))
            .filter(|picture| !matches!((picture, &icon), (Picture::File(path), Some(icon)) if path == icon));
        let notification = Notification {
            id,
            app_id: app
                .as_ref()
                .map_or_else(|| app_name.clone(), |app| app.id.clone()),
            app_name: app.as_ref().map_or(app_name, |app| app.name.clone()),
            icon: icon.or(sent),
            picture,
            summary: shortened(summary, LONGEST_LINE),
            body: plain_text(&shortened(body, LONGEST_BODY)),
            actions: actions
                .into_iter()
                .take(MOST_ACTIONS)
                .map(|action| shortened(action, LONGEST_LINE))
                .collect(),
            posted: now(),
            post: 0,
            critical: hints
                .get("urgency")
                .and_then(|value| u8::try_from(value).ok())
                == Some(CRITICAL),
            resident: flag(&hints, "resident"),
            reply_placeholder: shortened(
                text(&hints, "x-kde-reply-placeholder-text").unwrap_or_default(),
                LONGEST_LINE,
            ),
            alert: Alert::Temporary,
            kept: !flag(&hints, "transient"),
            grouped: true,
            sounds: !flag(&hints, "suppress-sound"),
        };
        if let Some(sender) = header.sender() {
            self.senders.lock().insert(id, sender.to_owned());
        }
        let posted = Incoming::Posted(Box::new(notification), expire_timeout);
        let _ = self.incoming.unbounded_send(posted);
        id
    }

    async fn close_notification(
        &self,
        id: u32,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) {
        if !self.is_of_another_app(id, &header, connection).await {
            let _ = self.incoming.unbounded_send(Incoming::Closed(id));
        }
    }

    fn get_capabilities(&self) -> Vec<&'static str> {
        CAPABILITIES.to_vec()
    }

    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("Malaysia", "Malaysia", env!("CARGO_PKG_VERSION"), "1.3")
    }

    #[zbus(signal)]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(emitter: &SignalEmitter<'_>, id: u32, key: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn notification_replied(
        emitter: &SignalEmitter<'_>,
        id: u32,
        text: &str,
    ) -> zbus::Result<()>;
}

struct Center {
    incoming: UnboundedSender<Incoming>,
}

#[zbus::interface(name = "org.malaysia.Notifications")]
impl Center {
    fn toggle(&self) {
        let _ = self.incoming.unbounded_send(Incoming::Toggle);
    }

    fn open(&self) {
        let _ = self.incoming.unbounded_send(Incoming::Open);
    }

    fn close(&self) {
        let _ = self.incoming.unbounded_send(Incoming::Close);
    }

    fn dismiss(&self, id: u32) {
        let _ = self.incoming.unbounded_send(Incoming::Cleared(id));
    }

    async fn list(&self) -> Vec<Listed> {
        let (reply, listed) = oneshot::channel();
        let _ = self.incoming.unbounded_send(Incoming::Listed(reply));
        listed.await.unwrap_or_default()
    }

    #[zbus(signal)]
    async fn alerted(
        emitter: &SignalEmitter<'_>,
        app_id: &str,
        app_name: &str,
        icon: &str,
        summary: &str,
        body: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn banner_shown(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

fn tell_finished_update() {
    let Some(update) = finished() else {
        return;
    };
    let date = update.date.as_deref().and_then(|date| {
        let mut parts = date.split('-').skip(1).map(str::parse::<u32>);
        Some((parts.next()?.ok()?, parts.next()?.ok()?))
    });
    let body = match date {
        Some((month, day)) => {
            let date = tr!("clock-date", month = month, day = day);
            tr!("update-finished-date", date = date)
        }
        None => tr!("update-finished-new").to_owned(),
    };
    let title = tr!("update-finished", name = update.name.clone());
    let logo = update.logo.unwrap_or_default();
    if let Err(error) = notify(&update.name, &logo, &title, &body) {
        eprintln!("the finished update was not told: {error}");
    }
}

pub async fn serve(
    incoming: UnboundedSender<Incoming>,
    mut replies: UnboundedReceiver<Reply>,
) -> zbus::Result<()> {
    let senders = Senders::default();
    let freedesktop = Freedesktop {
        next_id: Arc::new(AtomicU32::new(1)),
        senders: senders.clone(),
        incoming: incoming.clone(),
    };
    let public = Builder::session()?
        .serve_at(FREEDESKTOP_NOTIFICATIONS.path, freedesktop)?
        .build()
        .await?;
    let owned = public
        .request_name_with_flags(
            FREEDESKTOP_NOTIFICATIONS.name,
            RequestNameFlags::DoNotQueue.into(),
        )
        .await?;
    if owned != RequestNameReply::PrimaryOwner {
        return Err(
            zbus::fdo::Error::AddressInUse(FREEDESKTOP_NOTIFICATIONS.name.to_owned()).into(),
        );
    }
    let private = Builder::session()?
        .serve_at(NOTIFICATIONS.path, Center { incoming })?
        .name(NOTIFICATIONS.name)?
        .build()
        .await?;
    std::thread::spawn(tell_finished_update);
    let apps = SignalEmitter::new(&public, FREEDESKTOP_NOTIFICATIONS.path)?;
    let center = SignalEmitter::new(&private, NOTIFICATIONS.path)?;
    while let Some(reply) = replies.next().await {
        let sender = senders.of(&reply).map(BusName::from);
        let app = sender.map(|sender| apps.clone().set_destination(sender));
        let told = match (reply, app) {
            (Reply::Closed(id, reason), Some(app)) => {
                Freedesktop::notification_closed(&app, id, reason).await
            }
            (Reply::Invoked(id, key), Some(app)) => {
                Freedesktop::action_invoked(&app, id, &key).await
            }
            (Reply::Replied(id, text), Some(app)) => {
                Freedesktop::notification_replied(&app, id, &text).await
            }
            (Reply::Alerted(shown), _) => {
                let icon = shown.icon.as_deref().map(Path::to_string_lossy);
                Center::alerted(
                    &center,
                    &shown.app_id,
                    &shown.app_name,
                    icon.as_deref().unwrap_or_default(),
                    &shown.summary,
                    &shown.body,
                )
                .await
            }
            (Reply::BannerShown { over_lock }, _) => match over_lock || !locked().await {
                true => Center::banner_shown(&center).await,
                false => Ok(()),
            },
            _ => Ok(()),
        };
        if let Err(error) = told {
            eprintln!("An app was not told about its notification: {error}");
        }
    }
    Ok(())
}

pub fn closed_by_call(id: u32) -> Reply {
    Reply::Closed(id, CLOSED_BY_CALL)
}

fn text(hints: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    hints
        .get(key)
        .and_then(|value| String::try_from(value.clone()).ok())
}

fn shortened(mut text: String, longest: usize) -> String {
    text.truncate(text.floor_char_boundary(longest));
    text
}

fn flag(hints: &HashMap<String, OwnedValue>, key: &str) -> bool {
    hints
        .get(key)
        .and_then(|value| bool::try_from(value).ok())
        .unwrap_or(false)
}

fn picture(hints: &mut HashMap<String, OwnedValue>) -> Option<Picture> {
    PICTURE_HINTS
        .iter()
        .find_map(|key| pixels(hints.remove(*key)?))
        .or_else(|| {
            PICTURE_PATH_HINTS
                .iter()
                .find_map(|key| text(hints, key).and_then(|icon| icon_file(&icon)))
                .map(Picture::File)
        })
}

fn pixels(value: OwnedValue) -> Option<Picture> {
    let (width, height, stride, _, bits, channels, bytes) =
        <(i32, i32, i32, bool, i32, i32, Vec<u8>)>::try_from(value).ok()?;
    if bits != 8 {
        return None;
    }
    Raw {
        width: width.try_into().ok()?,
        height: height.try_into().ok()?,
        stride: stride.try_into().ok()?,
        channels: channels.try_into().ok()?,
        bytes: &bytes,
    }
    .shrunk(PICTURE_SIDE)
}

fn icon_file(icon: &str) -> Option<PathBuf> {
    let path = PathBuf::from(icon.strip_prefix("file://").unwrap_or(icon));
    match path.is_absolute() {
        true => file_within(&path, MAX_PICTURE_BYTES).then_some(path),
        false => themed_icon(icon),
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
