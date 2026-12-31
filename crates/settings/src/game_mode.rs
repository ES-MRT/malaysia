use std::collections::BTreeMap;

use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use config::{
    Game, GameFigures, GameMode, GameModeChoice, GameOverlay, GameScaling, Hdr, Offer, Sharpness,
    StoredValue, VerticalSync, domain_path, store_game,
};
use services::bus::{Feed, Live, Presence, presence, run_while_shown, session};
use services::gpu::{self, Card};
use services::power::{self, PERFORMANCE, Profiles};

use crate::controls::{
    BLUE, LiveSwitch, StoredChoice, StoredSwitch, app_icon, done_sheet, embedded, keep, pane_form,
    saved, use_synced,
};
use crate::displays::hdr_name;
use crate::graphics;
use crate::localize::tr;

const DOMAIN: &str = "game-mode";
const STEAM_GAME: &str = "steam_app_";
const GAMEMODED: &str = "com.feralinteractive.GameMode";

pub fn pane(profiles: Live<Profiles>, offers: State<BTreeMap<String, Offer>>) -> Pane {
    Pane::new(
        DOMAIN,
        tr!("game-mode"),
        Symbol::GameController,
        BLUE,
        pane_form(Options { profiles, offers }),
    )
    .topic(tr!("game-mode-performance"))
    .topic(tr!("game-mode-silence"))
    .topic(tr!("game-overlay"))
    .topic(tr!("game-frame-limit"))
    .topic(tr!("game-battery-limit"))
    .topic(tr!("game-background-limit"))
    .topic(tr!("game-scaling"))
    .topic(tr!("game-television"))
    .topic(tr!("game-replay"))
    .topic(tr!("game-mode-games"))
}

#[derive(PartialEq)]
struct Options {
    profiles: Live<Profiles>,
    offers: State<BTreeMap<String, Offer>>,
}

