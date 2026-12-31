use std::cmp::Ordering;
use std::sync::atomic::{self, AtomicBool};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use config::{
    Change, Focuses, GameFigures, GameMode, GameModeChoice, GameOverlay, store, store_game,
};
use freya_core::prelude::*;
use futures_channel::mpsc::UnboundedSender;
use services::bus::{Feed, Presence, presence, system};
use services::gpu;
use services::load::{Processor, memory_in_use};
use services::power::{PERFORMANCE, POWER_SAVER, hold_performance, read_profiles, release_profile};
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::localize::tr;
use crate::screenshot::{CAPTURE, CAPTURE_INTERFACE, CAPTURE_PATH};
use crate::shared::base::apps::{App as DesktopApp, settings_pane, themed_icon};
use crate::shared::base::bus::session;
use crate::shared::base::toplevels::Toplevel;
use crate::shared::status::menu::Row;

const DOMAIN: &str = "game-mode";
const GAMEMODED: &str = "com.feralinteractive.GameMode";
const GAMEMODED_PATH: &str = "/com/feralinteractive/GameMode";
const SYSTEMD: &str = "org.freedesktop.systemd1";
const SYSTEMD_PATH: &str = "/org/freedesktop/systemd1";
const SYSTEMD_MANAGER: &str = "org.freedesktop.systemd1.Manager";
const SYSTEMD_UNIT: &str = "org.freedesktop.systemd1.Unit";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const CPU_WEIGHT: &str = "CPUWeight";
const GAME_WEIGHT: u64 = 1000;
const DEFAULT_WEIGHT: u64 = u64::MAX;
const SETTLE: Duration = Duration::from_millis(500);
const FIGURES_EVERY: Duration = Duration::from_secs(1);
const X11_BRIDGE: &str = "xwayland-satell";
const STEAM_GAME: &str = "steam_app_";
const GAMESCOPE: &str = "gamescope";

#[derive(Clone, Debug, PartialEq)]
pub(super) struct GameState {
    game: Option<(String, String)>,
    on: bool,
    replays: Option<u32>,
    tells: Option<GameFigures>,
}

impl GameState {
    pub(super) fn shown(&self) -> bool {
        self.on || self.game.is_some()
    }
}

#[derive(Clone, PartialEq)]
struct Front {
    app_id: String,
    title: String,
    pid: u32,
}

enum Wake {
    Front(Option<Front>),
    Changed,
}

type Wakes = (Sender<Wake>, Mutex<Option<Receiver<Wake>>>);

static WAKES: LazyLock<Wakes> = LazyLock::new(|| {
    let (sender, receiver) = channel();
    (sender, Mutex::new(Some(receiver)))
});

static REPLAY_KEPT: AtomicBool = AtomicBool::new(false);

struct Game {
    id: String,
    name: String,
    icon: Option<std::path::PathBuf>,
    pid: Option<i32>,
}

#[derive(Default)]
struct Applied {
    silences: bool,
    replays: Option<u32>,
    hold: Option<u32>,
    process: Option<Process>,
}

impl Applied {
    fn begins_silence(&mut self, silences: bool) -> bool {
        let before = std::mem::replace(&mut self.silences, silences);
        silences && !before
    }
}

struct Process {
    pid: i32,
    registered: bool,
    unit: Option<String>,
}

pub(super) fn use_front(toplevels: State<Vec<Toplevel>>, pid: State<u32>) {
    let sent = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(None)));
    use_side_effect(move || {
        let pid = *pid.read();
        let front = toplevels
            .read()
            .iter()
            .find(|toplevel| toplevel.active && toplevel.full_screen)
            .map(|toplevel| Front {
                app_id: toplevel.app_id.clone(),
                title: toplevel.title(),
                pid,
            });
        if sent.replace(front.clone()) != front {
            let _ = WAKES.0.send(Wake::Front(front));
        }
    });
}

