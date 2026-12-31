use bk::platform::RunError;
use bk::prelude::*;
use bk::style::text;
use bk::theme::{color, resolved};
use bk::titlebar::use_window_drag;
use config::{Keyboard, has_dictation_model};
use ctdesign::HAIRLINE;
use design::{
    DICTATION_ALERT_ASK, DICTATION_ALERT_BAR, DICTATION_ALERT_BAR_FILL, DICTATION_ALERT_BODY_FILL,
    DICTATION_ALERT_BUTTON_GAP, DICTATION_ALERT_BUTTON_WIDTH, DICTATION_ALERT_ICON,
    DICTATION_ALERT_ICON_TOP, DICTATION_ALERT_LINE, DICTATION_ALERT_MARGIN,
    DICTATION_ALERT_MICROPHONE,
};
use services::dictation::blocked;
use torin::prelude::{Gaps, Position};

use crate::localize::tr;
use crate::shared::base::apps::settings_app;
use crate::shared::look::panel;

pub const COMMAND: &str = "dictation-alert";
pub const OFFER: &str = "offer";
pub const MICROPHONE: &str = "microphone";
const APP_ID: &str = "org.malaysia.Dictation";
const DOMAIN: &str = "keyboard";
const ICON: &[u8] = include_bytes!("dictation.svg");

pub fn offer() -> Result<(), RunError> {
    if blocked().is_some() {
        return Ok(());
    }
    open(tr!("dictation-offer-title"), || {
        let keyboard = Keyboard::load();
        let shortcut = match keyboard.dictation_shortcut.as_str() {
            "off" => "globe-twice",
            chosen => chosen,
        };
        let how = tr!("dictation-offer-shortcut", shortcut = shortcut);
        let never = Button::new(tr!("dictation-offer-never")).on_press(|_| {
            store("dictation-offer", false);
            std::process::exit(0);
        });
        let short = Size::px(DICTATION_ALERT_BUTTON_WIDTH);
        alert(
            DICTATION_ALERT_ASK,
            tr!("dictation-offer-title"),
            format!("{how}\n{}", tr!("dictation-offer-private")),
            Some(never),
            not_now().width(short.clone()),
            Button::new(tr!("dictation-ok")).width(short),
            turn_on,
        )
    })
}

pub fn ask_for_microphone() -> Result<(), RunError> {
    open(tr!("dictation-microphone-title"), || {
        alert(
            DICTATION_ALERT_MICROPHONE,
            tr!("dictation-microphone-title"),
            tr!("dictation-microphone-detail").to_owned(),
            None,
            not_now(),
            Button::new(tr!("dictation-microphone-settings")),
            show_settings,
        )
    })
}

fn open<E: IntoElement>(
    title: &'static str,
    content: impl Fn() -> E + 'static,
) -> Result<(), RunError> {
    if let Ok(bk::app::Launch::Forwarded) = bk::app::launch(APP_ID) {
        return Ok(());
    }
    panel::open(APP_ID, title.to_owned(), content)
}

fn store(key: &str, value: bool) {
    if let Err(error) = config::store(DOMAIN, key, value) {
        eprintln!("{key} was not saved: {error}");
    }
}

fn turn_on() {
    store("dictation", true);
    match has_dictation_model() {
        true => std::process::exit(0),
        false => show_settings(),
    }
}

fn show_settings() {
    match settings_app(DOMAIN) {
        Some(settings) => settings.open_and_exit(),
        None => {
            eprintln!("System Settings is not installed");
            std::process::exit(0);
        }
    }
}

fn not_now() -> Button {
    Button::new(tr!("not-now")).on_press(|_| std::process::exit(0))
}

fn alert(
    [width, icon_left, left, top, detail_gap, buttons_gap]: [f32; 6],
    title: &'static str,
    detail: String,
    leading: Option<Button>,
    not_now: Button,
    default: Button,
    act: fn(),
) -> impl IntoElement {
    let dark = usize::from(resolved().scheme.is_dark());
    let ink = Palette::current().label;
    let line = |content: String, font| text(content, font, ink).width(Size::fill()).max_lines(None);
    let bar = rect()
        .width(Size::fill())
        .height(Size::px(DICTATION_ALERT_BAR))
        .background(color(DICTATION_ALERT_BAR_FILL[dark]))
        .on_mouse_down(use_window_drag(true));
    let edge = rect()
        .width(Size::fill())
        .height(Size::px(HAIRLINE))
        .position(Position::new_absolute().top(DICTATION_ALERT_BAR).left(0.0))
        .background(color(DICTATION_ALERT_LINE[dark]));
    let icon = rect()
        .position(
            Position::new_absolute()
                .top(DICTATION_ALERT_BAR + DICTATION_ALERT_ICON_TOP)
                .left(icon_left),
        )
        .child(Image::data(ICON).frame(DICTATION_ALERT_ICON, DICTATION_ALERT_ICON));
    let buttons = HStack::new()
        .width(Size::fill())
        .spacing(DICTATION_ALERT_BUTTON_GAP)
        .maybe_child(leading)
        .child(Spacer::new())
        .child(not_now)
        .child(default.on_press(move |_| act()));
    let body = VStack::new()
        .spacing(0.0)
        .cross_align(Alignment::Start)
        .width(Size::fill())
        .padding(Gaps::new(
            top,
            DICTATION_ALERT_MARGIN,
            DICTATION_ALERT_MARGIN,
            left,
        ))
        .child(line(title.to_owned(), HEADLINE))
        .child(rect().height(Size::px(detail_gap)))
        .child(line(detail, SUBHEADLINE))
        .child(rect().height(Size::px(buttons_gap)))
        .child(buttons);
    rect()
        .width(Size::px(width))
        .background(color(DICTATION_ALERT_BODY_FILL[dark]))
        .a11y_role(AccessibilityRole::AlertDialog)
        .a11y_alt(title)
        .a11y_focusable(true)
        .a11y_auto_focus(true)
        .on_global_key_down(move |event: Event<KeyboardEventData>| match event.key {
            Key::Named(NamedKey::Escape) => std::process::exit(0),
            Key::Named(NamedKey::Enter) => act(),
            _ => {}
        })
        .child(bar)
        .child(body)
        .child(edge)
        .child(icon)
}
