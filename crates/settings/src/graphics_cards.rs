use std::io;
use std::time::Duration;

use bk::app::use_watched;
use bk::prelude::*;
use config::{GameMode, MenuBar, domain_path};
use design::SETTINGS_GRAPHICS_LIST_DRAWING;
use services::gpu::games::for_games;
use services::gpu::{Card, Kind, Reader, Reading};
use services::poll::use_polled_while_drawn;

use crate::apps::ListedApp;
use crate::controls::{embedded, keep, use_synced};
use crate::graphics::{Shared, drawing, kind, name};
use crate::graphics_live::{listed, percent, programs};
use crate::graphics_logs::ExportLogs;
use crate::localize::tr;

const EVERY: Duration = Duration::from_secs(1);
const PROGRAMS: usize = 5;
const HIDDEN: &str = "none";

pub fn use_game_card() -> Memo<GameMode> {
    use_watched(|| vec![domain_path("game-mode")], GameMode::load)
}

pub fn described(first: &str, card: &Card, runs_games: bool) -> String {
    let slot = card.slot.as_ref();
    let more: Vec<String> = [
        slot.map(|slot| tr!("graphics-slot", slot = slot)),
        card.draws_desktop
            .then(|| tr!("graphics-draws-desktop").to_owned()),
        runs_games.then(|| tr!("graphics-runs-games").to_owned()),
    ]
    .into_iter()
    .flatten()
    .collect();
    match more.is_empty() {
        true => first.to_owned(),
        false => format!("{first}. {}", more.join(" ")),
    }
}

fn status(card: &Card, reading: Option<&Reading>) -> String {
    let at_rest = reading.map_or_else(|| card.is_asleep(), |reading| reading.at_rest);
    let figures = reading.map(|reading| &reading.figures);
    let usage = figures.and_then(|figures| figures.usage).map(percent);
    let heat = figures.and_then(|figures| figures.temperature);
    let heat = heat.map(|heat| format!("{heat:.0} °C"));
    let shown: Vec<String> = usage.into_iter().chain(heat).collect();
    match (at_rest, shown.is_empty(), card.draws_desktop) {
        (true, ..) => tr!("graphics-at-rest").to_owned(),
        (false, false, _) => shown.join(" · "),
        (false, true, true) => tr!("graphics-in-use").to_owned(),
        (false, true, false) => tr!("graphics-awake").to_owned(),
    }
}

pub fn card_list(
    shared: Shared,
    cards: &[Card],
    readings: &[Reading],
    games: &GameMode,
    open: Callback<Card, ()>,
) -> Section {
    let runs_games = for_games(cards, &games.graphics_card).map(|card| &card.id);
    let section = cards
        .iter()
        .enumerate()
        .fold(Section::new(), |section, (index, card)| {
            let (open, pressed) = (open.clone(), card.clone());
            section.row(
                Row::navigation(name(card, shared.libraries(card).as_ref()), move |()| {
                    open.call(pressed.clone())
                })
                .icon(drawing(card, SETTINGS_GRAPHICS_LIST_DRAWING))
                .detail(described(kind(card), card, runs_games == Some(&card.id)))
                .badge(status(card, readings.get(index))),
            )
        });
    section.footer(match cards.iter().any(Card::is_asleep) {
        true => tr!("graphics-list-asleep-note"),
        false => tr!("graphics-list-note"),
    })
}

#[derive(PartialEq)]
struct CardPicker {
    label: &'static str,
    choices: Vec<(String, String)>,
    chosen: usize,
    store: Callback<String, io::Result<()>>,
}

impl Component for CardPicker {
    fn render(&self) -> impl IntoElement {
        let (store, choices) = (self.store.clone(), self.choices.clone());
        let selection = use_synced(self.chosen, move |chosen| {
            store.call(choices[chosen].0.clone())
        });
        self.choices.iter().fold(
            PopUpButton::new(self.label, selection),
            |popup, (_, label)| popup.item(label.clone()),
        )
    }
}

#[derive(PartialEq)]
pub struct WhichCard {
    pub shared: Shared,
    pub cards: Vec<Card>,
}

