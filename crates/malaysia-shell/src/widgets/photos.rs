use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bk::prelude::Bytes;
use bk::style::{continuous_corner, text};
use bk::symbol::{Image, Symbol};
use bk::theme::color;
use ctdesign::{CAPTION, Font, Rgba, TITLE, TITLE_3};
use freya_core::elements::image::{AspectRatio, ImageCover, ImageHandle};
use freya_core::prelude::*;
use freya_engine::prelude::{SkData, SkImage};
use malaysia_config::{Source, WidgetSize};
use malaysia_design::{
    WIDGET_AVATAR_SHADOW, WIDGET_INSET, WIDGET_LIST_GAP, WIDGET_PADDING, WIDGET_PHOTO_SHADE,
    WIDGET_PLAY, WIDGET_PLAY_OPACITY, WIDGET_RADIUS, WIDGET_SKY_INK,
};
use torin::prelude::{Alignment, Position, Size};

use super::cards::across;
use super::files::{day_written, entries, has_extension, user_folder};
use super::light::{OVER_PICTURES, edge_light};
use super::listing::Tap;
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
    user_folder("PICTURES", "Pictures")
}

pub(super) fn decoded(picture: Bytes) -> Option<ImageHandle> {
    let decoded = SkImage::from_encoded(SkData::new_copy(&picture))?;
    Some(ImageHandle::new(decoded, picture))
}

pub fn albums() -> Vec<String> {
    let mut names: Vec<String> = folder()
        .iter()
        .flat_map(|folder| entries(folder))
        .filter(|path| path.is_dir())
        .filter_map(|path| path.file_name()?.to_str().map(str::to_owned))
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

fn title(photo: &Path) -> String {
    let album = photo
        .parent()
        .filter(|album| Some(*album) != folder().as_deref());
    match album.and_then(Path::file_name) {
        Some(name) => name.to_string_lossy().into_owned(),
        None => tr!("widget-photos").to_owned(),
    }
}

fn caption(photo: PathBuf, size: WidgetSize) -> Rect {
    let small = size == WidgetSize::Small;
    let (inset, font, side) = match small {
        true => (WIDGET_INSET, TITLE_3, WIDGET_PLAY[0]),
        false => (WIDGET_PADDING, TITLE, WIDGET_PLAY[1]),
    };
    let [below, blur] = WIDGET_AVATAR_SHADOW;
    let words = |words: String, font: Font| {
        text(words, font, WIDGET_SKY_INK)
            .font_weight(700)
            .width(Size::fill())
            .max_lines(2)
            .text_overflow(TextOverflow::Ellipsis)
            .text_shadow(TextShadow::new(
                color(WIDGET_PHOTO_SHADE),
                (0.0, below),
                f64::from(blur) / 2.0,
            ))
    };
    let title = title(&photo);
    let (year, ..) = day_written(&photo);
    let play = Tap {
        shown: rect()
            .width(Size::px(side))
            .height(Size::px(side))
            .corner_radius(side / 2.0)
            .background(color(Rgba {
                a: WIDGET_PLAY_OPACITY,
                ..WIDGET_SKY_INK
            }))
            .center()
            .child(
                Image::system(Symbol::Play)
                    .size(side / 2.0)
                    .color(WIDGET_SKY_INK),
            )
            .into_element(),
        room: (Size::Inner, Size::Inner),
        name: tr!("widget-photos-open").to_owned(),
        tapped: (move |()| {
            spawn(bk::portal::open_file(photo.clone(), false));
        })
        .into(),
    };
    across()
        .position(Position::new_absolute().left(0.0).bottom(0.0))
        .layer(OVER_PICTURES + 1)
        .cross_align(Alignment::End)
        .padding(inset)
        .spacing(WIDGET_LIST_GAP)
        .child(
            rect()
                .width(Size::flex(1.0))
                .child(words(title, font))
                .child(words(year.to_string(), CAPTION)),
        )
        .child(play)
}

fn photo(album: Source, turn: usize) -> Option<PathBuf> {
    let mut photos: Vec<PathBuf> = entries(&folder()?.join(album.name()))
        .flat_map(|path| match path.is_dir() {
            true => entries(&path).collect(),
            false => vec![path],
        })
        .filter(|path| has_extension(path, &PICTURES))
        .collect();
    photos.sort();
    let chosen = turn.wrapping_mul(STRIDE).checked_rem(photos.len())?;
    Some(photos.swap_remove(chosen))
}

#[derive(PartialEq)]
pub struct Photos {
    pub size: WidgetSize,
    pub album: Source,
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
            decoded(Bytes::from(thumbnail(photo.read().as_ref()?, PIXELS)?))
        });
        let room = points(size);
        if let Some(picture) = &*picture.read() {
            let picture = image(picture.clone())
                .width(Size::px(room.width))
                .height(Size::px(room.height))
                .aspect_ratio(AspectRatio::Max)
                .image_cover(ImageCover::Center)
                .corner_radius(continuous_corner(WIDGET_RADIUS));
            return rect()
                .expanded()
                .child(picture)
                .maybe_child(photo.read().clone().map(|photo| caption(photo, size)))
                .child(edge_light(1.0 - tones.edge_light))
                .into_element();
        }
        rect()
            .expanded()
            .center()
            .spacing(WIDGET_INSET)
            .child(Image::system(Symbol::Photo).color(tones.secondary))
            .maybe_child(photo.read().is_none().then(|| {
                let empty = match album.is_usual() {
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
