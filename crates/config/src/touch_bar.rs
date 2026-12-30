use std::io;
use std::path::{Path, PathBuf};

const DRIVER: &str = "/sys/bus/hid/drivers/hid-appletb-kbd";
const MODES: [(&str, &str); 2] = [("expanded-control-strip", "2"), ("function-keys", "1")];
pub const TOUCH_BAR_SHOWS: &[&str] = &["automatic", MODES[0].0, MODES[1].0];

pub struct TouchBar {
    mode: PathBuf,
}

impl TouchBar {
    pub fn connected() -> Option<TouchBar> {
        TouchBar::bound_to(Path::new(DRIVER))
    }

    fn bound_to(driver: &Path) -> Option<TouchBar> {
        std::fs::read_dir(driver)
            .ok()?
            .flatten()
            .map(|device| device.path().join("mode"))
            .find(|mode| mode.is_file())
            .map(|mode| TouchBar { mode })
    }

    pub fn may_change(&self) -> bool {
        std::fs::OpenOptions::new()
            .write(true)
            .open(&self.mode)
            .is_ok()
    }

    pub fn shows(&self) -> Option<&'static str> {
        let mode = std::fs::read_to_string(&self.mode).ok()?;
        MODES
            .iter()
            .find(|(_, own)| *own == mode.trim())
            .map(|(shows, _)| *shows)
    }

    pub fn show(&self, wanted: &str) -> io::Result<()> {
        match MODES.iter().find(|(shows, _)| *shows == wanted) {
            Some((_, mode)) => std::fs::write(&self.mode, mode),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_touch_bar_takes_only_the_two_sets_of_keys_and_automatic_leaves_it_alone() {
        let driver = std::env::temp_dir().join(format!("touch-bar-{}", std::process::id()));
        let device = driver.join("0003:05AC:8302.0004");
        std::fs::create_dir_all(&device).unwrap();
        assert!(TouchBar::bound_to(&driver).is_none());
        let mode = || std::fs::read_to_string(device.join("mode")).unwrap();
        std::fs::write(device.join("mode"), "0\n").unwrap();
        let bar = TouchBar::bound_to(&driver).unwrap();
        for ignored in ["automatic", "app-controls", "3", "../mode"] {
            bar.show(ignored).unwrap();
            assert_eq!((mode().as_str(), bar.shows()), ("0\n", None));
        }
        for (shows, written) in [("function-keys", "1"), ("expanded-control-strip", "2")] {
            bar.show(shows).unwrap();
            assert_eq!((mode().as_str(), bar.shows()), (written, Some(shows)));
        }
        std::fs::remove_dir_all(driver).unwrap();
    }
}
