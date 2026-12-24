use std::any::TypeId;

use smithay::backend::input::{InputBackend, InputEvent};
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
        self.apply_input_sources();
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
            event if !self.person_must_answer() => self.process_input_event(event),
            _ => {}
        }
    }
}