impl Component for WhichCard {
    fn render(&self) -> impl IntoElement {
        let games = use_game_card();
        let bar = use_watched(|| vec![domain_path("menubar")], MenuBar::load);
        let bar = bar.read();
        let named = self.cards.iter().map(|card| {
            let name = name(card, self.shared.libraries(card).as_ref());
            (card.id.clone(), name)
        });
        let first = |key: &str, label: &str| [(key.to_owned(), label.to_owned())].into_iter();
        let choices: Vec<_> = first(GameMode::AUTOMATIC_CARD, tr!("graphics-automatic"))
            .chain(named.clone())
            .collect();
        let shown: Vec<_> = first(MenuBar::BUSIEST_CARD, tr!("graphics-busiest"))
            .chain(named)
            .chain(first(HIDDEN, tr!("graphics-hidden")))
            .collect();
        let place = |choices: &[(String, String)], key: &str| {
            choices.iter().position(|(own, _)| own == key).unwrap_or(0)
        };
        let shown_card = match bar.graphics {
            true => &bar.graphics_card,
            false => HIDDEN,
        };
        let section = Section::titled(tr!("graphics-which-card"))
            .row(
                Row::new(tr!("game-mode-games"))
                    .detail(tr!("graphics-games-note"))
                    .control(CardPicker {
                        label: tr!("game-mode-games"),
                        chosen: place(&choices, &games.read().graphics_card),
                        choices,
                        store: Callback::new(|card: String| {
                            keep("game-mode", "graphics-card", card)
                        }),
                    }),
            )
            .row(Row::new(tr!("graphics-menu-bar")).control(CardPicker {
                label: tr!("graphics-menu-bar"),
                chosen: place(&shown, shown_card),
                choices: shown,
                store: Callback::new(|card: String| {
                    if card == HIDDEN {
                        return keep("menubar", "graphics", false);
                    }
                    keep("menubar", "graphics-card", card)?;
                    keep("menubar", "graphics", true)
                }),
            }));
        let comes_and_goes = |card: &Card| card.number.is_some() || card.kind == Kind::External;
        embedded(
            Form::new().section(match self.cards.iter().any(comes_and_goes) {
                true => section.footer(tr!("graphics-which-card-note")),
                false => section,
            }),
        )
    }
}

type Used = (Option<ListedApp>, f32, usize);

fn follow(cards: Vec<Card>) -> impl FnMut() -> (Vec<Reading>, Vec<Used>) + Send {
    let mut readers: Vec<Reader> = cards
        .into_iter()
        .map(|card| Reader::new(card, true))
        .collect();
    move || {
        let readings: Vec<Reading> = readers.iter_mut().map(Reader::read).collect();
        let mut shares: Vec<_> = readings
            .iter()
            .enumerate()
            .flat_map(|(card, reading)| reading.programs.iter().map(move |share| (share, card)))
            .collect();
        shares.sort_by(|(one, _), (other, _)| other.usage.total_cmp(&one.usage));
        let used = shares
            .into_iter()
            .take(PROGRAMS)
            .map(|(share, card)| (listed(share), share.usage, card))
            .collect();
        (readings, used)
    }
}

#[derive(PartialEq)]
pub struct ManyCards {
    pub shared: Shared,
    pub cards: Vec<Card>,
    pub open: Callback<Card, ()>,
}

impl Component for ManyCards {
    fn render(&self) -> impl IntoElement {
        let games = use_game_card();
        let followed = self.cards.clone();
        let read = use_polled_while_drawn(EVERY, follow(followed));
        let (readings, used) = read.read().clone().unwrap_or_default();
        let list = card_list(
            self.shared,
            &self.cards,
            &readings,
            &games.read(),
            self.open.clone(),
        );
        let used = used.into_iter().map(|(app, usage, card)| {
            let card = &self.cards[card];
            let name = name(card, self.shared.libraries(card).as_ref());
            let brand = card.brand.name().unwrap_or_default();
            let name = name.strip_prefix(brand).unwrap_or(&name).trim_start();
            (app, format!("{name} · {}", percent(usage)))
        });
        let form = match programs(tr!("graphics-programs-many"), used) {
            Some(programs) => Form::new().section(programs),
            None => Form::new(),
        };
        VStack::new()
            .width(Size::fill())
            .spacing(FormStyle::tengen().section_spacing)
            .child(embedded(Form::new().section(list)))
            .child(WhichCard {
                shared: self.shared,
                cards: self.cards.clone(),
            })
            .child(embedded(form.section(Section::new().header(ExportLogs {
                cards: self.cards.clone(),
            }))))
    }
}
