use bk::prelude::*;
use config::{Wallpaper, WallpaperSpot, wallpaper_miniature_path};

use super::{Tile, shown_name};
use crate::localize::tr;
use crate::monitor::{Filled, Picture};
use crate::shaders::{effect_names, ground};
use crate::spots::{distinct_spots, lock_chosen, only_display, seen_spot};

#[derive(Clone, PartialEq)]
pub struct Preview {
    pub name: String,
    pub glass: Option<Picture>,
    tile: Option<Tile>,
    dark: bool,
}

impl Preview {
    pub fn picture(&self, size: (f32, f32)) -> Rect {
        match &self.glass {
            picture @ Some(Picture::Png(_)) => rect().child(Filled {
                picture: picture.clone(),
                size,
            }),
            _ => ground(self.tile.as_ref(), self.dark, size),
        }
    }
}

pub fn preview_on(spot: &WallpaperSpot) -> Preview {
    let selection = Wallpaper::load_on(spot);
    let dark = selection.dark(config::appearance().scheme.is_dark());
    let tile = Tile::shown_by(&selection, dark);
    let miniature = || {
        let seen = wallpaper_miniature_path().filter(|_| !spot.chosen().on_lock);
        Some(Picture::Png(std::fs::read(seen?).ok()?.into()))
    };
    let effects = effect_names(&selection);
    let name = shown_name(selection.shuffle.as_deref(), tile.as_ref());
    Preview {
        name: match effects.is_empty() {
            true => name,
            false => tr!(
                "wallpaper-with-effects",
                name = name,
                effects = effects.join(", ")
            ),
        },
        glass: tile
            .as_ref()
            .and_then(|tile| tile.glass(dark))
            .or_else(miniature),
        tile,
        dark,
    }
}

pub fn lock_preview() -> Preview {
    lock_chosen().aimed(|| {
        let preview = preview_on(&seen_spot());
        match distinct_spots(only_display().as_deref()).len() {
            0 | 1 => preview,
            _ => Preview {
                name: tr!("wallpaper-varied").to_owned(),
                ..preview
            },
        }
    })
}
