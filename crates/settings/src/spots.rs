use std::cell::Cell;
use std::io::Result;

use bk::prelude::*;
use config::{Wallpaper, WallpaperSpot, current_desktop, display_identity, offers};

use crate::displays::display_name;

thread_local! {
    static ON_LOCK: Cell<bool> = const { Cell::new(false) };
    static CHOSEN: [Chosen; 2] = [false, true].map(Chosen::new);
}

#[derive(Clone, Copy)]
pub struct Chosen {
    pub only: State<Option<String>>,
    pub display: State<Option<String>>,
    on_lock: bool,
}

pub fn use_chosen() -> Chosen {
    chosen_on(false)
}

pub fn lock_chosen() -> Chosen {
    chosen_on(true)
}

fn chosen_on(on_lock: bool) -> Chosen {
    CHOSEN.with(|chosen| chosen[usize::from(on_lock)])
}

impl Chosen {
    fn new(on_lock: bool) -> Chosen {
        Chosen {
            only: State::create_global(None),
            display: State::create_global(None),
            on_lock,
        }
    }

    pub fn only_on(mut self, wanted: Option<String>) {
        self.only.set(wanted.clone());
        self.display.set(wanted);
    }

    pub fn is_linked(self) -> bool {
        self.on_lock && !Wallpaper::has_own_on_lock()
    }

    pub fn aimed<T>(self, act: impl FnOnce() -> T) -> T {
        let before = ON_LOCK.replace(self.on_lock);
        let done = act();
        ON_LOCK.set(before);
        done
    }
}

pub fn edited() -> Chosen {
    chosen_on(ON_LOCK.get())
}

pub fn edits_lock() -> bool {
    ON_LOCK.get()
}

pub fn use_lock_edited() {
    use_hook(|| ON_LOCK.set(true));
    use_drop(|| ON_LOCK.set(false));
}

pub fn displays() -> Vec<(String, String)> {
    let offered = offers();
    let mut named: Vec<(bool, String, String)> = offered
        .iter()
        .map(|(connector, offer)| {
            let name = display_name(&offered, connector);
            (!offer.main, display_identity(connector), name)
        })
        .collect();
    named.sort();
    let named = named.into_iter();
    named.map(|(_, identity, name)| (identity, name)).collect()
}

fn spot_on(display: Option<String>) -> WallpaperSpot {
    let on_lock = edits_lock();
    WallpaperSpot {
        desktop: current_desktop().filter(|_| !on_lock),
        display,
        on_lock,
    }
}

pub fn seen_spot() -> WallpaperSpot {
    let displays = displays();
    let wanted = edited().display.peek().clone();
    let shown = displays
        .iter()
        .find(|(identity, _)| Some(identity) == wanted.as_ref())
        .or(displays.first());
    spot_on(shown.map(|(identity, _)| identity.clone()))
}

pub fn edited_spot() -> WallpaperSpot {
    seen_spot().chosen()
}

pub fn sharing_displays() -> Vec<(String, String)> {
    let edited = edited_spot();
    let mut displays = displays();
    displays.retain(|(identity, _)| spot_on(Some(identity.clone())).chosen() == edited);
    displays
}

pub fn following_display() -> Option<String> {
    let first = sharing_displays().into_iter().next();
    let shown = seen_spot().display;
    shown.filter(|shown| first.is_some_and(|(first, _)| first != *shown))
}

pub fn only_display() -> Option<String> {
    let only = edited().only.peek().clone()?;
    let displays = displays();
    let named = displays.iter().any(|(identity, _)| *identity == only);
    (named && displays.len() > 1).then_some(only)
}

pub fn seen_spots(only: Option<&str>) -> Vec<WallpaperSpot> {
    let displays = displays().into_iter().map(|(identity, _)| identity);
    let displays: Vec<String> = displays
        .filter(|identity| only.is_none_or(|only| only == identity))
        .collect();
    if displays.is_empty() {
        return vec![seen_spot()];
    }
    displays.into_iter().map(Some).map(spot_on).collect()
}

pub fn distinct_spots(only: Option<&str>) -> Vec<WallpaperSpot> {
    let mut spots = Vec::new();
    for spot in seen_spots(only) {
        let chosen = spot.chosen();
        if !spots.contains(&chosen) {
            spots.push(chosen);
        }
    }
    spots
}

fn edit_on(only: Option<String>, store: impl Fn(&WallpaperSpot) -> Result<()>) -> Result<()> {
    let mut spots = distinct_spots(only.as_deref());
    if only.is_some()
        && let Some(shared) = spots.iter_mut().find(|spot| spot.display.is_none())
    {
        shared.display = only;
        Wallpaper::make_own(shared)?;
    }
    spots.iter().try_for_each(store)
}

pub fn edit(store: impl Fn(&WallpaperSpot) -> Result<()>) -> Result<()> {
    edit_on(only_display(), store)
}

pub fn choose_on(only: Option<String>, store: impl Fn(&WallpaperSpot) -> Result<()>) -> Result<()> {
    let every = seen_spots(None);
    if only.is_none() && every.len() > 1 {
        every.iter().try_for_each(Wallpaper::show_on_all_displays)?;
    }
    edit_on(only, store)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lock_screen_and_the_desktop_keep_their_own_display() {
        lock_chosen().only_on(Some("lock".into()));
        use_chosen().only_on(Some("desktop".into()));
        let only = || edited().only.peek().clone();
        assert_eq!(
            lock_chosen().aimed(|| (edits_lock(), only())),
            (true, Some("lock".into()))
        );
        assert_eq!((edits_lock(), only()), (false, Some("desktop".into())));
    }
}
