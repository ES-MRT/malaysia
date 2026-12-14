mod index;
mod rules;
mod service;
mod system;

use std::os::fd::AsFd;
use std::sync::Arc;
use std::sync::mpsc;

use malaysia_config::{Change, Search, Watch};
use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
use nix::sys::signal::{SigSet, Signal, kill};
use nix::unistd::Pid;

use crate::index::Index;
use crate::service::Update;

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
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
    let index = Arc::new(Index::start(Search::load(), move || {
        let _ = changed.send(Update::All);
    }));
    let connection = match service::serve(Arc::clone(&index), updates.clone()) {
        Ok(connection) => connection,
        Err(error) => {
            eprintln!("malaysia-searchd: {error}");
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

fn watch_settings(index: &Index) {
    let Ok(mut watch) = Watch::new() else { return };
    let search = Change::Defaults(Some("search.domain".into()));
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
            index.configure(Search::load());
        }
    }
}
