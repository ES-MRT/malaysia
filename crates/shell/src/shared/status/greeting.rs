use std::rc::Rc;

use config::{Keyboard, MenuBar};
use ctdesign::Rgba;
use freya_core::prelude::*;
use futures_channel::mpsc::UnboundedSender;
use services::bus::{Feed, use_live};
use services::keyboards;
use services::nm::{self, Nm};
use services::power::{self, Profiles, Supply};
use torin::prelude::{Direction, Size};
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::names::BusName;

use super::{battery, wifi};
use crate::localize::tr;
use crate::shared::base::bus::session;
use crate::shared::look::glyph::Glyph;
use crate::shared::orders::GREETINGS;
use crate::shared::status::item::{Opened, StatusItem};

const KEYBOARD: &[u8] = include_bytes!("symbols/bar-keyboard.svg");

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Greeting(pub(crate) bool);

pub(crate) fn watch(sender: UnboundedSender<Feed<Greeting>>) {
    let Ok(bus) = session() else {
        let _ = sender.unbounded_send(Feed::Missing);
        return;
    };
    let changes = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.DBus")
        .and_then(|rule| rule.member("NameOwnerChanged"))
        .and_then(|rule| rule.arg(0, GREETINGS))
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
        .zip(BusName::try_from(GREETINGS).ok())
        .and_then(|(proxy, name)| proxy.name_has_owner(name).ok())
        .unwrap_or(false);
    Feed::Ready(Greeting(owned))
}

fn name_of(sources: &[String], chosen: usize) -> String {
    let source = sources.get(chosen).or(sources.first());
    let layout = source.and_then(|source| source.split('(').next());
    tr!("input-source", layout = layout.unwrap_or("us").to_owned()).to_string()
}

#[derive(PartialEq)]
pub(crate) struct Minimal {
    pub(crate) opened: Opened,
    pub(crate) ink: Rgba,
    pub(crate) pill: Rgba,
    pub(crate) input_source: usize,
}

impl Component for Minimal {
    fn render(&self) -> impl IntoElement {
        let nm = use_live::<Nm>();
        let supply = use_live::<Supply>();
        let profiles = use_live::<Profiles>();
        use_hook(move || {
            nm.start(nm::watch);
            supply.start(power::watch_supply);
            profiles.start(power::watch_profiles);
        });
        let (sources, percentage) = use_hook(|| {
            (
                Rc::new(keyboards::in_use(&Keyboard::load())),
                MenuBar::load().battery_percentage,
            )
        });
        let Minimal {
            opened,
            ink,
            pill,
            input_source,
        } = *self;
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
        let battery = match &*supply.feed.read() {
            Feed::Ready(shown) => battery::in_bar(shown, &profiles.feed.read(), ink, percentage),
            _ => None,
        };
        let battery = battery.map(|glyph| item("battery", glyph, None, tr!("battery").to_owned()));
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
                Some(name_of(&sources, input_source)),
                tr!("input-source-menu").to_owned(),
            ))
            .maybe_child(battery)
            .maybe_child(wifi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_input_menu_names_the_source_that_types_and_not_its_variant() {
        let sources = ["us(intl)", "es"].map(str::to_owned);
        let name = |layout: &str| tr!("input-source", layout = layout.to_owned()).to_string();
        assert_eq!(name_of(&sources, 0), name("us"));
        assert_eq!(name_of(&sources, 1), name("es"));
        assert_eq!(name_of(&sources, 9), name("us"));
        assert_eq!(name_of(&[], 0), name("us"));
    }
}
