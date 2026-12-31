use bk::platform::PopupHandle;
use futures_channel::mpsc::UnboundedSender;
use services::bus::Feed;
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::OwnedValue;

use crate::screenshot::{CAPTURE, CAPTURE_INTERFACE, CAPTURE_PATH};
use crate::shared::base::bus::session;

const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Capturing(pub(crate) Vec<String>);

pub(crate) fn watch(sender: UnboundedSender<Feed<Capturing>>) {
    let Ok(bus) = session() else {
        let _ = sender.unbounded_send(Feed::Missing);
        return;
    };
    let changes = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .path(CAPTURE_PATH)
        .ok()
        .and_then(|rule| rule.arg(0, CAPTURE_INTERFACE).ok())
        .and_then(|rule| MessageIterator::for_match_rule(rule.build(), &bus, None).ok());
    if sender.unbounded_send(read(&bus)).is_err() {
        return;
    }
    for _ in changes.into_iter().flatten() {
        if sender.unbounded_send(read(&bus)).is_err() {
            return;
        }
    }
}

fn read(bus: &Connection) -> Feed<Capturing> {
    bus.call_method(
        Some(CAPTURE),
        CAPTURE_PATH,
        Some(PROPERTIES),
        "Get",
        &(CAPTURE_INTERFACE, "Capturing"),
    )
    .ok()
    .and_then(|reply| reply.body().deserialize::<OwnedValue>().ok())
    .and_then(|value| Vec::try_from(value).ok())
    .map_or(Feed::Missing, |programs| Feed::Ready(Capturing(programs)))
}

pub(crate) fn stop() {
    std::thread::spawn(|| {
        let stopped = session().and_then(|bus| {
            bus.call_method(
                Some(CAPTURE),
                CAPTURE_PATH,
                Some(CAPTURE_INTERFACE),
                "Stop",
                &(),
            )
            .map(drop)
        });
        if let Err(error) = stopped {
            eprintln!("the screen is still recorded: {error}");
        }
    });
}

pub(crate) fn open_toolbar() {
    PopupHandle::get().close();
    std::thread::spawn(|| {
        if let Err(error) = crate::screenshot::open() {
            eprintln!("the Screenshot toolbar did not open: {error}");
        }
    });
}