pub(super) fn watch(sender: UnboundedSender<Feed<GameState>>) {
    let wakes = WAKES
        .1
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    let (Some(wakes), Ok(bus)) = (wakes, session()) else {
        let _ = sender.unbounded_send(Feed::Missing);
        return;
    };
    config::subscribe(|change| {
        if matches!(change, Change::Keys { domain, .. } if domain == DOMAIN) {
            let _ = WAKES.0.send(Wake::Changed);
        }
    });
    crate::screenshot::follow_replay(|recording| {
        REPLAY_KEPT.store(recording, atomic::Ordering::Relaxed);
        let _ = WAKES.0.send(Wake::Changed);
    });
    let registrations = bus.clone();
    std::thread::spawn(move || {
        let signals = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(GAMEMODED)
            .ok()
            .and_then(|rule| {
                MessageIterator::for_match_rule(rule.build(), &registrations, None).ok()
            });
        for _ in signals.into_iter().flatten() {
            let _ = WAKES.0.send(Wake::Changed);
        }
    });
    let mut front = None;
    let mut applied = Applied::default();
    loop {
        while let Ok(wake) = wakes.recv_timeout(SETTLE) {
            if let Wake::Front(next) = wake {
                front = next;
            }
        }
        let state = settle(&bus, front.as_ref(), &mut applied);
        let tells = state.tells;
        if sender.unbounded_send(Feed::Ready(state)).is_err() {
            return;
        }
        let wake = match tells {
            Some(chosen) => tell_figures(&bus, &wakes, chosen),
            None => wakes.recv().ok(),
        };
        match wake {
            Some(Wake::Front(next)) => front = next,
            Some(Wake::Changed) => {}
            None => return,
        }
    }
}

