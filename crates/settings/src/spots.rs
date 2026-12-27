use std::cell::RefCell;
use std::io::Result;

use bk::prelude::*;
use config::{Wallpaper, WallpaperSpot, current_desktop};

use crate::wallpaper::{choose_display, displays, seen_spot};

thread_local! {
    static ONLY: RefCell<Option<String>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy)]
pub struct Chosen {
    pub only: State<Option<String>>,
    pub display: State<Option<String>>,
}

pub fn use_chosen() -> Chosen {
    Chosen {
        only: use_state(|| None),
        display: use_state(|| None),
    }
}

impl Chosen {
    pub fn only_on(mut self, wanted: Option<String>) {
        ONLY.replace(wanted.clone());
        self.only.set(wanted.clone());
        choose_display(self.display, wanted);
    }
}

pub fn only_display() -> Option<String> {
    let only = ONLY.with_borrow(Clone::clone)?;
    let displays = displays();
    let named = displays.iter().any(|(identity, _)| *identity == only);
    (named && displays.len() > 1).then_some(only)
}

pub fn seen_spots(only: Option<&str>) -> Vec<WallpaperSpot> {
    let desktop = current_desktop();
    let displays = displays().into_iter().map(|(identity, _)| identity);
    let displays: Vec<String> = displays
        .filter(|identity| only.is_none_or(|only| only == identity))
        .collect();
    if displays.is_empty() {
        return vec![seen_spot()];
    }
    let spot = |identity| WallpaperSpot {
        desktop,
        display: Some(identity),
    };
    displays.into_iter().map(spot).collect()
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
