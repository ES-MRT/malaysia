use std::path::Path;
use std::sync::{LazyLock, Mutex, PoisonError};

use bk::prelude::Bytes;
use bk::symbol::Image;
use freya_core::prelude::*;
use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::StreamExt;
use services::bus::SETTLE;
use simple::thumbnailing::declared::declared_size;
use simple::thumbnailing::queue::{Event, Failure, Generator, Priority, Queue, Request};
use simple::thumbnailing::{cache, sandbox};

const WORKERS: usize = 2;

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