fn tell_figures(bus: &Connection, wakes: &Receiver<Wake>, chosen: GameFigures) -> Option<Wake> {
    let named = GameMode::load().overlay == GameOverlay::Chosen;
    let name = |name: &str, figure: String| match named {
        true => format!("{name} {figure}"),
        false => figure,
    };
    let mut processor = Processor::default();
    let cards = chosen.card.then(gpu::cards).into_iter().flatten();
    let mut readers: Vec<_> = cards.map(|card| gpu::Reader::new(card, false)).collect();
    loop {
        let busiest = readers
            .iter_mut()
            .map(|reader| reader.read().figures)
            .max_by(|one, other| {
                one.usage
                    .partial_cmp(&other.usage)
                    .unwrap_or(Ordering::Equal)
            })
            .unwrap_or_default();
        let usage = busiest.usage.map(|usage| format!("{usage:.0} %"));
        let heat = busiest.temperature.map(|heat| format!("{heat:.0} °C"));
        let card: Vec<String> = usage.into_iter().chain(heat).collect();
        let card = (!card.is_empty()).then(|| name(tr!("game-card"), card.join(" · ")));
        let processor = chosen.processor.then(|| processor.usage()).flatten();
        let processor = processor.map(|usage| name(tr!("game-processor"), format!("{usage:.0} %")));
        let memory = chosen.memory.then(memory_in_use).flatten();
        let memory = memory.map(|gigabytes| name(tr!("game-memory"), format!("{gigabytes:.1} GB")));
        let figures: Vec<String> = [card, processor, memory].into_iter().flatten().collect();
        if let Err(error) = show_game_figures(bus, &figures.join("  ")) {
            eprintln!("the figures of the computer were not shown: {error}");
        }
        match wakes.recv_timeout(FIGURES_EVERY) {
            Ok(wake) => return Some(wake),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}

fn show_game_figures(bus: &Connection, figures: &str) -> zbus::Result<()> {
    bus.call_method(
        Some(CAPTURE),
        CAPTURE_PATH,
        Some(CAPTURE_INTERFACE),
        "ShowGameFigures",
        &(figures,),
    )
    .map(drop)
}

fn settle(bus: &Connection, front: Option<&Front>, applied: &mut Applied) -> GameState {
    let settings = GameMode::load();
    let game = front.and_then(|front| recognized(bus, front, applied.process.as_ref()));
    if let Some(game) = &game {
        remember(&settings, game);
    }
    let on = settings.runs(game.as_ref().map(|game| game.id.as_str()));
    let holds = on && settings.performance_profile;
    if !holds && let Some(hold) = applied.hold.take() {
        let _ = system().and_then(|bus| release_profile(&bus, hold));
    }
    let pid = game.as_ref().filter(|_| on).and_then(|game| game.pid);
    if applied.process.as_ref().map(|process| process.pid) != pid {
        if let Some(process) = applied.process.take() {
            leave(bus, &process);
        }
        applied.process = pid.map(|pid| enter(bus, pid));
    }
    if holds && applied.hold.is_none() {
        let app = game.as_ref().map_or(DOMAIN, |game| &game.id);
        applied.hold = system()
            .and_then(|bus| hold(&bus, app))
            .inspect_err(|error| eprintln!("the performance profile was not held: {error}"))
            .ok()
            .flatten();
    }
    let silences = on && settings.silence_notifications;
    let begins = applied.begins_silence(silences);
    silence(settings.silenced, silences, begins);
    let replays =
        (on && settings.instant_replay && game.is_some()).then_some(settings.replay_seconds);
    let kept = std::mem::replace(&mut applied.replays, replays);
    if kept != replays {
        for wanted in [kept.map(|_| false), replays.map(|_| true)]
            .into_iter()
            .flatten()
        {
            if let Err(error) = crate::screenshot::keep_replay(wanted) {
                eprintln!("the last seconds of the game are not kept: {error}");
            }
        }
    }
    if settings.active != on {
        keep("active", on);
    }
    GameState {
        tells: Some(settings.figures()).filter(|figures| {
            on && game.is_some() && (figures.card || figures.processor || figures.memory)
        }),
        game: game.map(|game| (game.id, game.name)),
        on,
        replays: replays.filter(|_| REPLAY_KEPT.load(atomic::Ordering::Relaxed)),
    }
}

fn hold(bus: &Connection, app: &str) -> zbus::Result<Option<u32>> {
    let profiles = read_profiles(bus)?;
    let offered = profiles.offered.iter().any(|known| known == PERFORMANCE);
    match offered && profiles.active != POWER_SAVER {
        true => hold_performance(bus, tr!("game-mode-reason"), app).map(Some),
        false => Ok(None),
    }
}

fn silence(silenced: bool, wanted: bool, begins: bool) {
    let focus = Focuses::load().current();
    if silenced && !wanted {
        if focus == Some(Focuses::DO_NOT_DISTURB)
            && let Err(error) = Focuses::follow_schedules()
        {
            eprintln!("Do Not Disturb stayed on after the game: {error}");
            return;
        }
        keep("silenced", false);
    }
    if begins
        && !silenced
        && focus.is_none()
        && Focuses::turn_on(Focuses::DO_NOT_DISTURB, i64::MAX).is_ok()
    {
        keep("silenced", true);
    }
}

pub(super) fn keep(key: &str, value: impl Into<config::StoredValue>) {
    if let Err(error) = store(DOMAIN, key, value) {
        eprintln!("{key} was not saved: {error}");
    }
}

fn remember(settings: &GameMode, game: &Game) {
    let known = settings.games.get(&game.id);
    if known.is_some_and(|known| known.name == game.name && known.icon == game.icon) {
        return;
    }
    let icon = game.icon.as_ref().and_then(|icon| icon.to_str());
    let saved = store_game(&game.id, "name", game.name.as_str())
        .and_then(|()| icon.map_or(Ok(()), |icon| store_game(&game.id, "icon", icon)));
    if let Err(error) = saved {
        eprintln!("the game was not saved: {error}");
    }
}

fn recognized(bus: &Connection, front: &Front, entered: Option<&Process>) -> Option<Game> {
    let id = &front.app_id;
    if id.is_empty() {
        return None;
    }
    let app = DesktopApp::find(id);
    let steam = id.strip_prefix(STEAM_GAME);
    let own = i32::try_from(front.pid).ok().filter(|pid| *pid > 0);
    let through_bridge = own.is_some_and(|pid| {
        std::fs::read_to_string(format!("/proc/{pid}/comm"))
            .is_ok_and(|name| name.trim() == X11_BRIDGE)
    });
    let mut registered = registered_games(bus);
    registered.retain(|pid| entered.is_none_or(|own| !own.registered || own.pid != *pid));
    let known = match through_bridge {
        true => registered.first().copied(),
        false => own.filter(|pid| registered.contains(pid)),
    };
    let listed = app.as_ref().is_some_and(|app| {
        app.entry
            .categories
            .iter()
            .any(|category| category == "Game")
    });
    if !listed && steam.is_none() && !id.starts_with(GAMESCOPE) && known.is_none() {
        return None;
    }
    let name = match &app {
        Some(app) => app.name.clone(),
        None if front.title.is_empty() => id.clone(),
        None => settled_name(id, &front.title),
    };
    Some(Game {
        icon: match &app {
            Some(app) => app.picture(),
            None => steam.and_then(|steam| themed_icon(&format!("steam_icon_{steam}"))),
        },
        name,
        pid: match through_bridge {
            true => known.or_else(|| steam.and_then(steam_process)),
            false => own,
        },
        id: id.clone(),
    })
}

fn settled_name(id: &str, title: &str) -> String {
    GameMode::load()
        .games
        .remove(id)
        .map(|game| game.name)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| title.to_owned())
}

fn registered_games(bus: &Connection) -> Vec<i32> {
    if !matches!(presence(bus, GAMEMODED), Ok(Presence::Active)) {
        return Vec::new();
    }
    bus.call_method(
        Some(GAMEMODED),
        GAMEMODED_PATH,
        Some(GAMEMODED),
        "ListGames",
        &(),
    )
    .and_then(|reply| reply.body().deserialize::<Vec<(i32, OwnedObjectPath)>>())
    .map(|games| games.into_iter().map(|(pid, _)| pid).collect())
    .unwrap_or_default()
}

fn steam_process(steam: &str) -> Option<i32> {
    let wanted = format!("SteamAppId={steam}");
    std::fs::read_dir("/proc")
        .ok()?
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<i32>().ok())
        .filter(|pid| {
            std::fs::read(format!("/proc/{pid}/environ")).is_ok_and(|environ| {
                environ
                    .split(|byte| *byte == 0)
                    .any(|variable| variable == wanted.as_bytes())
            })
        })
        .max_by_key(|pid| {
            std::fs::read_to_string(format!("/proc/{pid}/statm"))
                .ok()
                .and_then(|pages| pages.split(' ').nth(1)?.parse::<u64>().ok())
        })
}

