use smithay::backend::input::{ButtonState, InputEvent, PointerButtonEvent};
use smithay::wayland::virtual_pointer::{VirtualPointerBackend, VirtualPointerHandler};

use crate::state::State;

impl VirtualPointerHandler for State {
    fn process_virtual_pointer_event(&mut self, event: InputEvent<VirtualPointerBackend>) {
        let lets_go = matches!(
            &event,
            InputEvent::PointerButton { event } if event.state() == ButtonState::Released
        );
        if lets_go || !self.person_must_answer() {
            self.process_input_event(event);
        }
    }
}
