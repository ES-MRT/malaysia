use std::time::Duration;

use bk::WindowGlass;
use bk::platform::{RunError, Timers};
use bk::prelude::*;
use bk::style::text;
use bk::theme::color;
use bk::titlebar::use_window_drag;
use ctdesign::{
    DIALOG_ALERT_ICON, DIALOG_ALERT_ICON_GAP, DIALOG_ALERT_LINE_HEIGHT, DIALOG_ALERT_PADDING,
    DIALOG_ALERT_SPACING, DIALOG_ALERT_TEXT_INSET, DIALOG_ALERT_WIDTH, DIALOG_PADDING, SPACE_2,
    SPACE_4,
};
use design::{
    POWER_ALERT_DISC, POWER_ALERT_DISC_FILL, POWER_ALERT_INK, POWER_ALERT_LOG_OUT_BACK,
    POWER_ALERT_LOG_OUT_POINTS, POWER_ALERT_POWER_POINTS, POWER_ALERT_RESTART_POINTS,
};
use torin::prelude::{Content, Direction, Gaps};

use crate::localize::tr;
use crate::shared::base::power::{self, Power};
use crate::shared::look::panel::open;

const APP_ID: &str = "org.malaysia.Power";
const COUNTDOWN_SECONDS: u32 = 60;

pub fn run(power: Power) -> Result<(), RunError> {
    let (question, ..) = texts(power, COUNTDOWN_SECONDS);
    open(APP_ID, question.to_string(), move || confirm(power))
}

fn tick(seconds_left: u32) -> (u32, bool) {
    (seconds_left.saturating_sub(1), seconds_left == 1)
}

fn act(power: Power) {
    if let Err(error) = power::run(power) {
        eprintln!("logind did not take {power:?}: {error}");
    }
    std::process::exit(0);
}

fn texts(power: Power, seconds: u32) -> (&'static str, String, &'static str) {
    match power {
        Power::Restart => (
            tr!("restart-question"),
            tr!("restart-countdown", seconds = seconds),
            tr!("restart-now"),
        ),
        Power::LogOut => (
            tr!("log-out-question"),
            tr!("log-out-countdown", seconds = seconds),
            tr!("log-out-now"),
        ),
        _ => (
            tr!("shut-down-question"),
            tr!("shut-down-countdown", seconds = seconds),
            tr!("shut-down-now"),
        ),
    }
}

fn icon(power: Power) -> Element {
    let disc = |size: f32, fill| {
        rect()
            .width(Size::px(size))
            .height(Size::px(size))
            .corner_radius(size / 2.0)
            .background(color(fill))
            .center()
    };
    let line = |symbol, points| {
        Image::system(symbol)
            .font_size(points)
            .font_weight(SymbolWeight::Light)
            .color(POWER_ALERT_INK)
            .into()
    };
    let figure: Element = match power {
        Power::Restart => line(Symbol::Restart, POWER_ALERT_RESTART_POINTS),
        Power::LogOut => disc(POWER_ALERT_LOG_OUT_BACK, POWER_ALERT_INK)
            .child(
                Image::system(Symbol::PersonCropCircleFill)
                    .font_size(POWER_ALERT_LOG_OUT_POINTS)
                    .color(POWER_ALERT_DISC_FILL),
            )
            .into(),
        _ => line(Symbol::Power, POWER_ALERT_POWER_POINTS),
    };
    disc(POWER_ALERT_DISC, POWER_ALERT_DISC_FILL)
        .margin(Gaps::new_all((DIALOG_ALERT_ICON - POWER_ALERT_DISC) / 2.0))
        .child(figure)
        .into()
}

fn confirm(power: Power) -> impl IntoElement {
    let seconds_left = use_state(|| COUNTDOWN_SECONDS);
    use_hook(move || {
        Timers::get().every(Duration::from_secs(1), move || {
            let mut seconds_left = seconds_left;
            let (next, due) = tick(*seconds_left.peek());
            seconds_left.set(next);
            if due {
                act(power);
            }
        });
    });
    let (question, countdown, button) = texts(power, *seconds_left.read());
    let ink = Palette::current().label;
    let line = |content: String, font| {
        let face = Font {
            line_height: DIALOG_ALERT_LINE_HEIGHT,
            ..font
        };
        text(content, face, ink)
            .margin(Gaps::new(
                0.0,
                DIALOG_ALERT_TEXT_INSET,
                0.0,
                DIALOG_ALERT_TEXT_INSET,
            ))
            .max_lines(None)
    };
    let inset = DIALOG_PADDING - DIALOG_ALERT_PADDING;
    let content = VStack::new()
        .spacing(SPACE_4)
        .width(Size::px(DIALOG_ALERT_WIDTH))
        .padding(Gaps::new_all(DIALOG_ALERT_PADDING))
        .a11y_role(AccessibilityRole::AlertDialog)
        .a11y_alt(question)
        .a11y_focusable(true)
        .a11y_auto_focus(true)
        .on_mouse_down(use_window_drag(true))
        .on_global_key_down(move |event: Event<KeyboardEventData>| match event.key {
            Key::Named(NamedKey::Escape) => std::process::exit(0),
            Key::Named(NamedKey::Enter) => act(power),
            _ => {}
        })
        .child(
            VStack::new()
                .spacing(DIALOG_ALERT_SPACING)
                .cross_align(Alignment::Start)
                .width(Size::fill())
                .padding(Gaps::new(inset, inset, 0.0, inset))
                .child(
                    rect()
                        .margin(Gaps::new(
                            0.0,
                            0.0,
                            DIALOG_ALERT_ICON_GAP - DIALOG_ALERT_SPACING,
                            0.0,
                        ))
                        .child(icon(power)),
                )
                .child(line(question.to_string(), HEADLINE))
                .child(line(countdown, BODY)),
        )
        .child(
            rect()
                .width(Size::fill())
                .direction(Direction::Horizontal)
                .content(Content::flex())
                .spacing(SPACE_2)
                .on_mouse_down(|event: Event<MouseEventData>| event.stop_propagation())
                .child(
                    Button::new(tr!("cancel"))
                        .size(ControlSize::Large)
                        .width(Size::flex(1.0))
                        .on_press(|_| std::process::exit(0)),
                )
                .child(
                    Button::new(button)
                        .style(|button| button.bordered_prominent())
                        .size(ControlSize::Large)
                        .width(Size::flex(1.0))
                        .on_press(move |_| act(power)),
                ),
        );
    WindowGlass::new(content)
}