fn enter(bus: &Connection, pid: i32) -> Process {
    let registered = matches!(
        presence(bus, GAMEMODED),
        Ok(Presence::Active | Presence::Inactive)
    ) && gamemoded(bus, "RegisterGameByPID", pid)
        .inspect_err(|error| eprintln!("gamemoded did not take the game: {error}"))
        .is_ok_and(|answer| answer == 0);
    Process {
        pid,
        registered,
        unit: prioritize(bus, pid),
    }
}

fn leave(bus: &Connection, process: &Process) {
    if process.registered {
        let _ = gamemoded(bus, "UnregisterGameByPID", process.pid);
    }
    if let Some(unit) = &process.unit
        && weight(bus, unit).is_ok_and(|weight| weight == GAME_WEIGHT)
    {
        let _ = set_weight(bus, unit, DEFAULT_WEIGHT);
    }
}

fn gamemoded(bus: &Connection, method: &str, pid: i32) -> zbus::Result<i32> {
    bus.call_method(
        Some(GAMEMODED),
        GAMEMODED_PATH,
        Some(GAMEMODED),
        method,
        &(std::process::id() as i32, pid),
    )?
    .body()
    .deserialize()
}

fn prioritize(bus: &Connection, pid: i32) -> Option<String> {
    let unit: OwnedObjectPath = bus
        .call_method(
            Some(SYSTEMD),
            SYSTEMD_PATH,
            Some(SYSTEMD_MANAGER),
            "GetUnitByPID",
            &(pid as u32,),
        )
        .and_then(|reply| reply.body().deserialize())
        .ok()?;
    let name = String::try_from(property(bus, &unit, SYSTEMD_UNIT, "Id").ok()?).ok()?;
    let app = name.starts_with("app-") && (name.ends_with(".scope") || name.ends_with(".service"));
    (app && set_weight(bus, &name, GAME_WEIGHT).is_ok()).then_some(name)
}

