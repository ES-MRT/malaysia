mod index;
mod rules;
mod service;
mod system;

use std::os::fd::AsFd;
use std::sync::Arc;
use std::sync::mpsc;

use malaysia_config::{Change, Haibara, Watch};
use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
use nix::sys::signal::{SigSet, Signal, kill};
use nix::unistd::Pid;

use crate::index::Index;
use crate::service::Update;

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    migrate();
    if arguments.get(1).map(String::as_str) == Some("--locate") {
        index::locate(&arguments[2..]);
        return;
    }
    let mut stopping = SigSet::empty();
    stopping.add(Signal::SIGTERM);
    stopping.add(Signal::SIGINT);
    if stopping.thread_block().is_err() {
        std::process::exit(1);
    }
    let (updates, received) = mpsc::channel();
    let changed = updates.clone();
    let index = Arc::new(Index::start(Haibara::load(), move || {
        let _ = changed.send(Update::All);
    }));
    let connection = match service::serve(Arc::clone(&index), updates.clone()) {
        Ok(connection) => connection,
        Err(error) => {
            eprintln!("haibarad: {error}");
            std::process::exit(1);
        }
    };
    let departures = connection.clone();
    std::thread::spawn(move || {
        service::watch_departures(departures, updates);
        let _ = kill(Pid::this(), Signal::SIGTERM);
    });
    let settings = Arc::clone(&index);
    std::thread::spawn(move || watch_settings(&settings));
    std::thread::spawn(move || service::run(connection, received));
    let _ = stopping.wait();
    index.flush();
}

fn migrate() {
    let config = ctappearance::config_dir();
    let cache = ctappearance::xdg::cache_home().map(|cache| cache.join("malaysia"));
    let moves = [
        Some((config.join("search.domain"), config.join("haibara.domain"))),
        cache.map(|cache| (cache.join("search"), cache.join("haibara"))),
    ];
    for (old, new) in moves.into_iter().flatten() {
        if old.exists() && !new.exists() {
            let _ = std::fs::rename(old, new);
        }
    }
}

fn watch_settings(index: &Index) {
    let Ok(mut watch) = Watch::new() else { return };
    let search = Change::Defaults(Some("haibara.domain".into()));
    loop {
        let mut fds = [PollFd::new(watch.as_fd(), PollFlags::POLLIN)];
        if poll(&mut fds, PollTimeout::NONE).is_err_and(|error| error != nix::errno::Errno::EINTR) {
            return;
        }
        let Ok(changes) = watch.drain() else { return };
        if changes
            .iter()
            .any(|change| *change == search || *change == Change::Defaults(None))
        {
            index.configure(Haibara::load());
        }
    }
}
