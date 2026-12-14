use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use malaysia_search::formats::Format;
use malaysia_search::frame::{self, Confinement, Replies, Reply};
use malaysia_search::sandbox;
use nix::poll::{PollFd, PollFlags, PollTimeout, poll};

use crate::system;

const PER_FILE: Duration = Duration::from_secs(10);
const PER_BATCH: Duration = Duration::from_secs(60);

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Text(String),
    Failed,
    Skipped,
}

pub struct Ran {
    pub confinement: Option<Confinement>,
    pub outcomes: Vec<Outcome>,
}

pub fn program() -> Option<PathBuf> {
    let program = std::env::current_exe()
        .ok()?
        .with_file_name("malaysia-search-extract");
    program.is_file().then_some(program)
}

pub fn run(program: &Path, files: &[(Format, PathBuf)]) -> Ran {
    let mut ran = Ran {
        confinement: None,
        outcomes: files.iter().map(|_| Outcome::Skipped).collect(),
    };
    let mut command = Command::new(program);
    command
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // SAFETY: the hook only makes syscalls, which is sound between fork and exec.
    unsafe {
        command.pre_exec(|| {
            sandbox::limit_child();
            system::idle_priority();
            Ok(())
        });
    }
    let Ok(mut child) = command.spawn() else {
        return ran;
    };
    let listed: Vec<(Format, &Path)> = files
        .iter()
        .map(|(format, path)| (*format, path.as_path()))
        .collect();
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(&frame::batch(&listed));
    }
    let Some(mut output) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return ran;
    };
    let begun = Instant::now();
    let (mut replies, mut current, mut file_deadline) =
        (Replies::default(), None, begun + PER_FILE);
    let mut buffer = vec![0; 64 << 10];
    let finished = 'reading: loop {
        let deadline = file_deadline.min(begun + PER_BATCH);
        let left = deadline.saturating_duration_since(Instant::now());
        let timeout =
            PollTimeout::try_from(left.as_millis().min(60_000) as i32).unwrap_or(PollTimeout::ZERO);
        let mut fds = [PollFd::new(output.as_fd(), PollFlags::POLLIN)];
        match poll(&mut fds, timeout) {
            Ok(0) => break false,
            Ok(_) => {}
            Err(nix::errno::Errno::EINTR) => continue,
            Err(_) => break false,
        }
        let read = match output.read(&mut buffer) {
            Ok(0) | Err(_) => break false,
            Ok(read) => read,
        };
        replies.feed(&buffer[..read]);
        loop {
            match replies.next(files.len()) {
                Ok(None) => break,
                Ok(Some(Reply::Ready(confinement))) => ran.confinement = Some(confinement),
                Ok(Some(Reply::Begin(file))) => {
                    current = Some(file as usize);
                    file_deadline = Instant::now() + PER_FILE;
                }
                Ok(Some(Reply::Text(file, text))) => {
                    ran.outcomes[file as usize] = Outcome::Text(text);
                    current = None;
                }
                Ok(Some(Reply::Done)) => break 'reading true,
                Err(_) => break 'reading false,
            }
        }
    };
    if !finished {
        let _ = child.kill();
        if let Some(file) = current {
            ran.outcomes[file] = Outcome::Failed;
        }
    }
    let _ = child.wait();
    ran
}
