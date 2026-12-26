use std::sync::mpsc::{Sender, channel};

use ctappearance::preferences::{BUS_NAME, OBJECT_PATH};

pub struct WindowButtons {
    changes: Sender<bool>,
    sent: Option<bool>,
}

impl WindowButtons {
    pub fn show(&mut self, shown: bool) {
        if self.sent.replace(shown) != Some(shown) {
            let _ = self.changes.send(shown);
        }
    }
}

pub fn spawn() -> WindowButtons {
    let (changes, wanted) = channel();
    std::thread::spawn(move || {
        for shown in wanted {
            if let Err(error) = send(shown) {
                tracing::warn!(%error, shown, "apps keep their own window buttons as they are");
            }
        }
    });
    WindowButtons {
        changes,
        sent: None,
    }
}

fn send(shown: bool) -> zbus::Result<()> {
    zbus::blocking::Connection::session()?
        .call_method(
            Some(BUS_NAME),
            OBJECT_PATH,
            Some("org.malaysia.Preferences1"),
            "ShowWindowButtons",
            &shown,
        )
        .map(drop)
}
