use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_channel::oneshot;
use smithay::input::Seat;
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::utils::{Buffer, Size};
use smithay::wayland::selection::data_device::set_data_device_selection;

use crate::localize::tr;
use crate::state::State;

pub const PNG: &str = "image/png";

pub struct Picture {
    size: Size<i32, Buffer>,
    rgba: Vec<u8>,
}

pub enum Destination {
    Desktop,
    Clipboard,
    Portal(oneshot::Sender<Option<PathBuf>>),
}

impl Picture {
    pub fn new(size: Size<i32, Buffer>, rgba: Vec<u8>) -> Picture {
        Picture { size, rgba }
    }

    pub fn write_png(&self, writer: impl Write) -> Result<(), png::EncodingError> {
        let mut encoder = png::Encoder::new(writer, self.size.w as u32, self.size.h as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&self.rgba)
    }

    fn save(&self, folder: &Path, name: &str) -> io::Result<PathBuf> {
        let mut copy = 1;
        loop {
            let path = match copy {
                1 => folder.join(format!("{name}.png")),
                _ => folder.join(format!("{name} ({copy}).png")),
            };
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => {
                    self.write_png(BufWriter::new(file))
                        .map_err(io::Error::other)?;
                    return Ok(path);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => copy += 1,
                Err(error) => return Err(error),
            }
        }
    }
}

fn desktop_in(user_dirs: &str, home: &str) -> Option<PathBuf> {
    user_dirs
        .lines()
        .find_map(|line| line.strip_prefix("XDG_DESKTOP_DIR="))
        .map(|value| PathBuf::from(value.trim_matches('"').replacen("$HOME", home, 1)))
}

fn desktop_folder() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let config = std::env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| format!("{home}/.config"));
    let user_dirs = std::fs::read_to_string(Path::new(&config).join("user-dirs.dirs"));
    Some(
        user_dirs
            .ok()
            .and_then(|user_dirs| desktop_in(&user_dirs, &home))
            .unwrap_or_else(|| Path::new(&home).join("Desktop")),
    )
}

fn local_now() -> libc::tm {
    let mut now = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&libc::time(std::ptr::null_mut()), &mut now) };
    now
}

fn picture_name(now: &libc::tm, full_day: bool) -> String {
    let date = format!(
        "{}-{:02}-{:02}",
        now.tm_year + 1900,
        now.tm_mon + 1,
        now.tm_mday
    );
    let hour = match full_day {
        true => now.tm_hour,
        false => (now.tm_hour + 11) % 12 + 1,
    };
    let time = format!("{hour}.{:02}.{:02}", now.tm_min, now.tm_sec);
    let evening = match (full_day, now.tm_hour >= 12) {
        (true, _) => "none",
        (false, true) => "yes",
        (false, false) => "no",
    };
    tr!("screenshot", date = date, time = time, evening = evening)
}

fn save_named(picture: &Picture, folder: Option<PathBuf>) -> io::Result<PathBuf> {
    let folder = folder.ok_or_else(|| io::Error::other("no folder to save the screenshot in"))?;
    std::fs::create_dir_all(&folder)?;
    let full_day = malaysia_config::MenuBar::load().clock_24_hour;
    picture.save(&folder, &picture_name(&local_now(), full_day))
}

pub fn deliver(
    destination: Destination,
    picture: Picture,
    display: &DisplayHandle,
    seat: &Seat<State>,
) {
    match destination {
        Destination::Clipboard => {
            set_data_device_selection(display, seat, vec![PNG.to_owned()], Arc::new(picture))
        }
        Destination::Desktop => {
            std::thread::spawn(move || match save_named(&picture, desktop_folder()) {
                Ok(path) => tracing::info!(path = %path.display(), "screenshot saved"),
                Err(error) => tracing::warn!(%error, "the screenshot could not be saved"),
            });
        }
        Destination::Portal(reply) => {
            let folder = std::env::var_os("XDG_RUNTIME_DIR")
                .map(|runtime| PathBuf::from(runtime).join("malaysia"));
            std::thread::spawn(move || {
                let saved = save_named(&picture, folder).inspect_err(
                    |error| tracing::warn!(%error, "the screenshot could not be saved"),
                );
                let _ = reply.send(saved.ok());
            });
        }
    }
}

impl State {
    pub fn take_screenshot(&mut self, destination: Destination) {
        self.shots.push(destination);
        self.needs_redraw = true;
    }
}

pub fn send_png(picture: Arc<Picture>, file: File) {
    std::thread::spawn(move || {
        if let Err(error) = picture.write_png(BufWriter::new(file)) {
            tracing::warn!(%error, "the screenshot could not be pasted");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_folder_comes_from_user_dirs_with_home_expanded_and_falls_back_to_nothing() {
        let user_dirs = "# comment\nXDG_DOWNLOAD_DIR=\"$HOME/Descargas\"\nXDG_DESKTOP_DIR=\"$HOME/Escritorio\"\n";
        assert_eq!(
            desktop_in(user_dirs, "/home/ana"),
            Some(PathBuf::from("/home/ana/Escritorio"))
        );
        assert_eq!(
            desktop_in("XDG_MUSIC_DIR=\"$HOME/Music\"", "/home/ana"),
            None
        );
    }
}
