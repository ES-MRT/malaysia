use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bk::prelude::Bytes;
use bk::style::{continuous_corner, text};
use bk::symbol::{Image, Symbol};
use ctdesign::CAPTION;
use freya_core::elements::image::{AspectRatio, ImageCover, ImageHandle};
use freya_core::prelude::*;
use freya_engine::prelude::{SkData, SkImage};
use malaysia_config::{Album, WidgetSize};
use malaysia_design::WIDGET_INSET;
use torin::prelude::Size;

use super::{Tones, points};
use crate::localize::tr;
use crate::menubar::clock::use_clock;
use crate::thumbnails::{thumbnail, use_made};

const PICTURES: [&str; 4] = ["jpg", "jpeg", "png", "webp"];
const PIXELS: u32 = 1024;
const STRIDE: usize = 7919;

fn hours() -> usize {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as usize / 3600)
}

fn folder() -> Option<PathBuf> {
    ctappearance::xdg::user_dirs()
        .into_iter()
        .find_map(|(name, path)| (name == "PICTURES").then_some(path))
        .or_else(|| Some(ctappearance::xdg::home()?.join("Pictures")))
}

fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| PICTURES.contains(&&*extension.to_lowercase()))
}

fn entries(folder: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
}

pub fn albums() -> Vec<Album> {
    let mut names: Vec<String> = folder()
        .iter()
        .flat_map(|folder| entries(folder))
        .filter(|path| path.is_dir())
        .filter_map(|path| path.file_name()?.to_str().map(str::to_owned))
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.into_iter().map(Album::from).collect()
}

fn photo(album: Album, turn: usize) -> Option<PathBuf> {
    let mut photos: Vec<PathBuf> = entries(&folder()?.join(album.folder()))
        .flat_map(|path| match path.is_dir() {
            true => entries(&path).collect(),
            false => vec![path],
        })
        .filter(|path| is_picture(path))
        .collect();
    photos.sort();
    let chosen = turn.wrapping_mul(STRIDE).checked_rem(photos.len())?;
    Some(photos.swap_remove(chosen))
}

#[derive(PartialEq)]
pub struct Photos {
    pub size: WidgetSize,
    pub album: Album,
    pub radius: f32,
    pub tones: Tones,
}

impl Component for Photos {
    fn render_key(&self) -> DiffKey {
        (&(self.size as u8, self.album)).into()
    }

    fn render(&self) -> impl IntoElement {
        let (size, album, tones) = (self.size, self.album, self.tones);
        let clock = use_clock();
        let made = use_made(|| {});
        let hour = use_memo(move || {
            clock.read();
            hours()
        });
        let photo = use_memo(move || photo(album, *hour.read() + size as usize));
        let picture = use_memo(move || {
            made.read();
            let bytes = Bytes::from(thumbnail(photo.read().as_ref()?, PIXELS)?);
            let decoded = SkImage::from_encoded(SkData::new_copy(&bytes))?;
            Some(ImageHandle::new(decoded, bytes))
        });
        let room = points(size);
        if let Some(picture) = &*picture.read() {
            return image(picture.clone())
                .width(Size::px(room.width))
                .height(Size::px(room.height))
                .aspect_ratio(AspectRatio::Max)
                .image_cover(ImageCover::Center)
                .corner_radius(continuous_corner(self.radius))
                .into_element();
        }
        rect()
            .expanded()
            .center()
            .spacing(WIDGET_INSET)
            .child(Image::system(Symbol::Photo).color(tones.secondary))
            .maybe_child(photo.read().is_none().then(|| {
                let empty = match album.is_every_photo() {
                    true => tr!("widget-photos-empty"),
                    false => tr!("widget-album-empty"),
                };
                text(empty, CAPTION, tones.secondary)
                    .width(Size::px(room.width - 2.0 * WIDGET_INSET))
                    .text_align(TextAlign::Center)
                    .max_lines(3)
            }))
            .into_element()
    }
}
