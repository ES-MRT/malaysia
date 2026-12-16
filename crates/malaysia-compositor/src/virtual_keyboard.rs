use std::any::TypeId;

use smithay::backend::input::{InputBackend, InputEvent};
use smithay::input::keyboard::XkbConfig;
use smithay::wayland::virtual_keyboard::{
    VirtualKeyboardBackend, VirtualKeyboardHandler, VirtualKeyboardSpecialEvent,
};

use crate::state::State;

impl State {
    pub fn restore_keymap<I: InputBackend + 'static>(&mut self) {
        if !self.virtual_keymap || TypeId::of::<I>() == TypeId::of::<VirtualKeyboardBackend>() {
            return;
        }
        self.virtual_keymap = false;
        let keyboard = self.seat.get_keyboard().unwrap();
        if let Err(error) = keyboard.set_xkb_config(self, XkbConfig::default()) {
            tracing::warn!(
                ?error,
                "the keymap was not restored after a virtual keyboard"
            );
        }
    }
}

impl VirtualKeyboardHandler for State {
    fn process_virtual_keyboard_event(&mut self, event: InputEvent<VirtualKeyboardBackend>) {
        let keyboard = self.seat.get_keyboard().unwrap();
        match event {
            InputEvent::DeviceAdded { device }
            | InputEvent::Special(VirtualKeyboardSpecialEvent::KeymapChanged { device }) => {
                let Some(keymap) = device.keymap() else {
                    return;
                };
                match keyboard.set_keymap_from_keymap_file(self, keymap) {
                    Ok(()) => self.virtual_keymap = true,
                    Err(error) => tracing::warn!(?error, "a virtual keyboard's keymap was refused"),
                }
            }
            InputEvent::Special(VirtualKeyboardSpecialEvent::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            }) => keyboard.with_xkb_state(self, |mut context| {
                context.set_modifier_mask(mods_depressed, mods_latched, mods_locked, group)
            }),
            event => self.process_input_event(event),
        }
    }
}