fn weight(bus: &Connection, unit: &str) -> zbus::Result<u64> {
    let path: OwnedObjectPath = bus
        .call_method(
            Some(SYSTEMD),
            SYSTEMD_PATH,
            Some(SYSTEMD_MANAGER),
            "GetUnit",
            &(unit,),
        )?
        .body()
        .deserialize()?;
    let kind = match unit.ends_with(".scope") {
        true => "org.freedesktop.systemd1.Scope",
        false => "org.freedesktop.systemd1.Service",
    };
    Ok(property(bus, &path, kind, CPU_WEIGHT)?.try_into()?)
}

fn property(
    bus: &Connection,
    path: &OwnedObjectPath,
    interface: &str,
    name: &str,
) -> zbus::Result<OwnedValue> {
    bus.call_method(
        Some(SYSTEMD),
        path,
        Some(PROPERTIES),
        "Get",
        &(interface, name),
    )?
    .body()
    .deserialize()
}

fn set_weight(bus: &Connection, unit: &str, weight: u64) -> zbus::Result<()> {
    bus.call_method(
        Some(SYSTEMD),
        SYSTEMD_PATH,
        Some(SYSTEMD_MANAGER),
        "SetUnitProperties",
        &(unit, true, [(CPU_WEIGHT, Value::from(weight))].as_slice()),
    )
    .map(drop)
}

pub(super) fn rows(state: &GameState) -> Vec<Row> {
    let game = state.game.as_ref().map(|(id, _)| id.clone());
    let name = state.game.as_ref().map(|(_, name)| name.clone());
    let mut rows = vec![Row::Title {
        label: tr!("game-mode").to_owned(),
        on: state.on,
        toggle: Callback::new(move |on| choose(game.clone(), on)),
    }];
    rows.extend(name.map(Row::Header));
    if let Some(seconds) = state.replays {
        rows.push(Row::action(
            &tr!("game-mode-save-replay", seconds = seconds),
            || {
                std::thread::spawn(|| {
                    if let Err(error) = crate::screenshot::save_replay() {
                        eprintln!("the replay was not asked for: {error}");
                    }
                });
            },
        ));
    }
    rows.push(Row::Separator);
    rows.push(Row::action(tr!("game-mode-settings"), || {
        settings_pane(DOMAIN)
    }));
    rows
}

fn choose(game: Option<String>, on: bool) {
    std::thread::spawn(move || {
        let Some(game) = game else {
            let mode = match on {
                true => GameModeChoice::On,
                false => GameModeChoice::Automatic,
            };
            return keep("mode", mode.key());
        };
        if let Err(error) = store_game(&game, "on", on) {
            eprintln!("Game Mode was not changed for the game: {error}");
        }
        if on && GameMode::load().mode == GameModeChoice::Off {
            keep("mode", GameModeChoice::Automatic.key());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_game_silences_notifications_once_and_not_only_the_first_of_the_session() {
        let mut applied = Applied::default();
        let games = [true, true, false, true].map(|silences| applied.begins_silence(silences));
        assert_eq!(games, [true, false, false, true]);
    }
}
