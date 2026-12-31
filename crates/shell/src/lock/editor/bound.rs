use bk::prelude::*;
use config::LockScreen;
use design::{
    LOCK_EDITOR_CARD_DARK, LOCK_EDITOR_CARD_LIGHT, LOCK_EDITOR_SEGMENT, LOCK_EDITOR_SEPARATOR,
};

use super::Desk;

use crate::shared::cards::accessory::faded;
use crate::shared::look::glass::use_mirror;
use crate::shared::look::veil::veil_of;

pub(super) fn use_bound<T: Clone + PartialEq + 'static>(
    desk: Desk,
    current: T,
    set: impl Fn(&mut LockScreen, T) + 'static,
) -> State<T> {
    let changed = move |wanted| desk.change(|draft| set(draft, wanted));
    use_mirror(current, Callback::new(changed))
}

pub(super) fn hundredths(value: f32) -> f32 {
    (value * 100.0).round() / 100.0
}

pub(super) fn use_choice<T: Copy + PartialEq + 'static>(
    desk: Desk,
    choices: &'static [T],
    current: T,
    set: impl Fn(&mut LockScreen, T) + 'static,
) -> State<usize> {
    let index = choices.iter().position(|choice| *choice == current);
    use_bound(desk, index.unwrap_or(choices.len()), move |draft, index| {
        if let Some(choice) = choices.get(index) {
            set(draft, *choice);
        }
    })
}

pub(super) fn glass_form() -> Form {
    Form::new().style(|style| FormStyle {
        padding: [0.0; 4],
        background: StateValue::new(ShapeStyle::Color(veil_of(
            LOCK_EDITOR_CARD_LIGHT,
            LOCK_EDITOR_CARD_DARK,
        ))),
        separator: ShapeStyle::Color(faded(Palette::current().label, LOCK_EDITOR_SEPARATOR)),
        ..style
    })
}

pub(super) fn segments(
    label: &'static str,
    chosen: State<usize>,
    names: &[&'static str],
) -> SegmentedControl {
    let ink = Palette::current().label;
    let clear = || StateValue::new(ShapeStyle::Color(Rgba::TRANSPARENT));
    let control = SegmentedControl::new(label, chosen).style(move |style| SegmentedControlStyle {
        background: clear(),
        divider: clear(),
        selected: StateValue::new(ShapeStyle::Color(faded(ink, LOCK_EDITOR_SEGMENT))),
        selected_label: style.label.clone(),
        ..style
    });
    names
        .iter()
        .fold(control, |control, name| control.segment(*name))
}

pub(super) fn popup(
    label: &'static str,
    chosen: State<usize>,
    names: &[&'static str],
) -> PopUpButton {
    let control = PopUpButton::new(label, chosen);
    names
        .iter()
        .fold(control, |control, name| control.item(*name))
}
