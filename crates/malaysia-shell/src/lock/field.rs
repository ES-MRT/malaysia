use bk::password::PasswordField;
use bk::prelude::*;
use malaysia_design::{
    LOCK_BUTTON, LOCK_BUTTON_INK, LOCK_BUTTON_STROKE, LOCK_DOT, LOCK_DOT_GAP, LOCK_FIELD_FONT,
    LOCK_FIELD_HEIGHT, LOCK_FIELD_PADDING, LOCK_FIELD_VEIL, LOCK_FIELD_WIDTH, LOCK_PLACEHOLDER_INK,
};
use torin::prelude::{Content, Direction, Gaps};
use zeroize::Zeroizing;

use super::{INK, Shapes};
use crate::localize::tr;

const FIELD: &str = "field";
const VISIBLE_DOTS: usize = ((LOCK_FIELD_WIDTH - LOCK_FIELD_PADDING - LOCK_FIELD_HEIGHT)
    / (LOCK_DOT + LOCK_DOT_GAP)) as usize;

#[derive(PartialEq)]
pub(super) struct Field {
    pub(super) field: State<PasswordField>,
    pub(super) on_submit: Callback<Zeroizing<String>, ()>,
}

impl Component for Field {
    fn render(&self) -> impl IntoElement {
        let shapes = use_consume::<Shapes>();
        let mut field = self.field;
        let typed = field.read().masked().chars().count();
        let (on_key, on_press) = (self.on_submit.clone(), self.on_submit.clone());
        let inset = (LOCK_FIELD_HEIGHT - LOCK_BUTTON) / 2.0;
        let shown: Element = match typed {
            0 => text(tr!("lock-password"), LOCK_FIELD_FONT, LOCK_PLACEHOLDER_INK).into(),
            _ => rect()
                .direction(Direction::Horizontal)
                .spacing(LOCK_DOT_GAP)
                .children((0..typed.min(VISIBLE_DOTS)).map(|_| {
                    rect()
                        .width(Size::px(LOCK_DOT))
                        .height(Size::px(LOCK_DOT))
                        .corner_radius(LOCK_DOT / 2.0)
                        .background(color(INK))
                        .into_element()
                }))
                .into(),
        };
        rect()
            .a11y_role(AccessibilityRole::PasswordInput)
            .a11y_alt(tr!("lock-password"))
            .width(Size::px(LOCK_FIELD_WIDTH))
            .height(Size::px(LOCK_FIELD_HEIGHT))
            .padding(Gaps::new(0.0, inset, 0.0, LOCK_FIELD_PADDING))
            .corner_radius(LOCK_FIELD_HEIGHT / 2.0)
            .background(color(LOCK_FIELD_VEIL))
            .overflow(Overflow::Clip)
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .on_sized(shapes.measure(FIELD, LOCK_FIELD_HEIGHT / 2.0))
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if let Some(secret) = field.write().handle_key(&event.key, event.modifiers) {
                    on_key.call(secret);
                }
            })
            .child(rect().width(Size::flex(1.0)).child(shown))
            .maybe_child((typed > 0).then(|| {
                rect()
                    .a11y_role(AccessibilityRole::Button)
                    .a11y_alt(tr!("lock-submit"))
                    .width(Size::px(LOCK_BUTTON))
                    .height(Size::px(LOCK_BUTTON))
                    .corner_radius(LOCK_BUTTON / 2.0)
                    .border(
                        Border::new()
                            .width(LOCK_BUTTON_STROKE)
                            .alignment(BorderAlignment::Inner)
                            .fill(color(LOCK_BUTTON_INK)),
                    )
                    .center()
                    .on_press(move |_| {
                        if let Some(secret) = field.write().take() {
                            on_press.call(secret);
                        }
                    })
                    .child(
                        Image::system(Symbol::ArrowRight)
                            .size(LOCK_BUTTON / 2.0)
                            .color(LOCK_BUTTON_INK),
                    )
            }))
    }
}
