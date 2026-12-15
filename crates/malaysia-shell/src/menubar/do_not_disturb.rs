use cursetools::bus::Feed;
use futures_channel::mpsc::UnboundedSender;
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::{OwnedValue, Value};

use super::bus::session;
use super::status_menu::Row;
use crate::localize::tr;
use crate::notifications::{NAME, PATH};

const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const PROPERTY: &str = "DoNotDisturb";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct DoNotDisturb(pub(super) bool);

pub(super) fn watch(sender: UnboundedSender<Feed<DoNotDisturb>>) {
    let Ok(bus) = session() else {
        let _ = sender.unbounded_send(Feed::Missing);
        return;
    };
    let changes = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .path(PATH)
        .and_then(|rule| rule.interface(PROPERTIES))
        .ok()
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

fn read(bus: &Connection) -> Feed<DoNotDisturb> {
    bus.call_method(Some(NAME), PATH, Some(PROPERTIES), "Get", &(NAME, PROPERTY))
        .ok()
        .and_then(|reply| reply.body().deserialize::<OwnedValue>().ok())
        .and_then(|value| bool::try_from(value).ok())
        .map_or(Feed::Missing, |on| Feed::Ready(DoNotDisturb(on)))
}

fn set(on: bool) {
    std::thread::spawn(move || {
        let set = session().and_then(|bus| {
            bus.call_method(
                Some(NAME),
                PATH,
                Some(PROPERTIES),
                "Set",
                &(NAME, PROPERTY, Value::from(on)),
            )
            .map(drop)
        });
        if let Err(error) = set {
            eprintln!("Do Not Disturb was not changed: {error}");
        }
    });
}

pub(super) fn rows(DoNotDisturb(on): DoNotDisturb) -> Vec<Row> {
    vec![
        Row::Header(tr!("focus").to_owned()),
        Row::Title {
            label: tr!("do-not-disturb").to_owned(),
            on,
            toggle: freya_core::prelude::Callback::new(set),
        },
    ]
}
