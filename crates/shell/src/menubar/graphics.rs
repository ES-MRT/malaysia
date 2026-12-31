use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bk::prelude::{Bytes, Rgba};
use bk::symbol::Image;
use config::{GameMode, GameOverlay, MenuBar};
use freya_core::prelude::*;
use services::apps::{entry, generic_icon, themed_icon};
use services::gpu::clients::DESKTOP;
use services::gpu::{self, Card, Fan, Figures, Reader, Reading};
use services::poll::use_awaited;

use super::extras::menu;
use super::game_mode::keep;
use crate::localize::tr;
use crate::shared::base::apps::settings_pane;
use crate::shared::look::glyph::{Glyph, MALAYSIA};
use crate::shared::status::item::{Opened, StatusItem};
use crate::shared::status::menu::Row;

const GLYPH: &[u8] = include_bytes!("symbols/bar-graphics.svg");
const ID: &str = "graphics";
const PROGRAMS: usize = 3;
const EVERY: Duration = Duration::from_secs(2);
const GIB: f64 = 1_073_741_824.0;
pub(super) const WIDEST: &str = "100%";

#[derive(Clone, Default, PartialEq)]
struct Watched {
    usage: Option<f32>,
    cards: Vec<(String, Reading)>,
    programs: Vec<(Option<App>, f32)>,
    game_figures: bool,
}

type App = (String, Option<PathBuf>);

#[derive(Default)]
struct Menu {
    is_open: Mutex<bool>,
    changed: Condvar,
}

impl Menu {
    fn is_open(&self) -> MutexGuard<'_, bool> {
        self.is_open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self, now_open: bool) {
        if std::mem::replace(&mut *self.is_open(), now_open) != now_open {
            self.changed.notify_one();
        }
    }

    fn wait(&self) {
        drop(self.changed.wait_timeout(self.is_open(), EVERY));
    }
}

fn follow(menu: Arc<Menu>) -> impl FnMut() -> Watched + Send {
    let mut look = gpu::follow();
    let (mut found, mut readers) = (Vec::<Card>::new(), Vec::new());
    move || {
        let is_open = *menu.is_open();
        let connected = look();
        if connected != found {
            let new = |card: &Card| Reader::new(card.clone(), false);
            readers = connected.iter().map(new).collect();
            found = connected;
        }
        let chosen = MenuBar::load().graphics_card;
        let chosen = found.iter().position(|card| card.id == chosen);
        let mut usage = None;
        let mut cards = Vec::new();
        for (index, (card, reader)) in found.iter().zip(&mut readers).enumerate() {
            let is_followed = chosen.is_none_or(|chosen| chosen == index);
            if !is_open && !is_followed {
                continue;
            }
            reader.follow_programs(is_open);
            let reading = reader.read();
            if is_followed && reading.figures.usage > usage {
                usage = reading.figures.usage;
            }
            let name = card.name.clone();
            let name = name.unwrap_or_else(|| tr!("graphics").to_owned());
            cards.push((card.numbered(name), reading));
        }
        Watched {
            usage,
            programs: busiest(&cards),
            game_figures: is_open && GameMode::load().overlay != GameOverlay::None,
            cards,
        }
    }
}

fn busiest(cards: &[(String, Reading)]) -> Vec<(Option<App>, f32)> {
    let programs = cards.iter().flat_map(|(_, reading)| &reading.programs);
    let mut programs: Vec<_> = programs.collect();
    programs.sort_by(|one, other| other.usage.total_cmp(&one.usage));
    let named = |id: &str| match entry(id) {
        Some(app) => (app.name, app.icon.as_deref().and_then(themed_icon)),
        None => (id.to_owned(), None),
    };
    programs
        .into_iter()
        .take(PROGRAMS)
        .map(|program| {
            let app = (program.app != DESKTOP).then(|| named(&program.app));
            (app, program.usage)
        })
        .collect()
}

#[derive(PartialEq)]
pub(super) struct Graphics {
    pub(super) opened: Opened,
    pub(super) ink: Rgba,
    pub(super) pill: Rgba,
}

