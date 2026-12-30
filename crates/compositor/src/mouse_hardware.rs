use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use crate::state::State;

const SETTLED: Duration = Duration::from_secs(1);

pub struct MouseHardware(Sender<Option<bool>>);

impl MouseHardware {
    pub fn start() -> MouseHardware {
        let (sender, asked) = channel();
        std::thread::spawn(move || {
            let mut display_lit = true;
            while let Ok(first) = asked.recv() {
                let mut newer = Some(first);
                while let Some(lit) = newer {
                    display_lit = asked
                        .try_iter()
                        .fold(lit, |lit: Option<bool>, next| next.or(lit))
                        .unwrap_or(display_lit);
                    config::apply_to_mice(display_lit);
                    newer = asked.recv_timeout(SETTLED).ok();
                }
                config::save_on_mice(display_lit);
            }
        });
        let probed = sender.clone();
        std::thread::spawn(move || {
            let told = config::watch_ratbag(|| {
                let _ = probed.send(None);
            });
            if let Err(error) = told {
                tracing::debug!(%error, "mice that ratbagd touches are not set again");
            }
        });
        let _ = sender.send(Some(true));
        MouseHardware(sender)
    }
}

impl State {
    pub fn refresh_mouse_hardware(&self) {
        let _ = self.mouse_hardware.0.send(Some(!self.display_asleep()));
    }
}
