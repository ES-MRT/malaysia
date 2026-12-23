use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bk::prelude::Bytes;
use bk::style::{continuous_corner, text};
use bk::symbol::{Image, Symbol};
use ctdesign::CAPTION;
use freya_core::prelude::*;
use malaysia_config::WidgetSize;
use malaysia_design::WIDGET_INSET;
use simple::thumbnailing::declared::declared_size;
use torin::prelude::{Position, Size, Size2D};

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

fn photo(turn: usize) -> Option<PathBuf> {
    let mut photos: Vec<PathBuf> = entries(&folder()?)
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

fn filling(picture: Bytes, room: Size2D) -> Rect {
    let (width, height) = declared_size(&picture).unwrap_or((1, 1));
    let (width, height) = (width.max(1) as f32, height.max(1) as f32);
    let scale = (room.width / width).max(room.height / height);
    let (width, height) = (width * scale, height * scale);
    rect()
        .position(
            Position::new_absolute()
                .left((room.width - width) / 2.0)
                .top((room.height - height) / 2.0),
        )
        .child(Image::data(picture).frame(width, height))
}

#[derive(PartialEq)]
pub struct Photos {
    pub size: WidgetSize,
    pub radius: f32,
    pub tones: Tones,
}

impl Component for Photos {
    fn render_key(&self) -> DiffKey {
        DiffKey::U64(self.size as u64)
    }

    fn render(&self) -> impl IntoElement {
        let (size, tones) = (self.size, self.tones);
        let clock = use_clock();
        let made = use_made(|| {});
        let hour = use_memo(move || {
            clock.read();
            hours()
        });
        let photo = use_memo(move || photo(*hour.read() + size as usize));
        let picture = use_memo(move || {
            made.read();
            thumbnail(photo.read().as_ref()?, PIXELS).map(Bytes::from)
        });
        let room = points(size);
        let frame = rect()
            .width(Size::px(room.width))
            .height(Size::px(room.height))
            .corner_radius(continuous_corner(self.radius))
            .overflow(Overflow::Clip)
            .center();
        if let Some(picture) = &*picture.read() {
            return frame.child(filling(picture.clone(), room));
        }
        frame
            .spacing(WIDGET_INSET)
            .child(Image::system(Symbol::Photo).color(tones.secondary))
            .maybe_child(photo.read().is_none().then(|| {
                text(tr!("widget-photos-empty"), CAPTION, tones.secondary)
                    .width(Size::px(room.width - 2.0 * WIDGET_INSET))
                    .text_align(TextAlign::Center)
                    .max_lines(3)
            }))
    }
}
