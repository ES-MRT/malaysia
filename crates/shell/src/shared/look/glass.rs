use std::cell::RefCell;
use std::rc::Rc;

use bk::platform::{GlassShape, PopupHandle};
use bk::theme::resolved;
use freya_core::prelude::*;

pub(crate) fn use_mirror<T: Clone + PartialEq + 'static>(
    value: T,
    changed: Callback<T, ()>,
) -> State<T> {
    let mut last = use_state(|| value.clone());
    let mut shown = use_state(|| value.clone());
    if *last.peek() != value {
        last.set(value.clone());
        shown.set(value);
    }
    use_side_effect(move || {
        let wanted = shown.read().clone();
        if wanted != *last.peek() {
            changed.call(wanted);
        }
    });
    shown
}

pub(crate) fn glass_shown() -> bool {
    !resolved().reduce_transparency
}

pub(crate) fn use_glass_effect(shapes: Vec<GlassShape>) {
    let sent = use_hook(|| Rc::new(RefCell::new(Vec::new())));
    if *sent.borrow() != shapes {
        PopupHandle::get().glass_effect(shapes.clone());
        *sent.borrow_mut() = shapes;
    }
}
