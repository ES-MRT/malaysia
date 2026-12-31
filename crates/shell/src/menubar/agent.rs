use futures_channel::mpsc::UnboundedSender;
use services::bus::Feed;
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::OwnedValue;

use crate::shared::base::bus::session;

const NAME: &str = "org.malaysia.AgentInput";
const PATH: &str = "/org/malaysia/AgentInput";
const INTERFACE: &str = "org.malaysia.AgentInput1";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct AgentControl(pub(super) bool);

pub(super) fn watch(sender: UnboundedSender<Feed<AgentControl>>) {
    let Ok(bus) = session() else {
        let _ = sender.unbounded_send(Feed::Missing);
        return;
    };
    let changes = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .path(PATH)
        .ok()
        .and_then(|rule| rule.arg(0, INTERFACE).ok())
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

fn read(bus: &Connection) -> Feed<AgentControl> {
    bus.call_method(
        Some(NAME),
        PATH,
        Some(PROPERTIES),
        "Get",
        &(INTERFACE, "Controlled"),
    )
    .ok()
    .and_then(|reply| reply.body().deserialize::<OwnedValue>().ok())
    .and_then(|value| bool::try_from(value).ok())
    .map_or(Feed::Missing, |controlled| {
        Feed::Ready(AgentControl(controlled))
    })
}

pub(super) fn release() {
    std::thread::spawn(|| {
        let released = session().and_then(|bus| {
            bus.call_method(Some(NAME), PATH, Some(INTERFACE), "Release", &())
                .map(drop)
        });
        if let Err(error) = released {
            eprintln!("the agent kept the pointer: {error}");
        }
    });
}