impl Component for Options {
    fn render(&self) -> impl IntoElement {
        let profiles = self.profiles;
        use_hook(move || profiles.start(power::watch_profiles));
        let mut gamemoded = use_state(|| None::<Presence>);
        use_hook(move || {
            run_while_shown(
                || session().and_then(|bus| presence(&bus, GAMEMODED)),
                move |result| gamemoded.set(Some(result.unwrap_or(Presence::Missing))),
            )
        });
        let opened = use_state(|| None::<String>);
        let cards = use_state(gpu::cards);
        let offered = self.offers.read();
        let hdr = offered.values().any(|offer| offer.hdr);
        let television = offered.values().any(|offer| offer.game_content);
        let fast_response = offered.values().any(|offer| offer.fast_response);
        let settings = use_watched(|| vec![domain_path(DOMAIN)], GameMode::load);
        let settings = settings.read().clone();
        let performance = matches!(
            &*profiles.feed.read(),
            Feed::Ready(profiles) if profiles.offered.iter().any(|known| known == PERFORMANCE)
        );
        let option = |key, label, detail, on| {
            Row::new(label).detail(detail).control(StoredSwitch {
                domain: DOMAIN,
                key,
                label,
                on,
            })
        };
        let mut options = Section::titled(tr!("game-mode-while-on"));
        if performance {
            options = options.row(option(
                "performance-profile",
                tr!("game-mode-performance"),
                tr!("game-mode-performance-detail"),
                settings.performance_profile,
            ));
        }
        let options = options
            .row(option(
                "silence-notifications",
                tr!("game-mode-silence"),
                tr!("game-mode-silence-detail"),
                settings.silence_notifications,
            ))
            .row(option(
                "pause-indexing",
                tr!("game-mode-indexing"),
                tr!("game-mode-indexing-detail"),
                settings.pause_indexing,
            ));
        let options = match *gamemoded.read() {
            None => options,
            Some(presence) => {
                let state = match presence {
                    Presence::Active => tr!("gamemoded-running"),
                    Presence::Inactive => tr!("gamemoded-ready"),
                    Presence::Missing => tr!("gamemoded-missing"),
                };
                options.row(Row::value(tr!("gamemoded"), state).detail(tr!("gamemoded-detail")))
            }
        };
        let games = match settings.games.is_empty() {
            true => {
                Section::titled(tr!("game-mode-games")).row(Row::new(tr!("game-mode-no-games")))
            }
            false => settings
                .games
                .iter()
                .fold(
                    Section::titled(tr!("game-mode-games")),
                    |section, (id, game)| {
                        let section = section.row(game_row(id, game, opened));
                        match opened.read().as_deref() == Some(id) {
                            true => game_options(id, game, &settings, &cards.read(), hdr)
                                .into_iter()
                                .fold(section, Section::row),
                            false => section,
                        }
                    },
                )
                .footer(tr!("game-options-note")),
        };
        let picture = Section::titled(tr!("game-picture")).row(
            Choice::new(
                None,
                "overlay",
                tr!("game-overlay"),
                &GameOverlay::ALL,
                settings.overlay,
                |overlay| match overlay {
                    GameOverlay::Frames => tr!("game-overlay-frames"),
                    GameOverlay::Card => tr!("game-overlay-card"),
                    GameOverlay::Chosen => tr!("game-overlay-chosen"),
                    GameOverlay::None => tr!("game-overlay-none"),
                },
            )
            .row(None),
        );
        let picture = match settings.overlay {
            GameOverlay::Chosen => picture.row(
                Row::new(tr!("game-figures"))
                    .detail(figures_list(settings.figures()))
                    .control(ChooseFigures),
            ),
            _ => picture,
        }
        .row(
            Choice::new(
                None,
                "scaling",
                tr!("game-scaling"),
                &GameScaling::ALL,
                settings.scaling,
                scaling_name,
            )
            .row(Some(tr!("game-scaling-detail"))),
        )
        .row(option(
            "instant-replay",
            tr!("game-replay"),
            tr!("game-replay-detail"),
            settings.instant_replay,
        ));
        let picture = match settings.instant_replay {
            true => picture.row(
                Choice::counted(
                    None,
                    "replay-seconds",
                    tr!("game-replay-length"),
                    &GameMode::REPLAY_LENGTHS,
                    settings.replay_seconds,
                    |seconds| tr!("game-replay-seconds", seconds = seconds),
                )
                .row(Some(tr!("game-replay-length-detail"))),
            ),
            false => picture,
        };
        let frames = Section::titled(tr!("game-frames"))
            .row(frame_limit(None, settings.frame_limit).row(None));
        let frames = match config::has_battery() {
            true => frames.row(
                Choice::counted(
                    None,
                    "battery-frame-limit",
                    tr!("game-battery-limit"),
                    &GameMode::BATTERY_FRAME_LIMITS,
                    settings.battery_frame_limit,
                    |limit| limit_name(limit, tr!("game-same-limit")),
                )
                .row(Some(tr!("game-battery-limit-detail"))),
            ),
            false => frames,
        }
        .row(
            Choice::counted(
                None,
                "background-frame-limit",
                tr!("game-background-limit"),
                &GameMode::BACKGROUND_FRAME_LIMITS,
                settings.background_frame_limit,
                |limit| limit_name(limit, tr!("game-no-limit")),
            )
            .row(Some(tr!("game-background-limit-detail"))),
        );
        let frames = match fast_response {
            true => frames.row(option(
                "fast-response",
                tr!("game-fast-response"),
                tr!("game-fast-response-detail"),
                settings.fast_response,
            )),
            false => frames,
        };
        let frames = match television {
            true => frames.row(option(
                "tell-television",
                tr!("game-television"),
                tr!("game-television-detail"),
                settings.tell_television,
            )),
            false => frames,
        };
        embedded(Form::new())
            .section(
                Section::new()
                    .row(
                        Row::new(tr!("game-mode"))
                            .detail(tr!("game-mode-description"))
                            .symbol(Symbol::GameController, BLUE),
                    )
                    .row(
                        Row::new(tr!("game-mode-turn-on")).control(StoredChoice {
                            domain: DOMAIN,
                            key: "mode",
                            label: tr!("game-mode-turn-on"),
                            choices: vec![
                                (GameModeChoice::Automatic.key(), tr!("game-mode-automatic")),
                                (GameModeChoice::On.key(), tr!("game-mode-always")),
                                (GameModeChoice::Off.key(), tr!("game-mode-never")),
                            ],
                            chosen: GameModeChoice::ALL
                                .iter()
                                .position(|mode| *mode == settings.mode)
                                .unwrap_or_default(),
                        }),
                    ),
            )
            .section(options)
            .section(picture)
            .section(frames)
            .section(games)
    }
}

fn game_row(id: &str, game: &Game, mut opened: State<Option<String>>) -> Row {
    let open = opened.read().as_deref() == Some(id);
    let pressed = id.to_owned();
    let row = Row::new(game_name(id, game)).control(
        Button::new(tr!("game-options"))
            .on_press(move |_| opened.set((!open).then(|| pressed.clone())))
            .control_size(ControlSize::Small),
    );
    match &game.icon {
        Some(icon) => row.icon(app_icon(icon)),
        None => row.symbol(Symbol::GameController, BLUE),
    }
}