impl Component for Graphics {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&ID)
    }

    fn render(&self) -> impl IntoElement {
        let shown = use_hook(|| Arc::new(Menu::default()));
        shown.tell(self.opened.read().as_ref().is_some_and(|(id, _)| id == ID));
        let waited = shown.clone();
        let watched = use_awaited(|| move || waited.wait(), Watched::default, follow(shown));
        let usage = watched.read().usage;
        StatusItem {
            id: ID.to_owned(),
            glyph: Some(Glyph::Bar(Bytes::from_static(GLYPH))),
            label: usage.map(percent),
            alt: tr!("graphics").to_owned(),
            ink: self.ink,
            pill: self.pill,
            opened: self.opened,
            switches_on_hover: true,
            summoned: None,
            capsule: None,
            open: menu(move || rows(&watched.read())),
        }
    }
}

fn percent(usage: f32) -> String {
    format!("{usage:.0}%")
}

fn rows(watched: &Watched) -> Vec<Row> {
    let mut rows = Vec::new();
    for (name, reading) in &watched.cards {
        if !rows.is_empty() {
            rows.push(Row::Separator);
        }
        let state = match (reading.at_rest, reading.figures.usage) {
            (true, _) => tr!("graphics-at-rest").to_owned(),
            (false, usage) => usage.map(percent).unwrap_or_default(),
        };
        rows.push(Row::Heading(name.clone(), state));
        let facts = facts(&reading.figures);
        if facts.is_empty() && !reading.at_rest {
            rows.push(Row::Header(tr!("graphics-no-data").to_owned()));
        }
        rows.extend(facts);
    }
    if !watched.programs.is_empty() {
        rows.push(Row::Separator);
        rows.push(Row::Header(tr!("graphics-programs").to_owned()));
        rows.extend(watched.programs.iter().map(|(app, usage)| {
            let (name, icon) = match app {
                Some((name, icon)) => (
                    name.clone(),
                    icon.clone()
                        .or_else(generic_icon)
                        .map(Image::contents_of_file),
                ),
                None => (tr!("malaysia").to_owned(), Some(Image::data(MALAYSIA))),
            };
            Row::App {
                name,
                icon,
                detail: percent(*usage),
            }
        }));
    }
    rows.push(Row::Separator);
    rows.push(Row::Title {
        label: tr!("graphics-game-figures").to_owned(),
        on: watched.game_figures,
        toggle: Callback::new(show_game_figures),
    });
    rows.push(Row::Separator);
    rows.push(Row::action(tr!("graphics-settings"), || settings_pane(ID)));
    rows
}

fn facts(figures: &Figures) -> Vec<Row> {
    let of = |now: String, most: Option<String>, unit: &str| match most {
        Some(most) => tr!("graphics-of", now = now, most = most, unit = unit),
        None => format!("{now} {unit}"),
    };
    let watts = |watts: f32| format!("{watts:.0}");
    let gigabytes = |bytes: u64| format!("{:.1}", bytes as f64 / GIB);
    [
        (
            tr!("graphics-temperature"),
            figures.temperature.map(|heat| format!("{heat:.0} °C")),
        ),
        (
            tr!("graphics-power"),
            figures
                .power
                .map(|power| of(watts(power), figures.most_power.map(watts), "W")),
        ),
        (
            tr!("graphics-fan"),
            figures.fan.map(|fan| match fan {
                Fan::Turns { now, .. } => tr!("graphics-turns", turns = now),
                Fan::Percent(speed) => percent(speed as f32),
            }),
        ),
        (
            tr!("graphics-memory"),
            figures
                .memory
                .map(|used| of(gigabytes(used), figures.most_memory.map(gigabytes), "GB")),
        ),
    ]
    .into_iter()
    .filter_map(|(label, value)| Some(Row::Fact(label.to_owned(), value?)))
    .collect()
}

fn show_game_figures(shown: bool) {
    let overlay = if shown { "card" } else { "none" };
    std::thread::spawn(move || keep("overlay", overlay));
}
