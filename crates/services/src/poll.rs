use std::ffi::CString;
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::time::Duration;

use freya_core::prelude::*;
use futures_channel::mpsc::unbounded;
use futures_util::StreamExt;

const LOOK_AGAIN: Duration = Duration::from_secs(3);
const ENTRIES: u32 = libc::IN_CREATE | libc::IN_DELETE | libc::IN_MOVE;

pub fn use_polled<T: Send + PartialEq + 'static>(
    every: Duration,
    first: impl FnOnce() -> T,
    read: impl FnMut() -> T + Send + 'static,
) -> State<T> {
    use_awaited(|| move || std::thread::sleep(every), first, read)
}

pub fn use_awaited<T: Send + PartialEq + 'static, W: FnMut() + Send + 'static>(
    follow: impl FnOnce() -> W,
    first: impl FnOnce() -> T,
    read: impl FnMut() -> T + Send + 'static,
) -> State<T> {
    let mut latest = use_state(first);
    use_hook(move || {
        let (mut wait, mut read) = (follow(), read);
        let (sender, mut readings) = unbounded();
        std::thread::spawn(move || {
            while sender.unbounded_send(read()).is_ok() {
                wait();
            }
        });
        spawn(async move {
            while let Some(reading) = readings.next().await {
                latest.set_if_modified(reading);
            }
        });
    });
    latest
}

pub fn use_polled_while_drawn<T: Send + 'static>(
    every: Duration,
    mut read: impl FnMut() -> T + Send + 'static,
) -> State<Option<T>> {
    let mut latest = use_state(|| None);
    use_hook(move || {
        let (ask, asked) = std::sync::mpsc::channel();
        let (sender, mut readings) = unbounded();
        std::thread::spawn(move || {
            while asked.recv().is_ok() && sender.unbounded_send(read()).is_ok() {
                std::thread::sleep(every);
            }
        });
        let (ticker, window) = (RenderingTicker::get(), Platform::get().current_window());
        spawn(async move {
            loop {
                window.send(UserEvent::RequestRedraw);
                ticker.tick().await;
                if ask.send(()).is_err() {
                    return;
                }
                let Some(reading) = readings.next().await else {
                    return;
                };
                latest.set(Some(reading));
            }
        });
    });
    latest
}

pub(crate) fn readiness(path: &str) -> impl FnMut() + Send + 'static {
    let file = File::open(path).ok();
    move || match &file {
        Some(file) => wait_readable(file),
        None => std::thread::sleep(LOOK_AGAIN),
    }
}

pub fn changes_in(folders: Vec<PathBuf>) -> impl FnMut() + Send + 'static {
    let inotify = unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) };
    let mut inotify = (inotify >= 0).then(|| unsafe { File::from_raw_fd(inotify) });
    if let Some(inotify) = &inotify {
        watch(inotify, &folders);
    }
    move || {
        let Some(inotify) = &mut inotify else {
            return std::thread::sleep(LOOK_AGAIN);
        };
        wait_readable(inotify);
        let mut events = [0; 4096];
        while inotify.read(&mut events).is_ok_and(|read| read > 0) {}
        watch(inotify, &folders);
    }
}

fn watch(inotify: &File, folders: &[PathBuf]) {
    for folder in folders {
        folder.ancestors().enumerate().any(|(above, folder)| {
            let mask = match above {
                0 => ENTRIES,
                _ => ENTRIES | libc::IN_ONESHOT,
            };
            CString::new(folder.as_os_str().as_bytes()).is_ok_and(|folder| {
                (unsafe { libc::inotify_add_watch(inotify.as_raw_fd(), folder.as_ptr(), mask) })
                    >= 0
            })
        });
    }
}

fn wait_readable(file: &File) {
    let mut ready = libc::pollfd {
        fd: file.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    unsafe { libc::poll(&mut ready, 1, -1) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn a_folder_made_later_is_followed_from_then_on() {
        let base = std::env::temp_dir().join(format!("services-changes-{}", std::process::id()));
        let folder = base.join("above/shaders");
        std::fs::create_dir_all(&base).unwrap();
        let mut wait = changes_in(vec![folder.clone()]);
        let (changed, changes) = channel();
        std::thread::spawn(move || {
            loop {
                wait();
                if changed.send(()).is_err() {
                    return;
                }
            }
        });
        let seen = || changes.recv_timeout(Duration::from_secs(5)).is_ok();
        let settled = || while changes.recv_timeout(Duration::from_millis(200)).is_ok() {};
        std::fs::create_dir(base.join("above")).unwrap();
        assert!(seen());
        settled();
        std::fs::create_dir(&folder).unwrap();
        assert!(seen());
        settled();
        for name in ["first", "second"] {
            std::fs::write(folder.join(name), "").unwrap();
            assert!(seen());
            settled();
        }
        std::fs::remove_dir_all(&base).unwrap();
    }
}
