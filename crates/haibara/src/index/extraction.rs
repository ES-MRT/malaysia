use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use haibara::formats::Format;
use haibara::frame::{self, Confinement, Replies, Reply};
use haibara::sandbox;
use nix::poll::{PollFd, PollFlags, PollTimeout, poll};

use crate::system;

const PER_FILE: Duration = Duration::from_secs(10);
const PER_BATCH: Duration = Duration::from_secs(60);
const STRIKE_CPU: Duration = Duration::from_secs(5);
const USER_HZ: u64 = 100;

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
        .with_file_name("haibara-extract");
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
    let (mut file_cpu, mut timed_out) = (Duration::ZERO, false);
    let mut buffer = vec![0; 64 << 10];
    let finished = 'reading: loop {
        let deadline = file_deadline.min(begun + PER_BATCH);
        let left = deadline.saturating_duration_since(Instant::now());
        let timeout =
            PollTimeout::try_from(left.as_millis().min(60_000) as i32).unwrap_or(PollTimeout::ZERO);
        let mut fds = [PollFd::new(output.as_fd(), PollFlags::POLLIN)];
        match poll(&mut fds, timeout) {
            Ok(0) => {
                timed_out = true;
                break false;
            }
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
                    file_cpu = cpu_time(child.id());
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
    let busy = cpu_time(child.id()).saturating_sub(file_cpu) >= STRIKE_CPU;
    if !finished {
        let _ = child.kill();
    }
    let status = child.wait();
    let out_of_time =
        timed_out || status.is_ok_and(|status| status.signal() == Some(libc::SIGXCPU));
    if let Some(file) = current.filter(|_| !finished && (busy || !out_of_time)) {
        ran.outcomes[file] = Outcome::Failed;
    }
    ran
}

fn cpu_time(pid: u32) -> Duration {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    let ticks: u64 = stat.rsplit_once(')').map_or(0, |(_, fields)| {
        fields
            .split_whitespace()
            .skip(11)
            .take(2)
            .filter_map(|field| field.parse::<u64>().ok())
            .sum()
    });
    Duration::from_millis(ticks * 1000 / USER_HZ)
}
