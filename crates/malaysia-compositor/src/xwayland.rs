use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, Write};
use std::ops::Range;
use std::os::fd::AsRawFd;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const DISPLAYS: Range<u32> = 0..33;
const STEADY: Duration = Duration::from_secs(5);

pub struct Xwayland {
    lock: PathBuf,
    socket: PathBuf,
}

impl Drop for Xwayland {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket);
        let _ = fs::remove_file(&self.lock);
    }
}

pub fn start(wayland_display: &OsStr) -> Option<Xwayland> {
    start_satellite(wayland_display.to_owned())
        .inspect_err(|error| tracing::warn!(%error, "X11 apps are unavailable"))
        .ok()
}

fn start_satellite(wayland_display: OsString) -> io::Result<Xwayland> {
    for number in DISPLAYS {
        let Some(lock) = claim(number)? else {
            continue;
        };
        let socket = PathBuf::from(format!("/tmp/.X11-unix/X{number}"));
        let hidden_name = SocketAddr::from_abstract_name(socket.as_os_str().as_encoded_bytes())?;
        let Ok(hidden) = UnixListener::bind_addr(&hidden_name) else {
            let _ = fs::remove_file(&lock);
            continue;
        };
        let _ = fs::remove_file(&socket);
        let xwayland = Xwayland { lock, socket };
        let listeners = [UnixListener::bind(&xwayland.socket)?, hidden];
        let x11_display = format!(":{number}");
        let mut child = spawn(&x11_display, &wayland_display, &listeners)?;
        tracing::info!(display = %x11_display, "X11 display ready");
        std::thread::spawn(move || {
            loop {
                let started = Instant::now();
                let status = child.wait();
                if started.elapsed() < STEADY {
                    tracing::error!(
                        ?status,
                        "xwayland-satellite keeps ending; X11 apps are unavailable"
                    );
                    return;
                }
                tracing::warn!(?status, "xwayland-satellite ended; starting it again");
                child = match spawn(&x11_display, &wayland_display, &listeners) {
                    Ok(child) => child,
                    Err(error) => {
                        return tracing::error!(%error, "xwayland-satellite did not start again");
                    }
                };
            }
        });
        return Ok(xwayland);
    }
    Err(io::Error::other("no free X11 display"))
}

fn claim(number: u32) -> io::Result<Option<PathBuf>> {
    let lock = PathBuf::from(format!("/tmp/.X{number}-lock"));
    if is_stale(&lock) {
        let _ = fs::remove_file(&lock);
    }
    match File::create_new(&lock) {
        Ok(mut file) => {
            writeln!(file, "{:>10}", std::process::id())?;
            Ok(Some(lock))
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(None),
        Err(error) => Err(error),
    }
}

fn is_stale(lock: &Path) -> bool {
    fs::read_to_string(lock)
        .ok()
        .and_then(|pid| pid.trim().parse::<u32>().ok())
        .is_some_and(|pid| !Path::new(&format!("/proc/{pid}")).exists())
}

fn spawn(
    display: &str,
    wayland_display: &OsStr,
    listeners: &[UnixListener; 2],
) -> io::Result<Child> {
    let fds = listeners.each_ref().map(AsRawFd::as_raw_fd);
    let mut command = Command::new("xwayland-satellite");
    command
        .arg(display)
        .env("WAYLAND_DISPLAY", wayland_display)
        .env_remove("DISPLAY");
    for fd in fds {
        command.arg("-listenfd").arg(fd.to_string());
    }
    unsafe {
        command.pre_exec(move || {
            for fd in fds {
                if libc::fcntl(fd, libc::F_SETFD, 0) == -1 {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    command.spawn()
}
