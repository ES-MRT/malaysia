use std::sync::mpsc::{Sender, channel};

use crate::state::State;

pub struct MouseHardware(Sender<bool>);

impl MouseHardware {
    pub fn start() -> MouseHardware {
        let (sender, asked) = channel();
        std::thread::spawn(move || {
            while let Ok(mut display_lit) = asked.recv() {
                while let Ok(newer) = asked.try_recv() {
                    display_lit = newer;
                }
                config::apply_to_mice(display_lit);
            }
        });
        let _ = sender.send(true);
        MouseHardware(sender)
    }
}

impl State {
    pub fn refresh_mouse_hardware(&self) {
        let _ = self.mouse_hardware.0.send(!self.display_asleep());
    }
}
