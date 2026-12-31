use bk::gesture::{Attachable, DragGesture, TapGesture};
use bk::interaction::use_interaction;
use bk::modifiers::ViewModifiers;
use bk::style::continuous_corner;
use bk::symbol::Symbol;
use ctdesign::SWITCH;
use freya_core::prelude::*;

use super::{BADGE_LAYER, badge};
use crate::shared::look::colors::{GREEN, tint};

pub(crate) fn use_offer(
    card: Rect,
    radius: f32,
    name: String,
    is_taken: bool,
    drag: DragGesture,
    add: impl Fn() + Copy + 'static,
) -> Rect {
    let interaction = use_interaction();
    let mut hovered = use_state(|| false);
    let tap = TapGesture::new().on_ended(move |_| add());
    let card = interaction
        .attach(card, !is_taken)
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(name)
        .corner_radius(continuous_corner(radius))
        .interactive(!is_taken)
        .gesture(drag.exclusively(tap))
        .maybe(!is_taken, |card| {
            card.a11y_builder(|node| node.add_action(AccessibilityAction::Click))
                .on_accessibility_action(move |event: Event<AccessibilityActionEventData>| {
                    if event.action == AccessibilityAction::Click {
                        add();
                    }
                })
                .on_key_down(move |event: Event<KeyboardEventData>| {
                    if event.is_press_event() {
                        event.prevent_default();
                        add();
                    }
                })
        });
    let plus = (*hovered.read() && !is_taken).then(|| {
        badge(tint(GREEN), Symbol::Plus)
            .layer(BADGE_LAYER)
            .interactive(false)
    });
    rect()
        .on_pointer_over(move |_| hovered.set_if_modified(true))
        .on_pointer_out(move |_| hovered.set_if_modified(false))
        .maybe(is_taken, |offer| offer.opacity(SWITCH.disabled_opacity))
        .child(interaction.focus_ring(card, radius))
        .maybe_child(plus)
}
