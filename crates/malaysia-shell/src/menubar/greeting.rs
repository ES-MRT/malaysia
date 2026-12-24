use ctdesign::Rgba;
use cursetools::bus::{Feed, use_live};
use cursetools::nm::{self, Nm};
use freya_core::prelude::*;
use futures_channel::mpsc::UnboundedSender;
use torin::prelude::{Direction, Size};
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::names::BusName;

use super::bus::session;
use super::status::{Glyph, Opened, StatusItem};
use super::wifi;
use crate::greetings::NAME;
use crate::localize::tr;

const KEYBOARD: &[u8] = include_bytes!("symbols/bar-keyboard.svg");

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Greeting(pub(super) bool);

pub(super) fn watch(sender: UnboundedSender<Feed<Greeting>>) {
    let Ok(bus) = session() else {
        let _ = sender.unbounded_send(Feed::Missing);
        return;
    };
    let changes = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.DBus")
        .and_then(|rule| rule.member("NameOwnerChanged"))
        .and_then(|rule| rule.arg(0, NAME))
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

fn read(bus: &Connection) -> Feed<Greeting> {
    let owned = zbus::blocking::fdo::DBusProxy::new(bus)
        .ok()
        .zip(BusName::try_from(NAME).ok())
        .and_then(|(proxy, name)| proxy.name_has_owner(name).ok())
        .unwrap_or(false);
    Feed::Ready(Greeting(owned))
}

fn input_source() -> String {
    let layout = std::env::var("XKB_DEFAULT_LAYOUT").unwrap_or_default();
    let layout = layout.split(',').next().unwrap_or_default();
    let layout = if layout.is_empty() { "us" } else { layout };
    tr!("input-source", layout = layout.to_owned()).to_string()
}

#[derive(PartialEq)]
pub(super) struct Minimal {
    pub(super) opened: Opened,
    pub(super) ink: Rgba,
    pub(super) pill: Rgba,
}

impl Component for Minimal {
    fn render(&self) -> impl IntoElement {
        let nm = use_live::<Nm>();
        use_hook(move || nm.start(nm::watch));
        let Minimal { opened, ink, pill } = *self;
        let item = |id: &str, glyph: Glyph, label: Option<String>, alt: String| {
            StatusItem {
                id: id.to_owned(),
                glyph: Some(glyph),
                label,
                alt,
                ink,
                pill,
                opened,
                switches_on_hover: false,
                summoned: None,
                capsule: None,
                open: Callback::new(|_| None),
            }
            .into_element()
        };
        let wifi = match &*nm.feed.read() {
            Feed::Ready(shown) if shown.wifi.is_some() => Some(item(
                "wifi",
                wifi::glyph(shown),
                None,
                tr!("wifi").to_owned(),
            )),
            _ => None,
        };
        rect()
            .height(Size::fill())
            .direction(Direction::Horizontal)
            .child(item(
                "input-source",
                Glyph::Svg(KEYBOARD),
                Some(input_source()),
                tr!("input-source-menu").to_owned(),
            ))
            .maybe_child(wifi)
    }
}