fn game_name(id: &str, game: &Game) -> String {
    match game.name.is_empty() {
        true => id.to_owned(),
        false => game.name.clone(),
    }
}

fn named_figures(figures: GameFigures) -> [(&'static str, &'static str, bool); 5] {
    [
        ("overlay-frames", tr!("game-figure-frames"), figures.frames),
        ("overlay-lows", tr!("game-figure-lows"), figures.lows),
        ("overlay-card", tr!("game-figure-card"), figures.card),
        (
            "overlay-processor",
            tr!("game-figure-processor"),
            figures.processor,
        ),
        ("overlay-memory", tr!("game-figure-memory"), figures.memory),
    ]
}

fn figures_list(figures: GameFigures) -> String {
    let shown: Vec<&str> = named_figures(figures)
        .into_iter()
        .filter_map(|(_, name, on)| on.then_some(name))
        .collect();
    match shown.is_empty() {
        true => tr!("game-overlay-none").to_owned(),
        false => shown.join(" · "),
    }
}

#[derive(PartialEq)]
struct ChooseFigures;

impl Component for ChooseFigures {
    fn render(&self) -> impl IntoElement {
        let mut open = use_state(|| false);
        rect()
            .child(
                Button::new(tr!("game-figures-choose"))
                    .on_press(move |_| open.set(true))
                    .control_size(ControlSize::Small),
            )
            .sheet(open, move || FiguresSheet { open }.into_element())
    }
}

#[derive(PartialEq)]
struct FiguresSheet {
    open: State<bool>,
}

impl Component for FiguresSheet {
    fn render(&self) -> impl IntoElement {
        let settings = use_watched(|| vec![domain_path(DOMAIN)], GameMode::load);
        let figures = settings.read().figures();
        let section = named_figures(figures).into_iter().fold(
            Section::titled(tr!("game-figures")),
            |section, (key, label, on)| {
                section.row(Row::new(label).control(StoredSwitch {
                    domain: DOMAIN,
                    key,
                    label,
                    on,
                }))
            },
        );
        done_sheet(Form::new().section(section), self.open)
    }
}

fn scaling_name(scaling: GameScaling) -> &'static str {
    match scaling {
        GameScaling::None => tr!("game-scaling-none"),
        GameScaling::Whole => tr!("game-scaling-whole"),
        GameScaling::Sharp => tr!("game-scaling-sharp"),
    }
}

fn own_scaling(id: &str, chosen: Option<GameScaling>) -> Choice {
    let general = (None, GameMode::GENERAL);
    let own = GameScaling::ALL.map(|(scaling, stored)| (Some(scaling), stored));
    let all: Vec<_> = std::iter::once(general).chain(own).collect();
    Choice::new(
        Some(id),
        "scaling",
        tr!("game-scaling"),
        &all,
        chosen,
        |scaling| scaling.map_or(tr!("game-general-scaling"), scaling_name),
    )
}

fn own_card(id: &str, chosen: Option<&str>, cards: &[Card]) -> Choice {
    let first = [
        (GameMode::GENERAL, tr!("game-general-card")),
        (GameMode::AUTOMATIC_CARD, tr!("graphics-automatic")),
    ];
    let first = first.map(|(stored, name)| (stored.to_owned(), name.to_owned()));
    let cards = cards
        .iter()
        .map(|card| (card.id.clone(), graphics::name(card, None)));
    let all: Vec<(String, String)> = first.into_iter().chain(cards).collect();
    Choice {
        game: Some(id.to_owned()),
        key: "graphics-card",
        label: tr!("game-graphics-card"),
        chosen: all
            .iter()
            .position(|(stored, _)| Some(stored.as_str()) == chosen)
            .unwrap_or_default(),
        choices: all
            .into_iter()
            .map(|(stored, name)| (stored.into(), name))
            .collect(),
    }
}

fn own_hdr(id: &str, chosen: Hdr) -> Choice {
    let all = [Hdr::Automatic, Hdr::On, Hdr::Off];
    Choice {
        game: Some(id.to_owned()),
        key: "hdr",
        label: tr!("hdr"),
        chosen: all
            .iter()
            .position(|hdr| *hdr == chosen)
            .unwrap_or_default(),
        choices: all
            .into_iter()
            .map(|hdr| (hdr.into(), hdr_name(hdr).to_owned()))
            .collect(),
    }
}

