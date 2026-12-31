use std::path::PathBuf;
use std::time::{Duration, Instant};

use bk::WindowGlass;
use bk::app::{Shortcut, use_animation_timeline};
use bk::password::PasswordField;
use bk::platform::{PanelBehavior, RunError, WindowResizability};
use bk::prelude::*;
use bk::style::text;
use bk::theme::color;
use bk::titlebar::use_window_drag;
use ctdesign::{
    DIALOG_ALERT_ICON_GAP, DIALOG_ALERT_LINE_HEIGHT, DIALOG_ALERT_PADDING, DIALOG_ALERT_WIDTH,
};
use design::{
    AUTH_LOCK_BADGE, AUTH_LOCK_BADGE_OVERHANG, AUTH_LOCK_CIRCLE, AUTH_LOCK_CIRCLE_FILL,
    AUTH_LOCK_GLYPH, AUTH_LOCK_INK, AUTH_PANEL_BUTTON_GAP, AUTH_PANEL_BUTTONS_TOP,
    AUTH_PANEL_FIELD_GAP, AUTH_PANEL_FIELDS_TOP, AUTH_PANEL_INSET, AUTH_PANEL_TEXT_GAP,
    AUTH_SHAKE_DISTANCE, AUTH_SHAKE_MS, AUTH_SHAKES,
};
use torin::prelude::{Gaps, Position};
use zeroize::Zeroizing;

use crate::localize::tr;

const FLOATING: PanelBehavior = PanelBehavior {
    hides_on_deactivate: false,
    floating: true,
    key_only_if_needed: false,
    utility_bar: false,
    toolbar: false,
};

pub struct Panel {
    pub badge: Option<PathBuf>,
    pub title: String,
    pub message: Option<String>,
    pub prompt: String,
    pub who: Element,
    pub field: State<PasswordField>,
    pub refused: Option<Instant>,
}

pub struct Frame {
    pub glyph: Symbol,
    pub badge: Option<PathBuf>,
    pub title: String,
    pub message: Option<String>,
    pub prompt: Option<String>,
    pub fields: Vec<Element>,
    pub refused: Option<Instant>,
    pub allow: Option<String>,
    pub return_allows: bool,
    pub refuse: &'static str,
}

pub fn run<E: IntoElement>(
    app_id: &'static str,
    title: String,
    content: impl Fn() -> E + 'static,
) -> Result<(), RunError> {
    std::thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        refuse();
    });
    open(app_id, title, content)
}

pub fn open<E: IntoElement>(
    app_id: &'static str,
    title: String,
    content: impl Fn() -> E + 'static,
) -> Result<(), RunError> {
    Application::new(app_id)
        .window(title, content)
        .options(|window| {
            window
                .window_style(WindowStyle::Plain)
                .window_resizability(WindowResizability::ContentSize)
                .panel(FLOATING)
        })
        .run()
}

fn refuse() {
    std::process::exit(1);
}

pub fn panel(
    parts: Panel,
    submit: impl Fn(Zeroizing<String>) + Clone + 'static,
) -> impl IntoElement {
    let mut field = parts.field;
    let secret = SecureField::new(field, tr!("auth-password"))
        .auto_focus(true)
        .width(Size::fill())
        .on_submit(submit.clone());
    frame(
        Frame {
            glyph: Symbol::LockFill,
            badge: parts.badge,
            title: parts.title,
            message: parts.message,
            prompt: Some(parts.prompt),
            fields: vec![parts.who, secret.into()],
            refused: parts.refused,
            allow: Some(tr!("agent-allow").to_owned()),
            return_allows: false,
            refuse: tr!("agent-dont-allow"),
        },
        move || {
            if let Some(password) = field.write().take() {
                submit(password);
            }
        },
    )
}

