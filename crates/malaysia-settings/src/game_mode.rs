use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use cursetools::bus::{Feed, Live, Presence, presence, run_while_shown, session};
use cursetools::power::{self, PERFORMANCE, Profiles};
use malaysia_config::{Game, GameMode, GameModeChoice, domain_path, store_game};

use crate::controls::{
    INDIGO, LiveSwitch, StoredChoice, StoredSwitch, app_icon, embedded, pane_form, saved,
};
use crate::localize::tr;

const DOMAIN: &str = "game-mode";
const GAMEMODED: &str = "com.feralinteractive.GameMode";

pub fn pane(profiles: Live<Profiles>) -> Pane {
    Pane::new(
        DOMAIN,
        tr!("game-mode"),
        Symbol::Play,
        INDIGO,
        pane_form(Options { profiles }),
    )
    .topic(tr!("game-mode-performance"))
    .topic(tr!("game-mode-silence"))
    .topic(tr!("game-mode-games"))
}

#[derive(PartialEq)]
struct Options {
    profiles: Live<Profiles>,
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
            false => settings.games.iter().fold(
                Section::titled(tr!("game-mode-games")),
                |section, (id, game)| section.row(game_row(id, game)),
            ),
        };
        embedded(Form::new())
            .section(
                Section::new()
                    .row(
                        Row::new(tr!("game-mode"))
                            .detail(tr!("game-mode-description"))
                            .symbol(Symbol::Play, INDIGO),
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
            .section(games)
    }
}

fn game_row(id: &str, game: &Game) -> Row {
    let name = match game.name.is_empty() {
        true => id.to_owned(),
        false => game.name.clone(),
    };
    let id = id.to_owned();
    let row = Row::new(name.clone()).control(LiveSwitch {
        size: ControlSize::Mini,
        label: name.into(),
        on: game.on,
        toggle: Callback::new(move |(on, mut shown): (bool, State<bool>)| {
            if saved("Game Mode of the game", store_game(&id, "on", on)).is_err() {
                shown.set(!on);
            }
        }),
    });
    match &game.icon {
        Some(icon) => row.icon(app_icon(icon)),
        None => row.symbol(Symbol::Play, INDIGO),
    }
}
