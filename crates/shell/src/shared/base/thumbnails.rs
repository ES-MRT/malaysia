use std::fs::metadata;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use bk::prelude::Bytes;
use bk::symbol::Image;
use config::WallpaperSpot;
use freya_core::elements::image::ImageHandle;
use freya_core::prelude::*;
use freya_engine::prelude::{SkData, SkImage};
use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::StreamExt;
use services::bus::SETTLE;
use simple::thumbnailing::declared::declared_size;
use simple::thumbnailing::queue::{Event, Failure, Generator, Priority, Queue, Request};
use simple::thumbnailing::{cache, sandbox};

pub(crate) const MAX_PICTURE_BYTES: u64 = 32 << 20;

const WORKERS: usize = 2;
const MOST_PIXELS: i64 = 1 << 26;

static GENERATOR: LazyLock<Option<Generator>> = LazyLock::new(|| {
    sandbox::available()
        .then(std::env::current_exe)?
        .ok()
        .and_then(Generator::new)
});
static WATCHERS: Mutex<Vec<UnboundedSender<()>>> = Mutex::new(Vec::new());
static QUEUE: LazyLock<Queue> = LazyLock::new(|| {
    Queue::new(
        WORKERS,
        |uri, mime, pixels| {
            GENERATOR
                .as_ref()
                .ok_or(Failure::NotSaved)?
                .make(uri, mime, pixels)
        },
        |event| {
            if matches!(event, Event::Ready(..)) {
                WATCHERS
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .retain(|watcher| watcher.unbounded_send(()).is_ok());
            }
        },
    )
});

pub fn use_made(mut on_made: impl FnMut() + 'static) -> State<usize> {
    let mut made = use_state(|| 0);
    use_hook(move || {
        let (watcher, mut thumbnails) = unbounded();
        {
            let mut watchers = WATCHERS.lock().unwrap_or_else(PoisonError::into_inner);
            watchers.retain(|watcher| !watcher.is_closed());
            watchers.push(watcher);
        }
        spawn(async move {
            while thumbnails.next().await.is_some() {
                while thumbnails.try_recv().is_ok() {}
                on_made();
                *made.write() += 1;
                async_io::Timer::after(SETTLE).await;
            }
        });
    });
    made
}

pub fn encoded(picture: &[u8]) -> Option<SkImage> {
    SkImage::from_encoded(SkData::new_copy(picture))
        .filter(|picture| i64::from(picture.width()) * i64::from(picture.height()) <= MOST_PIXELS)
}

pub fn fitted(picture: Bytes, side: f32) -> Image {
    let (width, height) = declared_size(&picture).unwrap_or((1, 1));
    let scale = side / width.max(height).max(1) as f32;
    Image::data(picture).frame(width as f32 * scale, height as f32 * scale)
}

pub fn thumbnail(path: &Path, pixels: u32) -> Option<Vec<u8>> {
    let modified = cache::mtime(path)?;
    let uri = ctappearance::file_uri(path);
    let cached = cache::current(&ctappearance::xdg::cache_home()?, &uri, &modified, pixels);
    if cached.is_none() && path.is_file() {
        let mime = String::new();
        QUEUE.push(&[Request { uri, mime }], pixels, Priority::Visible);
    }
    std::fs::read(cached?).ok()
}

pub fn made_once(path: &Path, pixels: u32, made: State<usize>) -> Option<Vec<u8>> {
    let made_before = thumbnail(path, pixels);
    if made_before.is_none() {
        made.read();
    }
    made_before
}

pub(crate) fn file_within(path: &Path, largest: u64) -> bool {
    metadata(path).is_ok_and(|file| file.is_file() && (1..=largest).contains(&file.len()))
}

pub(crate) fn wallpaper_picture() -> Option<ImageHandle> {
    let wallpaper = config::Wallpaper::load_on(&WallpaperSpot::main_display());
    let fallback = std::env::var_os("MALAYSIA_WALLPAPER").map(PathBuf::from);
    let dark = config::appearance().scheme.is_dark();
    let animated = wallpaper.solar().is_some()
        || wallpaper
            .ink()
            .is_some_and(|ink| ink.shown || fallback.is_none());
    let path = match animated {
        true => wallpaper.animated_still(dark)?,
        false => wallpaper.picture.clone().or(fallback)?,
    };
    let bytes = Bytes::from(std::fs::read(path).ok()?);
    let decoded = SkImage::from_encoded(SkData::new_copy(&bytes))?;
    Some(ImageHandle::new(decoded, bytes))
}

pub(crate) fn decoded(picture: Bytes) -> Option<ImageHandle> {
    let decoded = encoded(&picture)?;
    Some(ImageHandle::new(decoded, picture))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(side: u32, check: u32) -> Vec<u8> {
        let head = [
            &side.to_be_bytes()[..],
            &side.to_be_bytes(),
            &[1, 0, 0, 0, 0],
        ]
        .concat();
        [
            &b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"[..],
            &head,
            &check.to_be_bytes(),
            b"\0\0\0\x02IDAT\x78\x9c\x62\xa4\x91\x2b",
        ]
        .concat()
    }

    #[test]
    fn a_picture_that_says_it_is_huge_is_not_shown() {
        assert!(encoded(&png(100, 0x5899_a8f9)).is_some());
        assert!(encoded(&png(20_000, 0xcb0b_7b94)).is_none());
    }

    #[test]
    fn a_file_that_reports_no_length_is_not_taken_as_a_picture() {
        assert!(!file_within(
            Path::new("/proc/self/status"),
            MAX_PICTURE_BYTES
        ));
        assert!(file_within(&std::env::current_exe().unwrap(), u64::MAX));
    }
}
