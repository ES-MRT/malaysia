use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

use malaysia_search::formats::{self, MAX_FILE};
use malaysia_search::frame::{self, Reply};
use malaysia_search::sandbox;

fn open(path: &std::path::Path) -> Option<File> {
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
        .ok()?;
    file.metadata().ok()?.is_file().then_some(file)
}

fn main() {
    // SAFETY: closes inherited descriptors above stdio; nothing in this process holds them.
    unsafe { libc::syscall(libc::SYS_close_range, 3, u32::MAX, 0) };
    let Ok(batch) = frame::read_batch(&mut io::stdin().lock()) else {
        std::process::exit(2);
    };
    let files: Vec<Option<File>> = batch.iter().map(|(_, path)| open(path)).collect();
    let descriptors: Vec<i32> = files.iter().flatten().map(AsRawFd::as_raw_fd).collect();
    let confinement = sandbox::confine(&descriptors);
    let mut out = io::stdout().lock();
    let ready = frame::reply(&mut out, &Reply::Ready(confinement));
    if ready.is_err() || (confinement.landlock == 0 && !confinement.seccomp) {
        std::process::exit(3);
    }
    for (index, ((format, _), file)) in batch.iter().zip(files).enumerate() {
        let index = index as u32;
        let _ = frame::reply(&mut out, &Reply::Begin(index)).and_then(|()| out.flush());
        let mut bytes = Vec::new();
        if let Some(file) = file {
            let _ = file.take(MAX_FILE).read_to_end(&mut bytes);
        }
        let text = formats::extract(*format, &bytes);
        if frame::reply(&mut out, &Reply::Text(index, text)).is_err() {
            std::process::exit(1);
        }
    }
    let _ = frame::reply(&mut out, &Reply::Done).and_then(|()| out.flush());
}
