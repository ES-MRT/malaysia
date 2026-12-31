use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use bk::symbol::Symbol;
use config::{Change, Focuses, local_minute, subscribe};
use freya_core::prelude::Callback;
use futures_channel::mpsc::UnboundedSender;
use services::bus::Feed;

use crate::localize::tr;
use crate::shared::base::apps::settings_pane;
use crate::shared::feeds::clock::{MINUTE, until_next};
use crate::shared::look::glyph::Glyph;
use crate::shared::status::menu::{Row, Trailing};

const HOUR: i64 = 60 * 60;
const EVENING: u16 = 19 * 60;
const MORNING: u16 = 7 * 60;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FocusOn(pub(crate) Option<&'static str>);

pub(crate) fn watch(sender: UnboundedSender<Feed<FocusOn>>) {
    let (changed, changes) = channel();
    subscribe(move |change| {
        if matches!(change, Change::Keys { domain, .. } if domain == "focus") {
            let _ = changed.send(());
        }
    });
    loop {
        let now = FocusOn(Focuses::load().current());
        if sender.unbounded_send(Feed::Ready(now)).is_err() {
            return;
        }
        if changes.recv_timeout(until_next(MINUTE)) == Err(RecvTimeoutError::Disconnected) {
            std::thread::sleep(Duration::from_secs(60));
        }
    }
}

pub(crate) fn set(kind: Option<&'static str>, until: i64) {
    let stored = match kind {
        Some(kind) => Focuses::turn_on(kind, until),
        None => Focuses::turn_off(),
    };
    if let Err(error) = stored {
        eprintln!("the Focus was not changed: {error}");
    }
}

pub(crate) fn toggled(FocusOn(on): FocusOn) -> Option<&'static str> {
    match on {
        Some(_) => None,
        None => Some(Focuses::DO_NOT_DISTURB),
    }
}

pub(crate) fn glyph(kind: &str) -> Glyph {
    match kind {
        "sleep" => Glyph::Symbol(Symbol::Bed),
        "work" => Glyph::Symbol(Symbol::Briefcase),
        "personal" => Glyph::Symbol(Symbol::Person),
        _ => Glyph::Symbol(Symbol::MoonFill),
    }
}

fn name(kind: &str) -> &'static str {
    match kind {
        "sleep" => tr!("focus-sleep"),
        "work" => tr!("focus-work"),
        "personal" => tr!("focus-personal"),
        _ => tr!("do-not-disturb"),
    }
}

pub(crate) fn rows(FocusOn(on): FocusOn) -> Vec<Row> {
    let mut rows = vec![
        Row::Heading(tr!("focus").to_owned(), String::new()),
        Row::Separator,
    ];
    for kind in Focuses::load().added() {
        let lit = on == Some(kind);
        rows.push(Row::Item {
            leading: Some((glyph(kind), lit)),
            label: name(kind).to_owned(),
            trailing: Trailing::None,
            enabled: true,
            press: Callback::new(move |()| set((!lit).then_some(kind), i64::MAX)),
        });
        if lit {
            let (minute, now) = local_minute();
            let (until, end) = match minute < EVENING {
                true => (tr!("focus-until-evening"), until_minute(EVENING, minute)),
                false => (tr!("focus-until-morning"), until_minute(MORNING, minute)),
            };
            rows.push(Row::action(tr!("focus-for-an-hour"), move || {
                set(Some(kind), now + HOUR)
            }));
            rows.push(Row::action(until, move || set(Some(kind), now + end)));
        }
    }
    rows.push(Row::Separator);
    rows.push(Row::action(tr!("focus-settings"), || {
        settings_pane("focus")
    }));
    rows
}

fn until_minute(wanted: u16, minute: u16) -> i64 {
    i64::from((wanted + 24 * 60 - minute) % (24 * 60)) * 60
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tomorrow_morning_is_after_midnight_and_this_evening_is_today() {
        assert_eq!(until_minute(EVENING, 18 * 60), HOUR);
        assert_eq!(until_minute(MORNING, 23 * 60), 8 * HOUR);
    }
}
