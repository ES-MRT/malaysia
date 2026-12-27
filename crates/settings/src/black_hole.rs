use bk::prelude::*;
use freya_engine::prelude::{SkData, SkImage, raster_n32_premul};
use people::{Still, pixels};

use crate::wallpaper::Tile;

pub const ABOVE_THE_PICTURE: i16 = 8;

pub fn ground_still(tile: Option<&Tile>, dark: bool) -> Still {
    tile.and_then(|tile| decoded(&std::fs::read(tile.still(dark)?).ok()?))
        .unwrap_or_else(|| {
            let [red, green, blue] = tile.map(Tile::flat).unwrap_or_default();
            Still {
                width: 1,
                height: 1,
                pixels: vec![red, green, blue, 255].into(),
            }
        })
}

pub fn ground_key(tile: Option<&Tile>, dark: bool) -> DiffKey {
    DiffKey::from(&(tile.and_then(|tile| tile.still(dark)), tile.map(Tile::flat)))
}

fn decoded(picture: &[u8]) -> Option<Still> {
    let picture = SkImage::from_encoded(SkData::new_copy(picture))?;
    let mut surface = raster_n32_premul((picture.width(), picture.height()))?;
    surface.canvas().draw_image(&picture, (0.0, 0.0), None);
    pixels(&mut surface)
}
