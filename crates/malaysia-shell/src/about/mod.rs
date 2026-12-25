mod app_info;
pub mod panel;

use bk::WindowGlass;
use bk::app::{Instance, Launch};
use bk::platform::WindowControls;
use bk::prelude::*;
use bk::style::text;
use bk::titlebar::use_window_drag;
use bk::traffic::TrafficLights;
use ctdesign::{ABOUT_NAME, ButtonKind, TITLEBAR};
use cursetools::computer;
use malaysia_design::{
    ABOUT_COLUMN_GAP, ABOUT_DRAWING_HEIGHT, ABOUT_DRAWING_TOP, ABOUT_DRAWING_WIDTH,
    ABOUT_FOOTER_BOTTOM, ABOUT_HEIGHT, ABOUT_LABEL_WIDTH, ABOUT_ROW_GAP, ABOUT_SPECS_GAP,
    ABOUT_TITLE_GAP, ABOUT_VALUE_WIDTH, ABOUT_WIDTH,
};
use torin::prelude::{Content, Gaps, Position};

use crate::localize::tr;

pub const APP_ID: &str = "org.malaysia.About";

pub fn run() -> Result<(), RunError> {
    let instance = match bk::app::launch(APP_ID) {
        Ok(Launch::Forwarded) => return Ok(()),
        Ok(Launch::Primary(instance)) => Some(instance),
        Err(_) => None,
    };
    let size = (ABOUT_WIDTH, ABOUT_HEIGHT);
    Application::new(APP_ID)
        .window(tr!("about-this-computer"), move || {
            about_view(instance.clone())
        })
        .options(move |window| {
            window
                .size(size)
                .min_size(Some(size))
                .max_size(Some(size))
                .window_style(WindowStyle::Plain)
        })
        .run()
}

fn close() {
    WindowControls::get().close();
}

pub(crate) fn closes(event: &KeyboardEventData) -> bool {
    let command = event.modifiers.intersects(Modifiers::ALT | Modifiers::META);
    match &event.key {
        Key::Named(NamedKey::Escape) => true,
        Key::Character(letter) => command && letter.eq_ignore_ascii_case("w"),
        _ => false,
    }
}

fn specs() -> Vec<(String, String)> {
    let unknown = || tr!("about-unknown").to_owned();
    let named = |label: &str, value: Option<String>| value.map(|value| (label.to_owned(), value));
    [
        named(
            tr!("about-processor"),
            Some(computer::processor().unwrap_or_else(unknown)),
        ),
        named(
            tr!("about-memory"),
            Some(
                computer::memory_gigabytes()
                    .map_or_else(unknown, |size| tr!("about-gigabytes", size = size)),
            ),
        ),
        named(tr!("about-startup-disk"), computer::startup_disk()),
        named(tr!("about-serial-number"), computer::serial_number()),
        computer::system(),
        named(tr!("malaysia"), Some(env!("CARGO_PKG_VERSION").to_owned())),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn about_view(instance: Option<Instance>) -> impl IntoElement {
    use_hook(|| instance.as_ref().map(Instance::listen));
    let (specs, model) = use_hook(|| (specs(), computer::model()));
    let palette = Palette::current();
    let secondary = palette.secondary_label;
    let row = |(name, value): (String, String)| {
        HStack::new()
            .spacing(ABOUT_COLUMN_GAP)
            .cross_align(Alignment::Start)
            .child(
                text(
                    name,
                    Font {
                        weight: HEADLINE.weight,
                        ..SUBHEADLINE
                    },
                    palette.label,
                )
                .width(Size::px(ABOUT_LABEL_WIDTH))
                .text_align(TextAlign::Right),
            )
            .child(text(value, SUBHEADLINE, secondary).width(Size::px(ABOUT_VALUE_WIDTH)))
            .into_element()
    };
    let subtitle = computer::screen_inches().map(|inches| {
        text(
            tr!("about-screen-size", inches = inches),
            SUBHEADLINE,
            secondary,
        )
    });
    let column = VStack::new()
        .spacing(0.0)
        .main_align(Alignment::Start)
        .width(Size::fill())
        .height(Size::fill())
        .content(Content::flex())
        .child(
            rect()
                .margin(Gaps::new(ABOUT_DRAWING_TOP, 0.0, ABOUT_TITLE_GAP, 0.0))
                .child(
                    Image::data(computer::drawing())
                        .frame(ABOUT_DRAWING_WIDTH, ABOUT_DRAWING_HEIGHT),
                ),
        )
        .child(
            Text::new(model.unwrap_or_else(|| tr!("about-this-computer").to_owned()))
                .font(ABOUT_NAME)
                .width(Size::px(ABOUT_WIDTH as f32 - 2.0 * SPACE_4))
                .text_align(TextAlign::Center),
        )
        .maybe_child(subtitle)
        .child(
            VStack::new()
                .spacing(ABOUT_ROW_GAP)
                .margin(Gaps::new(ABOUT_SPECS_GAP, 0.0, 0.0, 0.0))
                .children(specs.into_iter().map(row)),
        )
        .child(Spacer::new())
        .child(
            VStack::new()
                .spacing(0.0)
                .margin(Gaps::new(0.0, 0.0, ABOUT_FOOTER_BOTTOM, 0.0))
                .child(text(
                    tr!("about-copyright"),
                    SUBHEADLINE,
                    palette.tertiary_label,
                ))
                .child(text(
                    tr!("about-rights"),
                    SUBHEADLINE,
                    palette.tertiary_label,
                )),
        );
    let lights_inset = TITLEBAR.buttons.inset as f32;
    let content = rect()
        .expanded()
        .on_mouse_down(use_window_drag(true))
        .on_global_key_down(|event: Event<KeyboardEventData>| {
            if closes(&event) {
                close();
            }
        })
        .child(column)
        .child(
            rect()
                .position(
                    Position::new_absolute()
                        .top(lights_inset)
                        .left(lights_inset),
                )
                .child(
                    TrafficLights::new()
                        .close_only(true)
                        .focused(WindowControls::get().status.read().activated)
                        .on_action(|(kind, _): (ButtonKind, bool)| {
                            if kind == ButtonKind::Close {
                                close();
                            }
                        }),
                ),
        );
    WindowGlass::new(content)
}