pub fn frame(parts: Frame, allow: impl FnMut() + 'static) -> impl IntoElement {
    let mut allow = allow;
    let elapsed = parts.refused.map(|at| at.elapsed());
    use_animation_timeline(
        elapsed.is_some_and(|elapsed| elapsed < Duration::from_millis(AUTH_SHAKE_MS)),
    );
    let badge = parts.badge.map(|icon| {
        rect()
            .position(
                Position::new_absolute()
                    .left(AUTH_LOCK_CIRCLE + AUTH_LOCK_BADGE_OVERHANG - AUTH_LOCK_BADGE)
                    .top(AUTH_LOCK_CIRCLE - AUTH_LOCK_BADGE),
            )
            .child(
                Image::contents_of_file(icon)
                    .app_icon()
                    .frame(AUTH_LOCK_BADGE, AUTH_LOCK_BADGE),
            )
    });
    let palette = Palette::current();
    let line = |content: String, font, ink| {
        let face = Font {
            line_height: DIALOG_ALERT_LINE_HEIGHT,
            ..font
        };
        text(content, face, ink).width(Size::fill()).max_lines(None)
    };
    let content = VStack::new()
        .spacing(0.0)
        .cross_align(Alignment::Start)
        .width(Size::px(DIALOG_ALERT_WIDTH))
        .padding(Gaps::new(
            DIALOG_ALERT_PADDING + AUTH_PANEL_INSET,
            DIALOG_ALERT_PADDING,
            DIALOG_ALERT_PADDING,
            DIALOG_ALERT_PADDING,
        ))
        .offset_x(elapsed.map_or(0.0, shake_offset))
        .on_mouse_down(use_window_drag(true))
        .on_global_key_down(|event: Event<KeyboardEventData>| {
            if event.key == Key::Named(NamedKey::Escape) {
                refuse();
            }
        })
        .child(
            rect()
                .width(Size::px(AUTH_LOCK_CIRCLE + AUTH_LOCK_BADGE_OVERHANG))
                .height(Size::px(AUTH_LOCK_CIRCLE))
                .margin(Gaps::new(0.0, 0.0, DIALOG_ALERT_ICON_GAP, AUTH_PANEL_INSET))
                .child(
                    rect()
                        .width(Size::px(AUTH_LOCK_CIRCLE))
                        .height(Size::px(AUTH_LOCK_CIRCLE))
                        .corner_radius(AUTH_LOCK_CIRCLE / 2.0)
                        .background(color(AUTH_LOCK_CIRCLE_FILL))
                        .center()
                        .child(
                            Image::system(parts.glyph)
                                .size(AUTH_LOCK_GLYPH)
                                .color(AUTH_LOCK_INK),
                        ),
                )
                .maybe_child(badge),
        )
        .child(
            VStack::new()
                .spacing(AUTH_PANEL_TEXT_GAP)
                .width(Size::fill())
                .padding(Gaps::new(0.0, AUTH_PANEL_INSET, 0.0, AUTH_PANEL_INSET))
                .child(line(parts.title, HEADLINE, palette.label))
                .maybe_child(
                    parts
                        .message
                        .map(|message| line(message, BODY, palette.label)),
                )
                .maybe_child(
                    parts
                        .prompt
                        .map(|prompt| line(prompt, BODY, palette.tertiary_label)),
                ),
        )
        .child(
            VStack::new()
                .spacing(AUTH_PANEL_FIELD_GAP)
                .width(Size::fill())
                .margin(Gaps::new(
                    AUTH_PANEL_FIELDS_TOP,
                    0.0,
                    AUTH_PANEL_BUTTONS_TOP,
                    0.0,
                ))
                .on_mouse_down(|event: Event<MouseEventData>| event.stop_propagation())
                .children(parts.fields),
        )
        .child(
            VStack::new()
                .spacing(AUTH_PANEL_BUTTON_GAP)
                .width(Size::fill())
                .on_mouse_down(|event: Event<MouseEventData>| event.stop_propagation())
                .maybe_child(parts.allow.map(|label| {
                    let button = Button::new(label)
                        .style(|button| button.bordered_prominent())
                        .size(ControlSize::Large)
                        .width(Size::fill())
                        .on_press(move |_| allow());
                    match parts.return_allows {
                        true => button.keyboard_shortcut(Shortcut::DEFAULT_ACTION),
                        false => button,
                    }
                }))
                .child(
                    Button::new(parts.refuse)
                        .size(ControlSize::Large)
                        .width(Size::fill())
                        .on_press(|_| refuse()),
                ),
        );
    WindowGlass::new(content)
}

pub fn shake_offset(elapsed: Duration) -> f32 {
    let fraction = elapsed.as_secs_f32() / Duration::from_millis(AUTH_SHAKE_MS).as_secs_f32();
    if fraction >= 1.0 {
        return 0.0;
    }
    let turns = fraction * AUTH_SHAKES as f32;
    AUTH_SHAKE_DISTANCE * (1.0 - fraction) * (turns * std::f32::consts::TAU).sin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shake_starts_and_ends_at_rest() {
        assert_eq!(shake_offset(Duration::ZERO), 0.0);
        assert_eq!(shake_offset(Duration::from_millis(AUTH_SHAKE_MS)), 0.0);
        assert!(
            shake_offset(Duration::from_millis(
                AUTH_SHAKE_MS / (4 * AUTH_SHAKES as u64)
            )) > 0.0
        );
    }
}
