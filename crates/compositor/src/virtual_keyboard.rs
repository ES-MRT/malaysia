use std::any::Any;

use smithay::backend::input::{Event, InputEvent, KeyState, KeyboardKeyEvent};
use smithay::input::keyboard::KeyboardSource;
use smithay::reexports::reis::request::Device as AgentDevice;
use smithay::utils::SERIAL_COUNTER;
use smithay::wayland::input_method::{InputMethodKeyboardGrab, InputMethodSeat};
use smithay::wayland::virtual_keyboard::{
    VirtualKeyboardBackend, VirtualKeyboardDevice, VirtualKeyboardHandler, VirtualKeyboardKeyEvent,
    VirtualKeyboardSpecialEvent,
};

use crate::agent::AGENT_KEYS;
use crate::state::State;
use crate::windows::sheet::asks_the_person;

impl State {
    pub fn follow_keyboard(&mut self, device: &dyn Any) -> KeyboardSource {
        if let Some(device) = device.downcast_ref::<VirtualKeyboardDevice>() {
            self.use_keymap_of(device);
            return device.source();
        }
        self.restore_keymap();
        match device.is::<AgentDevice>() {
            true => AGENT_KEYS,
            false => KeyboardSource::MAIN,
        }
    }

    fn restore_keymap(&mut self) {
        if self.virtual_keymap.is_some() {
            self.apply_input_sources();
        }
    }

    fn use_keymap_of(&mut self, device: &VirtualKeyboardDevice) {
        let Some(keymap) = device.keymap() else {
            return self.restore_keymap();
        };
        let keyboard = self.seat.get_keyboard().unwrap();
        if keyboard.keymap_file().id() == keymap.id() {
            return;
        }
        let locked = keyboard.modifier_state().serialized.locked;
        match keyboard.set_keymap_from_keymap_file(self, keymap) {
            Ok(()) => {
                self.virtual_keymap.get_or_insert(locked);
            }
            Err(error) => tracing::warn!(?error, "a virtual keyboard's keymap was refused"),
        }
    }

    pub fn keep_answer_from_input_method(&mut self) {
        let keyboard = self.seat.get_keyboard().unwrap();
        if keyboard.with_grab(|_, grab| grab.is::<InputMethodKeyboardGrab>()) == Some(true)
            && self.person_answers()
        {
            keyboard.unset_grab(self);
        }
    }

    fn person_answers(&self) -> bool {
        self.lock.locked()
            || self
                .seat
                .get_keyboard()
                .and_then(|keyboard| keyboard.current_focus())
                .and_then(|surface| self.window_for_surface(&surface))
                .is_some_and(asks_the_person)
    }

    fn given_back(&self, device: &VirtualKeyboardDevice) -> bool {
        let grabbing = self.seat.input_method().keyboard_grab_client();
        grabbing.is_some() && grabbing == device.client()
    }

    fn pass_on(&mut self, event: &VirtualKeyboardKeyEvent) {
        self.use_keymap_of(&event.device());
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.input_forward_bypassing_grab(
            self,
            event.key_code(),
            event.state(),
            SERIAL_COUNTER.next_serial(),
            event.time(),
            true,
        );
    }
}

impl VirtualKeyboardHandler for State {
    fn process_virtual_keyboard_event(&mut self, event: InputEvent<VirtualKeyboardBackend>) {
        match event {
            InputEvent::Special(VirtualKeyboardSpecialEvent::Modifiers {
                device,
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
            }) => {
                let clears = mods_depressed | mods_latched | mods_locked == 0;
                if clears || !self.person_must_answer() {
                    self.use_keymap_of(&device);
                    let keyboard = self.seat.get_keyboard().unwrap();
                    keyboard.with_xkb_state(self, |mut context| {
                        context.set_modifier_mask(mods_depressed, mods_latched, mods_locked, group)
                    });
                }
            }
            InputEvent::Keyboard { event } if self.given_back(&event.device()) => {
                if event.state() == KeyState::Released || !self.person_answers() {
                    self.pass_on(&event);
                }
            }
            InputEvent::Keyboard { event }
                if event.state() == KeyState::Released || !self.person_must_answer() =>
            {
                self.process_input_event(InputEvent::<VirtualKeyboardBackend>::Keyboard { event });
            }
            _ => {}
        }
    }
}
