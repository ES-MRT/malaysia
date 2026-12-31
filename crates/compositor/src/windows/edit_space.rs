use std::time::Duration;

use smithay::backend::input::InputTime;
use smithay::reexports::wayland_server::backend::ObjectId;
use smithay::utils::SERIAL_COUNTER;

use crate::spring::Spring;
use crate::state::State;

const OMEGA: f64 = ctdesign::FULLSCREEN_BAR.omega as f64;
const DAMPING: f64 = ctdesign::FULLSCREEN_BAR.damping as f64;
const STRIDE: f64 = 255.0;

#[derive(Default)]
pub struct EditSpace {
    editor: Option<ObjectId>,
    pub keeps_desktop: bool,
    pub hidden: Spring,
}

impl EditSpace {
    pub fn editing(&self) -> bool {
        self.editor.is_some()
    }

    pub fn windows_shown(&self) -> f32 {
        (1.0 - self.hidden.value.clamp(0.0, 1.0)) as f32
    }

    pub fn desktop_shown(&self) -> f32 {
        match self.keeps_desktop {
            true => 1.0,
            false => self.windows_shown(),
        }
    }
}

impl State {
    pub fn editing(&self) -> bool {
        self.edit_space.editing() || self.edits_lock()
    }

    pub fn start_editing(&mut self, editor: ObjectId, keeps_desktop: bool) {
        let was_editing = self.edit_space.editing();
        self.edit_space.keeps_desktop = keeps_desktop;
        self.edit_space.editor = Some(editor);
        if was_editing {
            self.needs_redraw = true;
        } else {
            self.show_edit_space(true);
        }
    }

    pub fn stop_editing(&mut self, editor: &ObjectId) {
        if self.edit_space.editor.as_ref() == Some(editor) {
            self.edit_space.editor = None;
            self.show_edit_space(false);
        }
    }

    fn show_edit_space(&mut self, editing: bool) {
        let now = self.start_time.elapsed();
        let before = f64::from(u8::from(!editing));
        self.edit_space.hidden.retarget(OMEGA, DAMPING, before, now);
        let time = InputTime::now();
        self.end_swipe(true, time);
        let serial = SERIAL_COUNTER.next_serial();
        if editing {
            if self.expansion.open {
                self.close_expansion(None, time);
            }
            self.dismiss_popups();
            self.clear_focus(serial);
        } else {
            self.focus_top_window(serial);
        }
        let pointer = self.seat.get_pointer().unwrap();
        self.move_pointer(pointer.current_location(), time);
        self.needs_redraw = true;
    }

    pub fn advance_edit_space(&mut self, now: Duration) {
        let target = f64::from(u8::from(self.edit_space.editing()));
        self.needs_redraw |= self
            .edit_space
            .hidden
            .advance(OMEGA, DAMPING, target, now, STRIDE)
            == Some(true);
    }
}
