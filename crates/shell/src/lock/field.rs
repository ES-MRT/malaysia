use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use bk::app::use_animation_timeline;
use bk::password::{PasswordField, PasswordState};
use bk::prelude::*;
use bk::theme::resolved;
use ctdesign::TEXT_FIELD;
use design::{
    AUTH_SHAKE_MS, LOCK_BUTTON, LOCK_BUTTON_INK, LOCK_BUTTON_STROKE, LOCK_CARET_REST_MS, LOCK_DOT,
    LOCK_DOT_GAP, LOCK_FIELD_CHECKING_OPACITY, LOCK_FIELD_FONT, LOCK_FIELD_HEIGHT,
    LOCK_FIELD_PADDING, LOCK_FIELD_VEIL, LOCK_FIELD_WIDTH, LOCK_PLACEHOLDER_INK,
};
use freya_components::cursor_blink::use_cursor_blink;
use torin::prelude::{Content, Direction, Gaps, Position};
use zeroize::Zeroizing;

use super::{INK, Piece, use_shape};
use crate::auth::shake_offset;
use crate::localize::tr;

const VISIBLE_DOTS: usize = ((LOCK_FIELD_WIDTH - LOCK_FIELD_PADDING - LOCK_FIELD_HEIGHT)
    / (LOCK_DOT + LOCK_DOT_GAP)) as usize;
const CARET_REST: Duration = Duration::from_millis(LOCK_CARET_REST_MS);

#[derive(Clone)]
pub(crate) struct SignIn {
    pub(super) field: State<PasswordField>,
    pub(super) shaken: State<Option<Instant>>,
    pub(super) song_open: State<bool>,
    pub(super) lit: State<BTreeSet<String>>,
    pub(super) on_submit: Callback<Zeroizing<String>, ()>,
    pub(super) takes_keys: bool,
}

impl PartialEq for SignIn {
    fn eq(&self, other: &Self) -> bool {
        self.field == other.field
    }
}

impl SignIn {
    pub(super) fn drawn_only() -> SignIn {
        SignIn {
            field: State::create(PasswordField::default()),
            shaken: State::create(None),
            song_open: State::create(false),
            lit: State::create(BTreeSet::new()),
            on_submit: Callback::new(|_| ()),
            takes_keys: false,
        }
    }

    pub(super) fn type_key(&self, event: &KeyboardEventData) {
        let (mut field, mut song_open) = (self.field, self.song_open);
        if event.key == Key::Named(NamedKey::Escape) {
            song_open.set_if_modified(false);
        }
        let secret = field.write().handle_key(&event.key, event.modifiers);
        if let Some(secret) = secret {
            self.on_submit.call(secret);
        }
    }
}

#[derive(PartialEq)]
pub(super) struct Field {
    pub(super) sign_in: SignIn,
    pub(super) scale: f32,
}

impl Component for Field {
    fn render(&self) -> impl IntoElement {
        let SignIn {
            mut field,
            shaken,
            on_submit,
            takes_keys,
            ..
        } = self.sign_in.clone();
        let scale = self.scale;
        let [width, height, padding, dot, button] = [
            LOCK_FIELD_WIDTH,
            LOCK_FIELD_HEIGHT,
            LOCK_FIELD_PADDING,
            LOCK_DOT,
            LOCK_BUTTON,
        ]
        .map(|length| length * scale);
        let measure = use_shape(Piece::Field, height / 2.0);
        let typed = field.read().masked().chars().count();
        let blinks = takes_keys && !resolved().prefer_non_blinking_cursor;
        let mut caret_rests = use_state(|| false);
        let mut last_key = use_state(Instant::now);
        let (mut typing, caret_ink) = use_cursor_blink(blinks && !*caret_rests.read(), color(INK));
        use_side_effect_with_deps(&(typed, *shaken.read()), move |_| {
            typing.reset();
            caret_rests.set_if_modified(false);
            last_key.set(Instant::now());
            spawn(async move {
                async_io::Timer::after(CARET_REST).await;
                if last_key.peek().elapsed() >= CARET_REST {
                    caret_rests.set(true);
                }
            });
        });
        let line = LOCK_FIELD_FONT.line_height as f32 * scale;
        let caret = takes_keys.then(|| {
            let width = TEXT_FIELD.caret * scale;
            let dots = typed.min(VISIBLE_DOTS) as f32 * (LOCK_DOT + LOCK_DOT_GAP) * scale;
            rect()
                .position(Position::new_absolute().left(dots - width / 2.0))
                .width(Size::px(width))
                .height(Size::px(line))
                .background(caret_ink)
        });
        let opacity = match field.read().state() {
            PasswordState::Verifying => LOCK_FIELD_CHECKING_OPACITY,
            _ => 1.0,
        };
        let elapsed = (*shaken.read()).map(|at| at.elapsed());
        let shaking = elapsed.is_some_and(|elapsed| elapsed < Duration::from_millis(AUTH_SHAKE_MS));
        use_animation_timeline(shaking);
        let inset = (height - button) / 2.0;
        let shown: Element = match typed {
            0 => text(
                tr!("lock-password"),
                LOCK_FIELD_FONT.scaled(scale),
                LOCK_PLACEHOLDER_INK,
            )
            .into(),
            _ => rect()
                .direction(Direction::Horizontal)
                .spacing(LOCK_DOT_GAP * scale)
                .children((0..typed.min(VISIBLE_DOTS)).map(|_| {
                    rect()
                        .width(Size::px(dot))
                        .height(Size::px(dot))
                        .corner_radius(dot / 2.0)
                        .background(color(INK))
                        .into_element()
                }))
                .into(),
        };
        rect()
            .a11y_role(AccessibilityRole::PasswordInput)
            .a11y_alt(tr!("lock-password"))
            .width(Size::px(width))
            .height(Size::px(height))
            .padding(Gaps::new(0.0, inset, 0.0, padding))
            .corner_radius(height / 2.0)
            .background(color(LOCK_FIELD_VEIL))
            .opacity(opacity)
            .offset_x(elapsed.map_or(0.0, shake_offset))
            .overflow(Overflow::Clip)
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .on_sized(measure)
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .height(Size::px(line))
                    .main_align(Alignment::Center)
                    .child(shown)
                    .maybe_child(caret),
            )
            .maybe_child((typed > 0).then(|| {
                rect()
                    .a11y_role(AccessibilityRole::Button)
                    .a11y_alt(tr!("lock-submit"))
                    .width(Size::px(button))
                    .height(Size::px(button))
                    .corner_radius(button / 2.0)
                    .border(
                        Border::new()
                            .width(LOCK_BUTTON_STROKE * scale)
                            .alignment(BorderAlignment::Inner)
                            .fill(color(LOCK_BUTTON_INK)),
                    )
                    .center()
                    .on_press(move |_| {
                        if let Some(secret) = field.write().take() {
                            on_submit.call(secret);
                        }
                    })
                    .child(
                        Image::system(Symbol::ArrowRight)
                            .size(button / 2.0)
                            .color(LOCK_BUTTON_INK),
                    )
            }))
    }
}
