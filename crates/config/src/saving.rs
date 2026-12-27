use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use ctappearance::xdg::{home, user_dirs};

pub fn user_folder(name: &str, usual: &str) -> Option<PathBuf> {
    let named = user_dirs().into_iter().find(|(key, _)| key == name);
    named
        .map(|(_, folder)| folder)
        .or_else(|| Some(home()?.join(usual)))
}

pub struct Moment {
    pub date: String,
    pub time: String,
    pub evening: &'static str,
}

impl Moment {
    pub fn now() -> Moment {
        let now = crate::local_time(unsafe { libc::time(std::ptr::null_mut()) });
        let full_day = crate::MenuBar::load().clock_24_hour;
        let hour = match full_day {
            true => now.tm_hour,
            false => (now.tm_hour + 11) % 12 + 1,
        };
        Moment {
            date: format!(
                "{}-{:02}-{:02}",
                now.tm_year + 1900,
                now.tm_mon + 1,
                now.tm_mday
            ),
            time: format!("{hour}.{:02}.{:02}", now.tm_min, now.tm_sec),
            evening: match (full_day, now.tm_hour >= 12) {
                (true, _) => "none",
                (false, true) => "yes",
                (false, false) => "no",
            },
        }
    }
}

pub fn create_named(folder: &Path, name: &str, extension: &str) -> io::Result<(File, PathBuf)> {
    std::fs::create_dir_all(folder)?;
    let mut copy = 1;
    loop {
        let path = match copy {
            1 => folder.join(format!("{name}.{extension}")),
            _ => folder.join(format!("{name} ({copy}).{extension}")),
        };
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((file, path)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => copy += 1,
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_is_taken_gets_a_number_and_the_first_file_stays() {
        let folder = std::env::temp_dir().join(format!("malaysia-saving-{}", std::process::id()));
        let [first, second] =
            [(); 2].map(|()| create_named(&folder, "Wallpaper", "png").unwrap().1);
        assert_eq!(first, folder.join("Wallpaper.png"));
        assert_eq!(second, folder.join("Wallpaper (2).png"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