fn game_options(id: &str, game: &Game, settings: &GameMode, cards: &[Card], hdr: bool) -> Vec<Row> {
    let stored = id.to_owned();
    let on = Row::new(tr!("game-mode")).control(LiveSwitch {
        size: ControlSize::Mini,
        label: tr!("game-mode").into(),
        on: game.on,
        toggle: Callback::new(move |(on, mut shown): (bool, State<bool>)| {
            if saved("Game Mode of the game", store_game(&stored, "on", on)).is_err() {
                shown.set(!on);
            }
        }),
    });
    let mut rows = vec![
        on,
        frame_limit(Some(id), settings.frame_limit_of(id)).row(None),
    ];
    if !id.starts_with(STEAM_GAME) {
        rows.push(
            Choice::new(
                Some(id),
                "vertical-sync",
                tr!("game-vertical-sync"),
                &VerticalSync::ALL,
                game.vertical_sync,
                |sync| match sync {
                    VerticalSync::Automatic => tr!("game-sync-automatic"),
                    VerticalSync::On => tr!("game-sync-on"),
                    VerticalSync::Off => tr!("game-sync-off"),
                },
            )
            .row(None),
        );
    }
    rows.push(
        Choice::new(
            Some(id),
            "sharpness",
            tr!("game-sharpness"),
            &Sharpness::ALL,
            game.sharpness,
            |sharpness| match sharpness {
                Sharpness::None => tr!("game-sharpness-none"),
                Sharpness::Medium => tr!("game-sharpness-medium"),
                Sharpness::High => tr!("game-sharpness-high"),
            },
        )
        .row(None),
    );
    if cards.len() > 1 && !id.starts_with(STEAM_GAME) {
        rows.push(own_card(id, game.graphics_card.as_deref(), cards).row(None));
    }
    rows.push(own_scaling(id, game.scaling).row(None));
    if hdr {
        rows.push(own_hdr(id, game.hdr).row(Some(tr!("game-hdr-detail"))));
    }
    rows
}

fn frame_limit(game: Option<&str>, chosen: u32) -> Choice {
    Choice::counted(
        game,
        "frame-limit",
        tr!("game-frame-limit"),
        &GameMode::FRAME_LIMITS,
        chosen,
        |limit| limit_name(limit, tr!("game-no-limit")),
    )
}

fn limit_name(limit: u32, none: &str) -> String {
    match limit {
        0 => none.to_owned(),
        limit => limit.to_string(),
    }
}

#[derive(PartialEq)]
struct Choice {
    game: Option<String>,
    key: &'static str,
    label: &'static str,
    choices: Vec<(StoredValue, String)>,
    chosen: usize,
}

impl Choice {
    fn new<T: Copy + PartialEq>(
        game: Option<&str>,
        key: &'static str,
        label: &'static str,
        all: &[(T, &'static str)],
        chosen: T,
        name: fn(T) -> &'static str,
    ) -> Choice {
        Choice {
            game: game.map(str::to_owned),
            key,
            label,
            choices: all
                .iter()
                .map(|(choice, stored)| ((*stored).into(), name(*choice).to_owned()))
                .collect(),
            chosen: all
                .iter()
                .position(|(choice, _)| *choice == chosen)
                .unwrap_or_default(),
        }
    }

    fn counted(
        game: Option<&str>,
        key: &'static str,
        label: &'static str,
        offered: &[u32],
        chosen: u32,
        name: fn(u32) -> String,
    ) -> Choice {
        let own = (!offered.contains(&chosen)).then_some(chosen);
        let counts = || offered.iter().copied().chain(own);
        Choice {
            game: game.map(str::to_owned),
            key,
            label,
            chosen: counts()
                .position(|count| count == chosen)
                .unwrap_or_default(),
            choices: counts()
                .map(|count| (i64::from(count).into(), name(count)))
                .collect(),
        }
    }

    fn row(self, detail: Option<&'static str>) -> Row {
        let row = Row::new(self.label);
        match detail {
            Some(detail) => row.detail(detail),
            None => row,
        }
        .control(self)
    }
}

impl Component for Choice {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&(&self.game, self.key))
    }

    fn render(&self) -> impl IntoElement {
        let (game, key, choices) = (self.game.clone(), self.key, self.choices.clone());
        let selection = use_synced(self.chosen, move |chosen| {
            let value = choices[chosen].0.clone();
            match &game {
                Some(game) => saved(key, store_game(game, key, value)),
                None => keep(DOMAIN, key, value),
            }
        });
        self.choices.iter().fold(
            PopUpButton::new(self.label, selection),
            |popup, (_, label)| popup.item(label.clone()),
        )
    }
}
